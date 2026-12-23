//! Nklave Server - Main entry point
//!
//! A signing security layer for Ethereum validators

use anyhow::{Context, Result};
use metrics_exporter_prometheus::PrometheusBuilder;
use nklave_api::{
    create_router_with_ui, create_router_with_ui_and_auth, ApiConfig, AppState,
    AuthConfig as ApiAuthConfig, AuthMode, FullApiConfig,
};
use nklave_core::{load_keystores_from_dir, metrics as core_metrics, BlsKeypair, SigningService};
use nklave_storage::{
    Checkpoint, CheckpointProvider, CheckpointScheduler, CheckpointSchedulerHandle, DecisionLog,
    SchedulerConfig,
};
use std::collections::HashMap;
use std::sync::Arc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod config;

use config::Config;

/// Wrapper to implement CheckpointProvider for SigningService
struct SigningServiceCheckpointProvider {
    service: Arc<SigningService>,
}

impl CheckpointProvider for SigningServiceCheckpointProvider {
    fn integrity(&self) -> nklave_core::state::integrity::StateIntegrity {
        self.service.integrity()
    }

    fn validator_states(&self) -> HashMap<[u8; 48], nklave_core::state::validator::ValidatorState> {
        self.service.validator_states()
    }
}

fn restore_service(
    data_dir: &std::path::Path,
    keypairs: Vec<BlsKeypair>,
) -> Result<(SigningService, DecisionLog)> {
    let checkpoint_path = data_dir.join("checkpoint.json");
    let log_path = data_dir.join("decisions.log");
    let decision_log = DecisionLog::open(&log_path)
        .with_context(|| format!("Failed to open decision log: {}", log_path.display()))?;

    let (signing_service, records) = if checkpoint_path.try_exists()? {
        tracing::info!(path = %checkpoint_path.display(), "Loading state from checkpoint");
        let checkpoint = Checkpoint::load(&checkpoint_path).context("Failed to load checkpoint")?;
        let integrity = checkpoint.restore_integrity();
        let service = SigningService::with_state(keypairs, checkpoint.validators, integrity);
        let records = if decision_log.last_sequence() > checkpoint.sequence {
            decision_log
                .replay_from(checkpoint.sequence + 1)
                .context("Failed to replay decision log")?
        } else {
            Vec::new()
        };
        (service, records)
    } else {
        let records = decision_log
            .replay()
            .context("Failed to replay decision log")?;
        (SigningService::new(keypairs), records)
    };

    // replay_records skips already-applied sequences. Every record selected above must be new.
    let expected = records.len() as u64;
    let replayed = signing_service
        .replay_records(records)
        .context("Failed to verify and replay decision log")?;
    anyhow::ensure!(
        replayed == expected,
        "Duplicate or out-of-order sequence in decision log"
    );

    Ok((signing_service, decision_log))
}

#[tokio::main]
async fn main() -> Result<()> {
    install_crypto_provider();

    // Initialize logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "nklave=info,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Starting Nklave signing security layer");

    // Load configuration
    let config = Config::load_or_default()?;

    tracing::info!(
        listen_addr = %config.listen_addr,
        keys_dir = %config.keys_dir.display(),
        data_dir = %config.data_dir.display(),
        "Configuration loaded"
    );

    // Initialize Prometheus metrics exporter if configured
    if let Some(metrics_addr) = config.metrics_addr {
        PrometheusBuilder::new()
            .with_http_listener(metrics_addr)
            .install()
            .context("Failed to install Prometheus metrics exporter")?;
        tracing::info!(metrics_addr = %metrics_addr, "Prometheus metrics endpoint started");
    }

    // Initialize startup metrics
    core_metrics::init_startup_metrics();

    // Ensure directories exist
    std::fs::create_dir_all(&config.keys_dir).with_context(|| {
        format!(
            "Failed to create keys directory: {}",
            config.keys_dir.display()
        )
    })?;
    std::fs::create_dir_all(&config.data_dir).with_context(|| {
        format!(
            "Failed to create data directory: {}",
            config.data_dir.display()
        )
    })?;

    // Get keystore password from environment
    let password = std::env::var("NKLAVE_KEYSTORE_PASSWORD").unwrap_or_default();

    // Load validator keys
    let keypairs = if config.keys_dir.exists() && config.keys_dir.is_dir() {
        match load_keystores_from_dir(&config.keys_dir, &password) {
            Ok(keys) => {
                tracing::info!(count = keys.len(), "Loaded validator keys");
                core_metrics::set_validators_count(keys.len());
                keys
            }
            Err(e) => {
                tracing::warn!(error = %e, "Failed to load keys from directory, starting with no keys");
                core_metrics::set_validators_count(0);
                vec![]
            }
        }
    } else {
        tracing::info!("Keys directory does not exist, starting with no keys");
        core_metrics::set_validators_count(0);
        vec![]
    };

    // Load or initialize state
    let checkpoint_path = config.data_dir.join("checkpoint.json");
    let (signing_service, decision_log) = restore_service(&config.data_dir, keypairs)?;
    let signing_service = Arc::new(signing_service);

    // Start checkpoint scheduler if configured
    let scheduler_handle: Option<CheckpointSchedulerHandle> = if config.checkpoint_interval_secs > 0
    {
        let provider = Arc::new(SigningServiceCheckpointProvider {
            service: signing_service.clone(),
        });

        let scheduler_config = SchedulerConfig {
            checkpoint_path: checkpoint_path.clone(),
            interval_secs: config.checkpoint_interval_secs,
            backup_count: config.checkpoint_backup_count,
        };

        let handle = CheckpointScheduler::start(provider, scheduler_config);
        tracing::info!(
            interval_secs = config.checkpoint_interval_secs,
            backup_count = config.checkpoint_backup_count,
            "Checkpoint scheduler started"
        );
        Some(handle)
    } else {
        tracing::info!("Checkpoint scheduler disabled (interval = 0)");
        None
    };

    // Create app state
    let state = Arc::new(AppState::with_full_config(
        signing_service,
        config.keys_dir.clone(),
        password,
        decision_log,
        checkpoint_path.clone(),
    ));

    // Create router (with authentication if configured)
    let app = if let Some(ref auth_config) = config.auth {
        let api_auth_config = match auth_config {
            config::AuthConfig::None => None,
            config::AuthConfig::Bearer { tokens: _ } => {
                let all_tokens = auth_config.get_tokens();
                if all_tokens.is_empty() {
                    tracing::warn!("Bearer auth configured but no tokens provided");
                    None
                } else {
                    tracing::info!(
                        token_count = all_tokens.len(),
                        "Bearer token authentication enabled"
                    );
                    Some(ApiAuthConfig::with_bearer_tokens(all_tokens))
                }
            }
            config::AuthConfig::Mtls => {
                // The API TLS listener does not request or verify client
                // certificates yet, so mTLS-only mode would reject every request.
                // Refuse to start rather than run with a broken auth setup.
                anyhow::bail!(
                    "auth mode \"mtls\" is not supported yet: the API listener does not \
                     verify client certificates. Use mode = \"bearer\"."
                );
            }
            config::AuthConfig::BearerOrMtls { tokens: _ } => {
                let all_tokens = auth_config.get_tokens();
                tracing::warn!(
                    token_count = all_tokens.len(),
                    "bearer_or_mtls: the API listener does not verify client certificates yet, \
                     so only bearer tokens are accepted"
                );
                Some(ApiAuthConfig {
                    mode: AuthMode::BearerOrMtls { tokens: all_tokens },
                    ..ApiAuthConfig::default()
                })
            }
        };

        if let Some(api_auth) = api_auth_config {
            create_router_with_ui_and_auth(
                state.clone(),
                FullApiConfig {
                    auth: Some(api_auth),
                    ..FullApiConfig::default()
                },
            )
        } else {
            create_router_with_ui(state.clone(), ApiConfig::default())
        }
    } else {
        // Check for environment variable token
        let env_tokens: Vec<String> = std::env::var("NKLAVE_API_TOKENS")
            .map(|s| {
                s.split(',')
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        if !env_tokens.is_empty() {
            tracing::info!(
                token_count = env_tokens.len(),
                "Bearer token authentication enabled via environment"
            );
            create_router_with_ui_and_auth(
                state.clone(),
                FullApiConfig {
                    auth: Some(ApiAuthConfig::with_bearer_tokens(env_tokens)),
                    ..FullApiConfig::default()
                },
            )
        } else {
            tracing::warn!("No authentication configured - API endpoints are unprotected");
            create_router_with_ui(state.clone(), ApiConfig::default())
        }
    };

    // Start server (with or without TLS)
    if let Some(tls_config) = &config.tls {
        // Load TLS certificates
        let rustls_config = load_rustls_config(&tls_config.cert_path, &tls_config.key_path)
            .await
            .with_context(|| "Failed to load TLS configuration")?;

        tracing::info!(
            listen_addr = %config.listen_addr,
            cert_path = %tls_config.cert_path.display(),
            "Starting HTTPS server"
        );

        let handle = axum_server::Handle::new();
        let shutdown_handle = handle.clone();

        tokio::spawn(async move {
            shutdown_signal().await;
            shutdown_handle.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
        });

        axum_server::bind_rustls(config.listen_addr, rustls_config)
            .handle(handle)
            .serve(app.into_make_service())
            .await?;
    } else {
        let listener = tokio::net::TcpListener::bind(&config.listen_addr).await?;
        tracing::info!("Listening on http://{}", config.listen_addr);

        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await?;
    }

    // Stop the checkpoint scheduler (this will save a final checkpoint)
    if let Some(handle) = scheduler_handle {
        tracing::info!("Stopping checkpoint scheduler...");
        handle.shutdown();
        // Give the scheduler time to save its final checkpoint
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    // Perform graceful shutdown with final checkpoint
    // (This is a backup in case the scheduler didn't save or wasn't running)
    tracing::info!("Creating final checkpoint before shutdown...");
    if let Err(e) =
        create_shutdown_checkpoint(&state, &checkpoint_path, config.checkpoint_backup_count)
    {
        tracing::error!(error = %e, "Failed to create final checkpoint");
    } else {
        tracing::info!("Final checkpoint created successfully");
    }

    tracing::info!("Server shutdown complete");

    Ok(())
}

/// Select the rustls crypto provider for the whole process.
///
/// Both the `ring` and `aws-lc-rs` rustls backends end up enabled in this binary's
/// dependency graph, so rustls cannot choose a default and axum-server panicked at
/// startup whenever `[tls]` was configured. Installing one explicitly fixes that.
fn install_crypto_provider() {
    // An error only means a provider is already installed, which is fine.
    let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();
}

/// Load TLS configuration from certificate and key files
async fn load_rustls_config(
    cert_path: &std::path::Path,
    key_path: &std::path::Path,
) -> anyhow::Result<axum_server::tls_rustls::RustlsConfig> {
    use std::fs::File;
    use std::io::BufReader;

    // Read certificate chain
    let cert_file = File::open(cert_path)
        .with_context(|| format!("Failed to open certificate file: {}", cert_path.display()))?;
    let mut cert_reader = BufReader::new(cert_file);
    let certs: Vec<_> = rustls_pemfile::certs(&mut cert_reader)
        .filter_map(|r| r.ok())
        .collect();

    if certs.is_empty() {
        anyhow::bail!("No certificates found in {}", cert_path.display());
    }

    // Read private key
    let key_file = File::open(key_path)
        .with_context(|| format!("Failed to open key file: {}", key_path.display()))?;
    let mut key_reader = BufReader::new(key_file);

    let key = rustls_pemfile::private_key(&mut key_reader)
        .with_context(|| format!("Failed to read private key from {}", key_path.display()))?
        .ok_or_else(|| anyhow::anyhow!("No private key found in {}", key_path.display()))?;

    // Build rustls config
    let config = axum_server::tls_rustls::RustlsConfig::from_der(
        certs.into_iter().map(|c| c.to_vec()).collect(),
        key.secret_der().to_vec(),
    )
    .await
    .with_context(|| "Failed to build TLS configuration")?;

    Ok(config)
}

/// Create a checkpoint during shutdown
fn create_shutdown_checkpoint(
    state: &Arc<AppState>,
    checkpoint_path: &std::path::Path,
    backup_count: u32,
) -> anyhow::Result<()> {
    let integrity = state.signing_service.integrity();
    let validators = state.signing_service.validator_states();

    let checkpoint = Checkpoint::new(&integrity, validators);

    // Log the checkpoint details
    tracing::info!(
        sequence = checkpoint.sequence,
        state_hash = %hex::encode(&checkpoint.state_hash[..8]),
        validator_count = checkpoint.validators.len(),
        "Creating shutdown checkpoint"
    );

    // Save the checkpoint atomically with backup rotation
    checkpoint
        .save_atomic(checkpoint_path, backup_count)
        .with_context(|| format!("Failed to save checkpoint to {}", checkpoint_path.display()))?;

    // Also sync the decision log if present
    if let Some(ref log_mutex) = state.decision_log {
        if let Ok(mut log) = log_mutex.lock() {
            log.sync().with_context(|| "Failed to sync decision log")?;
            tracing::debug!("Decision log synced");
        }
    }

    Ok(())
}

/// Wait for shutdown signal
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Shutdown signal received");
}

#[cfg(test)]
mod tests {
    use super::*;
    use nklave_core::{RefusalCode, SigningServiceError};

    #[test]
    fn restore_log_without_checkpoint() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let key = BlsKeypair::generate();
        let pubkey = key.public_key_bytes();
        {
            let (service, mut log) = restore_service(dir.path(), vec![key.clone()])?;
            let block = service.sign_block_proposal(&pubkey, 100, [1; 32])?;
            log.append(&block.decision_record)?;
            let vote = service.sign_attestation(&pubkey, 10, 11, [2; 32])?;
            log.append(&vote.decision_record)?;
        }

        let (service, mut log) = restore_service(dir.path(), vec![key])?;
        let next = service.sign_block_proposal(&pubkey, 101, [3; 32])?;
        log.append(&next.decision_record)?;
        assert_eq!(log.last_sequence(), 3);
        assert!(matches!(
            service.sign_block_proposal(&pubkey, 100, [4; 32]),
            Err(SigningServiceError::SlashingProtection(
                RefusalCode::DoubleProposal
            ))
        ));
        assert!(matches!(
            service.sign_attestation(&pubkey, 10, 11, [5; 32]),
            Err(SigningServiceError::SlashingProtection(
                RefusalCode::DoubleVote
            ))
        ));
        Ok(())
    }

    #[test]
    fn reject_invalid_log_without_checkpoint() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("decisions.log");
        let check_error = |expected: &str| {
            let err = restore_service(dir.path(), vec![])
                .err()
                .expect("startup must fail");
            assert!(format!("{err:#}").contains(expected), "{err:#}");
        };
        std::fs::write(&path, "invalid json")?;
        check_error("Parse error");

        let key = BlsKeypair::generate();
        let pubkey = key.public_key_bytes();
        let service = SigningService::new(vec![key]);
        let mut record = service
            .sign_block_proposal(&pubkey, 100, [1; 32])?
            .decision_record;
        let line = serde_json::to_string(&record)?;
        std::fs::write(&path, format!("{line}\n{line}\n"))?;
        check_error("sequence");

        record.prev_state_hash = [42; 32];
        std::fs::write(&path, serde_json::to_string(&record)?)?;
        check_error("Hash mismatch");
        Ok(())
    }
}
