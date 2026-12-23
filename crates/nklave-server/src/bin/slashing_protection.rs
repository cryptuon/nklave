//! Import Cosmos signer state and import/export EIP-3076 slashing protection data.

use anyhow::{Context, Result};
use nklave_core::{StateIntegrity, ValidatorState};
use nklave_storage::{Checkpoint, DecisionLog, Eip3076Interchange};
use std::collections::HashMap;
use std::path::PathBuf;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        print_help();
        return Ok(());
    }

    match args[1].as_str() {
        "import-cosmos-state" => cmd_import_cosmos(&args[2..])?,
        "import" => cmd_import(&args[2..])?,
        "export" => cmd_export(&args[2..])?,
        "--help" | "-h" | "help" => print_help(),
        _ => {
            eprintln!("Unknown command: {}", args[1]);
            print_help();
            std::process::exit(1);
        }
    }

    Ok(())
}

fn print_help() {
    println!("slashing-protection - Slashing Protection CLI");
    println!();
    println!("USAGE:");
    println!("    slashing-protection <COMMAND> [OPTIONS]");
    println!();
    println!("COMMANDS:");
    println!("    import    Import slashing protection data from EIP-3076 JSON");
    println!("    export    Export slashing protection data to EIP-3076 JSON");
    println!("    import-cosmos-state    Import tmkms or CometBFT signer state");
    println!("    help      Print this help message");
    println!();
    println!("IMPORT OPTIONS:");
    println!("    -i, --input <FILE>      Input EIP-3076 JSON file");
    println!("    -d, --data-dir <DIR>    Data directory containing checkpoint (default: ./data)");
    println!();
    println!("IMPORT-COSMOS-STATE OPTIONS:");
    println!("    --pubkey <HEX>          32-byte Ed25519 public key");
    println!("    -i, --input <FILE>      tmkms or CometBFT state JSON");
    println!("    -d, --data-dir <DIR>    Checkpoint directory (default: ./data)");
    println!();
    println!("EXPORT OPTIONS:");
    println!("    -o, --output <FILE>     Output EIP-3076 JSON file");
    println!("    -d, --data-dir <DIR>    Data directory containing checkpoint (default: ./data)");
    println!();
    println!("EXAMPLES:");
    println!("    slashing-protection import -i lighthouse_export.json -d ./data");
    println!("    slashing-protection export -o backup.json -d ./data");
}

fn cmd_import(args: &[String]) -> Result<()> {
    let mut input_path: Option<PathBuf> = None;
    let mut data_dir = PathBuf::from("./data");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-i" | "--input" => {
                i += 1;
                if let Some(path) = args.get(i) {
                    input_path = Some(PathBuf::from(path));
                }
            }
            "-d" | "--data-dir" => {
                i += 1;
                if let Some(path) = args.get(i) {
                    data_dir = PathBuf::from(path);
                }
            }
            _ => {}
        }
        i += 1;
    }

    let input_path = input_path.context("Missing required -i/--input argument")?;

    println!("Importing EIP-3076 data from: {}", input_path.display());
    println!("Data directory: {}", data_dir.display());

    // Load the EIP-3076 interchange file
    let interchange = Eip3076Interchange::import(&input_path)
        .with_context(|| format!("Failed to load EIP-3076 file: {}", input_path.display()))?;

    // Load existing checkpoint or start fresh
    let checkpoint_path = data_dir.join("checkpoint.json");
    let (mut validators, expected_root) = if checkpoint_path.try_exists()? {
        let checkpoint = Checkpoint::load(&checkpoint_path)
            .with_context(|| "Failed to load existing checkpoint")?;
        println!(
            "Loaded existing checkpoint with {} validators",
            checkpoint.validators.len()
        );
        (checkpoint.validators, checkpoint.genesis_validators_root)
    } else {
        println!("No existing checkpoint found, starting fresh");
        (HashMap::new(), None)
    };

    let genesis_root = interchange.validate(expected_root)?;
    println!("Genesis validators root: 0x{}", hex::encode(genesis_root));
    println!("Number of validators in file: {}", interchange.data.len());

    // Apply the interchange data
    interchange
        .apply_to_validators(&mut validators)
        .context("Failed to apply EIP-3076 data")?;

    // Save the updated checkpoint
    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("Failed to create data directory: {}", data_dir.display()))?;

    let checkpoint = Checkpoint {
        sequence: 0, // Will be updated on next signing operation
        state_hash: [0u8; 32],
        genesis_validators_root: Some(genesis_root),
        validators,
        timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    };

    checkpoint
        .save(&checkpoint_path)
        .with_context(|| "Failed to save checkpoint")?;

    println!("Successfully imported slashing protection data");
    println!("Checkpoint saved to: {}", checkpoint_path.display());

    Ok(())
}

// tmkms includes block_id (even for nil votes) and numbers steps from zero.
// CometBFT reserves step zero for an unsigned state.
#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum CosmosFile {
    Tmkms {
        height: String,
        round: String,
        step: u8,
        block_id: serde_json::Value,
    },
    Comet {
        height: String,
        round: i32,
        step: u8,
        signature: Option<String>,
        signbytes: Option<String>,
    },
}

impl CosmosFile {
    fn position(self) -> Result<(i64, i32, u8)> {
        match self {
            Self::Tmkms {
                height,
                round,
                step,
                block_id,
            } => {
                anyhow::ensure!(
                    block_id.is_null() || block_id.is_object(),
                    "invalid tmkms block_id"
                );
                anyhow::ensure!(step <= 2, "invalid tmkms step {step}");
                let height = height.parse()?;
                let round = round.parse()?;
                let step = if (height, round, step) == (0, 0, 0) {
                    0
                } else {
                    step + 1
                };
                Ok((height, round, step))
            }
            Self::Comet {
                height,
                round,
                step,
                signature,
                signbytes,
            } => {
                anyhow::ensure!(
                    signature.is_some() == signbytes.is_some(),
                    "incomplete CometBFT signature/signbytes pair"
                );
                Ok((height.parse()?, round, step))
            }
        }
    }
}

fn cmd_import_cosmos(args: &[String]) -> Result<()> {
    let mut input = None;
    let mut directory = None;
    let mut key = None;
    for pair in args.chunks(2) {
        let value = pair
            .get(1)
            .context("Missing import-cosmos-state option value")?;
        match pair[0].as_str() {
            "-i" | "--input" if input.is_none() => input = Some(value),
            "-d" | "--data-dir" if directory.is_none() => directory = Some(PathBuf::from(value)),
            "--pubkey" if key.is_none() => key = Some(value.as_str()),
            option => anyhow::bail!("Unknown or duplicate option {option}"),
        }
    }
    let key = key.context("Missing --pubkey")?;
    let mut pubkey = [0; 32];
    hex::decode_to_slice(key.strip_prefix("0x").unwrap_or(key), &mut pubkey)
        .context("Expected a 32-byte hex Ed25519 public key")?;
    let input = input.context("Missing --input")?;
    let file: CosmosFile = serde_json::from_slice(
        &std::fs::read(input).with_context(|| format!("Failed to read {input}"))?,
    )
    .context("Expected tmkms or CometBFT signer state")?;
    let (height, round, step) = file.position()?;

    let path = directory
        .unwrap_or_else(|| PathBuf::from("./data"))
        .join("checkpoint.json");
    let mut checkpoint = if path.try_exists()? {
        Checkpoint::load(&path).context("Failed to load existing checkpoint")?
    } else {
        Checkpoint::new(&StateIntegrity::new(), HashMap::new())
    };
    let log = path.with_file_name("decisions.log");
    if log.try_exists()? {
        anyhow::ensure!(
            DecisionLog::open(log)?.last_sequence() <= checkpoint.sequence,
            "Decision log is newer than the checkpoint. Recover and checkpoint before importing"
        );
    }
    let new = ValidatorState::new_cosmos(pubkey);
    let padded = new.pubkey;
    let validator = checkpoint.validators.entry(padded).or_insert(new);
    anyhow::ensure!(validator.pubkey == padded, "Checkpoint public key mismatch");
    validator
        .cosmos_state_mut()
        .context("Existing validator is not Cosmos")?
        .import_hrs(height, round, step)?;
    checkpoint
        .save_atomic(&path, 0)
        .context("Failed to save checkpoint")?;
    println!(
        "Imported Cosmos height {height}, round {round}, CometBFT step {step} into {}",
        path.display()
    );
    Ok(())
}

fn cmd_export(args: &[String]) -> Result<()> {
    let mut output_path: Option<PathBuf> = None;
    let mut data_dir = PathBuf::from("./data");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                if let Some(path) = args.get(i) {
                    output_path = Some(PathBuf::from(path));
                }
            }
            "-d" | "--data-dir" => {
                i += 1;
                if let Some(path) = args.get(i) {
                    data_dir = PathBuf::from(path);
                }
            }
            _ => {}
        }
        i += 1;
    }

    let output_path = output_path.context("Missing required -o/--output argument")?;

    println!("Exporting EIP-3076 data to: {}", output_path.display());
    println!("Data directory: {}", data_dir.display());

    // Load checkpoint
    let checkpoint_path = data_dir.join("checkpoint.json");
    if !checkpoint_path.exists() {
        anyhow::bail!("No checkpoint found at: {}", checkpoint_path.display());
    }

    let checkpoint =
        Checkpoint::load(&checkpoint_path).with_context(|| "Failed to load checkpoint")?;

    let genesis_root = checkpoint
        .genesis_validators_root
        .context("Checkpoint does not have a genesis validators root")?;

    println!("Genesis validators root: 0x{}", hex::encode(genesis_root));
    println!("Number of validators: {}", checkpoint.validators.len());

    // Create the interchange format
    let validator_refs: Vec<_> = checkpoint.validators.values().collect();
    let interchange = Eip3076Interchange::from_validators(genesis_root, &validator_refs);

    // Export to file
    interchange
        .export(&output_path)
        .with_context(|| format!("Failed to export to: {}", output_path.display()))?;

    println!("Successfully exported slashing protection data");
    println!("Output saved to: {}", output_path.display());

    // Print summary
    let total_blocks: usize = interchange.data.iter().map(|v| v.signed_blocks.len()).sum();
    let total_attestations: usize = interchange
        .data
        .iter()
        .map(|v| v.signed_attestations.len())
        .sum();

    println!();
    println!("Summary:");
    println!("  Validators: {}", interchange.data.len());
    println!("  Signed blocks: {}", total_blocks);
    println!("  Signed attestations: {}", total_attestations);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nklave_core::policy::types::{PolicyDecision, SigningType};
    use nklave_core::state::{integrity::StateIntegrity, validator::ValidatorState};
    use nklave_core::SigningService;
    use tempfile::TempDir;

    fn import(dir: &TempDir, interchange: &Eip3076Interchange) -> Result<()> {
        let input = dir.path().join("input.json");
        interchange.export(&input)?;
        cmd_import(&[
            "-i".into(),
            input.display().to_string(),
            "-d".into(),
            dir.path().display().to_string(),
        ])
    }

    #[test]
    fn mismatched_root_leaves_checkpoint_untouched() {
        let dir = TempDir::new().unwrap();
        import(&dir, &Eip3076Interchange::from_validators([1; 32], &[])).unwrap();
        let path = dir.path().join("checkpoint.json");
        let before = std::fs::read(&path).unwrap();
        let err = import(&dir, &Eip3076Interchange::from_validators([2; 32], &[])).unwrap_err();
        assert!(err.to_string().contains("Genesis validators root mismatch"));
        assert_eq!(std::fs::read(path).unwrap(), before);
    }

    #[test]
    fn unsupported_version_creates_no_checkpoint() {
        let dir = TempDir::new().unwrap();
        let mut file = Eip3076Interchange::from_validators([1; 32], &[]);
        file.metadata.interchange_format_version = "6".into();
        let err = import(&dir, &file).unwrap_err();
        assert!(err
            .to_string()
            .contains("Unsupported interchange format version"));
        assert!(!dir.path().join("checkpoint.json").exists());
    }

    #[test]
    fn imported_checkpoint_accepts_first_decision_on_restart() {
        let dir = TempDir::new().unwrap();
        let mut validator = ValidatorState::new([3; 48]);
        validator.record_block_signing(10, [4; 32]);
        let file = Eip3076Interchange::from_validators([1; 32], &[&validator]);
        import(&dir, &file).unwrap();
        import(&dir, &file).unwrap();

        let checkpoint = Checkpoint::load(dir.path().join("checkpoint.json")).unwrap();
        let integrity = checkpoint.restore_integrity();
        assert_eq!(integrity.genesis_validators_root, Some([1; 32]));
        let service = SigningService::with_state(vec![], checkpoint.validators, integrity);
        let first = StateIntegrity::new().prepare_record(
            validator.pubkey,
            SigningType::BlockProposal,
            PolicyDecision::Allow,
            [5; 32],
        );
        assert_eq!(service.replay_records(vec![first]).unwrap(), 1);
    }
}
