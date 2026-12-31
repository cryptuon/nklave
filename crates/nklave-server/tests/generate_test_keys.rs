use std::process::Command;

#[test]
fn password_is_not_printed() {
    let dir = tempfile::tempdir().unwrap();
    let password = "throwaway-Pw-7f3c91d2";

    let output = Command::new(env!("CARGO_BIN_EXE_generate-test-keys"))
        .args(["--count", "1", "--password", password, "--output"])
        .arg(dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("NKLAVE_KEYSTORE_PASSWORD"));
    assert!(!stdout.contains(password), "password in stdout: {stdout}");
    assert!(!stderr.contains(password), "password in stderr: {stderr}");
}
