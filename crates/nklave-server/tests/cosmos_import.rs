use nklave_core::{CosmosPolicy, PolicyDecision, RefusalCode, ValidatorState};
use nklave_storage::Checkpoint;
use std::{fs, path::Path, process::Command};

const COMET: &str =
    include_str!("../../nklave-core/tests/fixtures/cosmos/priv_validator_state.json");
const TMKMS: &str = include_str!("../../nklave-core/tests/fixtures/cosmos/tmkms.json");

fn import(dir: &Path, json: &str) -> Result<(), String> {
    let input = dir.join("state.json");
    fs::write(&input, json).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_slashing-protection"))
        .args([
            "import-cosmos-state",
            "--pubkey",
            &hex::encode([7; 32]),
            "-i",
        ])
        .arg(input)
        .arg("-d")
        .arg(dir)
        .output()
        .unwrap();
    if !output.status.success() {
        return Err(String::from_utf8(output.stderr).unwrap());
    }
    Ok(())
}

fn check_prevote(json: &str) {
    let dir = tempfile::tempdir().unwrap();
    import(dir.path(), json).unwrap();
    let checkpoint = Checkpoint::load(dir.path().join("checkpoint.json")).unwrap();
    let key = ValidatorState::new_cosmos([7; 32]).pubkey;
    let state = checkpoint.validators[&key].cosmos_state().unwrap();
    assert_eq!(state.highest_height, 123);
    let policy = CosmosPolicy::new();
    let refused = PolicyDecision::Refuse(RefusalCode::CosmosDoubleSigning);
    assert_eq!(policy.check_prevote(state, 123, 4, None), refused);
    assert_eq!(policy.check_proposal(state, 123, 4, [1; 32]), refused);
    assert_eq!(policy.check_precommit(state, 122, 5, None), refused);
    assert_eq!(
        policy.check_precommit(state, 123, 4, None),
        PolicyDecision::Allow
    );
}

#[test]
fn cosmos_file_signer() {
    check_prevote(COMET);
}

#[test]
fn cosmos_tmkms() {
    check_prevote(TMKMS);
}

#[test]
fn cosmos_import_is_monotonic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("checkpoint.json");
    import(dir.path(), TMKMS).unwrap();
    import(dir.path(), COMET).unwrap();
    let original = fs::read(&path).unwrap();
    for (height, round, step) in [(122, 5, 3), (123, 3, 3), (123, 4, 1)] {
        let json = format!(r#"{{"height":"{height}","round":{round},"step":{step}}}"#);
        let error = import(dir.path(), &json).unwrap_err();
        assert!(error.contains("regression"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    import(dir.path(), &TMKMS.replace("\"step\": 1", "\"step\": 2")).unwrap();
    assert!(import(dir.path(), COMET).is_err());
}

#[test]
fn cosmos_invalid_import_leaves_checkpoint_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("checkpoint.json");
    import(dir.path(), COMET).unwrap();
    let original = fs::read(&path).unwrap();
    for json in [
        r#"{"height":"124","round":-1,"step":2}"#,
        r#"{"height":"124","round":0,"step":4}"#,
        r#"{"height":"124","round":"0","step":3,"block_id":null}"#,
        r#"{"height":"124","round":0}"#,
    ] {
        assert!(import(dir.path(), json).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn cosmos_import_preserves_checkpoint_and_rejects_key_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("checkpoint.json");
    let other = ValidatorState::new_ethereum([2; 48]);
    let integrity = nklave_core::StateIntegrity::from_checkpoint([3; 32], 7, Some([4; 32]));
    let checkpoint = Checkpoint::new(&integrity, [(other.pubkey, other)].into());
    checkpoint.save(&path).unwrap();
    import(dir.path(), TMKMS).unwrap();
    let mut updated = Checkpoint::load(&path).unwrap();
    assert_eq!(updated.sequence, 7);
    assert_eq!(updated.state_hash, [3; 32]);
    assert_eq!(updated.genesis_validators_root, Some([4; 32]));
    assert!(updated.validators.contains_key(&[2; 48]));

    let key = ValidatorState::new_cosmos([7; 32]).pubkey;
    updated
        .validators
        .insert(key, ValidatorState::new_ethereum(key));
    updated.save(&path).unwrap();
    let original = fs::read(&path).unwrap();
    assert!(import(dir.path(), COMET).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn cosmos_import_refuses_uncheckpointed_decisions() {
    let dir = tempfile::tempdir().unwrap();
    let mut log = nklave_storage::DecisionLog::open(dir.path().join("decisions.log")).unwrap();
    log.append(&nklave_core::DecisionRecord {
        sequence: 1,
        timestamp: 1,
        validator_pubkey: ValidatorState::new_cosmos([7; 32]).pubkey,
        request_type: nklave_core::SigningType::CosmosPrecommit,
        decision: PolicyDecision::Allow,
        signing_root: [0; 32],
        prev_state_hash: [0; 32],
        signing_context: None,
    })
    .unwrap();
    log.sync().unwrap();
    assert!(import(dir.path(), COMET).unwrap_err().contains("newer"));
    assert!(!dir.path().join("checkpoint.json").exists());
}
