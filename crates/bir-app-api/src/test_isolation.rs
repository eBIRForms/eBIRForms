//! One child-process runner for tests whose body closes, replaces or re-scopes the
//! process-wide session or bumps the lock generation: in a child such a test cannot
//! break the session binding an unrelated test (the form suites) is mid-check on.
//! The pattern is the lock tests' `isolated`; this is the single shared copy.

/// Run `body` in a child process unless already in it. `test_path` is the test's full
/// harness path (`session::tests::…`), which the child re-runs `--exact`.
pub(crate) fn run_in_child(test_path: &str, body: impl FnOnce()) {
    const CHILD: &str = "BIR_TEST_ISOLATED_CHILD";
    if std::env::var_os(CHILD).is_some_and(|running| running == test_path) {
        body();
        return;
    }
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test_path, "--nocapture"])
        .env(CHILD, test_path);
    // The parent's environment is process-wide: a parallel test mid-mutation of any
    // app key would be inherited here. The child starts from the pinned safety set only.
    for (key, _) in std::env::vars() {
        if key.starts_with("BIR_") || key.starts_with("BUWIZ_") || key.starts_with("EBIR_") {
            command.env_remove(&key);
        }
    }
    command
        .env("EBIR_TEST_ENV", "1")
        .env("BIR_AUTH_BYPASS", "1")
        .env("BUWIZ_NO_KEYCHAIN", "1")
        .env("BIR_SFTP_DRY_RUN", "1");
    let status = command.status().unwrap();
    assert!(status.success(), "{test_path}: the child failed");
}
