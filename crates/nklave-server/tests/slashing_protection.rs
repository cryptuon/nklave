use nklave_core::state::validator::ValidatorState;
use nklave_storage::{Checkpoint, Eip3076Interchange};
use std::process::Command;

#[test]
fn import_persists_attestations() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("interchange.json");
    let mut validator = ValidatorState::new([1; 48]);
    validator.record_attestation_signing(5, 10, [2; 32]);
    Eip3076Interchange::from_validators([3; 32], &[&validator])
        .export(&input)
        .unwrap();

    let status = Command::new(env!("CARGO_BIN_EXE_slashing-protection"))
        .args(["import", "-i"])
        .arg(input)
        .arg("-d")
        .arg(dir.path())
        .status()
        .unwrap();
    assert!(status.success());

    let checkpoint = Checkpoint::load(dir.path().join("checkpoint.json")).unwrap();
    assert_eq!(
        checkpoint.validators[&validator.pubkey].get_attestation_signing_root(5, 10),
        Some(&[2; 32])
    );
}
