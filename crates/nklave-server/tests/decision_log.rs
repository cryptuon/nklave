use metrics_exporter_prometheus::PrometheusBuilder;
use nklave_core::{BlsKeypair, SigningService, SigningServiceError};

#[test]
fn append_failure_is_counted_once_and_stops_signing() {
    let key = BlsKeypair::generate();
    let pubkey = key.public_key_bytes();
    let service = SigningService::new(vec![key]);
    service.set_decision_sink(|_| Err("simulated write failure".into()));

    let recorder = PrometheusBuilder::new().build_recorder();
    metrics::with_local_recorder(&recorder, || {
        for slot in 1..=2 {
            assert!(matches!(
                service.sign_block_proposal(&pubkey, slot, [1; 32]),
                Err(SigningServiceError::DecisionLog)
            ));
        }
    });
    assert_eq!(service.last_sequence(), 0);
    assert!(recorder
        .handle()
        .render()
        .lines()
        .any(|line| line == "nklave_decision_log_append_failures_total 1"));
}
