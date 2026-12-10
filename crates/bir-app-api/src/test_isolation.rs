//! One child-process runner for tests whose body closes, replaces or re-scopes the
//! process-wide session or bumps the lock generation: in a child such a test cannot
//! break the session binding an unrelated test (the form suites) is mid-check on.
//! The pattern is the lock tests' `isolated`; this is the single shared copy.

// The child does not run through Cargo: it is the already-built test binary, so Cargo
// needs no variable of its own. Windows needs the standard process/profile locations;
// the portable rows cover Unix test beds, temporary files and diagnostics. Everything
// else starts empty, then the pinned safety variables below are added explicitly.
const CHILD_ENV_ALLOWLIST: &[&str] = &[
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "COMSPEC",
    "PATH",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "HOME",
    "TMPDIR",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "RUST_BACKTRACE",
    "RUST_LOG",
];

// Give the child only the explicit allow-list. Enumerating app keys and removing only
// those leaves a spawn-time window: a parallel test can add an app key after the
// enumeration and have it inherited anyway.
fn copy_child_environment(command: &mut std::process::Command) {
    let inherited: Vec<(String, String)> = std::env::vars()
        .filter(|(key, _)| {
            CHILD_ENV_ALLOWLIST
                .iter()
                .any(|allowed| key.eq_ignore_ascii_case(allowed))
        })
        .collect();
    command.env_clear();
    for (key, value) in inherited {
        command.env(key, value);
    }
}

/// Run `body` in a child process unless already in it. `test_path` is the test's full
/// harness path (`session::tests::…`), which the child re-runs `--exact`.
pub(crate) fn run_in_child(test_path: &str, body: impl FnOnce()) {
    const CHILD: &str = "BIR_TEST_ISOLATED_CHILD";
    if std::env::var_os(CHILD).is_some_and(|running| running == test_path) {
        body();
        return;
    }
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    copy_child_environment(&mut command);
    command
        .args(["--exact", test_path, "--nocapture"])
        .env(CHILD, test_path);
    command
        .env("EBIR_TEST_ENV", "1")
        .env("BIR_AUTH_BYPASS", "1")
        .env("BUWIZ_NO_KEYCHAIN", "1")
        .env("BIR_SFTP_DRY_RUN", "1");
    let status = command.status().unwrap();
    assert!(status.success(), "{test_path}: the child failed");
}

/// The mass-entry form of the same isolation for the tests that only flip the state as a
/// side effect of exercising the machinery: one line at the top of the test, no closure.
/// Returns true in the parent once the child has run the test (the caller returns
/// immediately), false in the child where the body runs. Unlike the closure form the
/// harness cannot know the test path was written correctly — it is the thread's own name —
/// so a filter matching nothing must be impossible: the child has to report it ran the
/// one test, because an unmatched `--exact` filter exits successfully.
#[cfg(test)]
pub(crate) fn isolate() -> bool {
    if std::env::var_os("BIR_TEST_ISOLATED_CHILD").is_some() {
        return false;
    }
    let name = std::thread::current()
        .name()
        .unwrap_or_default()
        .to_string();
    let mut command =
        std::process::Command::new(std::env::current_exe().expect("test binary path"));
    copy_child_environment(&mut command);
    command
        .args(["--exact", name.as_str(), "--test-threads=1"])
        .env("BIR_TEST_ISOLATED_CHILD", name.as_str());
    command
        .env("EBIR_TEST_ENV", "1")
        .env("BIR_AUTH_BYPASS", "1")
        .env("BUWIZ_NO_KEYCHAIN", "1")
        .env("BIR_SFTP_DRY_RUN", "1");
    let output = command.output().expect("spawn child test");
    let log = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && log.contains("1 passed"),
        "child run of {name} failed or never ran: {}",
        log.lines().last().unwrap_or_default()
    );
    true
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Modules whose tests exist to exercise the process-wide session machinery or flip it
    /// as a side effect: every one of their tests runs in a child. Files with their own
    /// re-exec harness (`bir_module/lock_tests.rs`, `bir_module/reader_tests.rs`) are
    /// already isolated.
    const FLIPPER_MODULES: &[&str] = &[
        "src/session.rs",
        "src/room_session.rs",
        "src/client_session.rs",
        "agent/session.rs",
        "src/cloud_account.rs",
        "src/owner_lock_module.rs",
        "src/bir_module.rs",
        "agent/mod.rs",
    ];
    /// Gate-closing verbs no in-process test outside the flipper modules may call: signing
    /// out or locking flips the process-wide gate under parallel victims (#1004).
    const CLOSING_VERBS: &[&str] = &[
        "set_unlocked(false)",
        "sign_out()",
        "sign_out_inner",
        "clear_room_unlocked",
        "lock_room_unlocked",
    ];
    const CHILD_HARNESSED: &[&str] = &["bir_module/lock_tests.rs", "bir_module/reader_tests.rs"];

    fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let rel = path
                    .strip_prefix(dir.parent().unwrap())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }

    fn count_test_fns(text: &str) -> usize {
        let mut count = 0;
        let mut lines = text.lines().peekable();
        while let Some(line) = lines.next() {
            if line.trim() == "#[test]"
                && lines
                    .clone()
                    .take(3)
                    .any(|next| next.trim_start().starts_with("fn "))
            {
                count += 1;
            }
        }
        count
    }

    #[test]
    fn state_flipping_tests_run_in_child_processes() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        let mut failures = Vec::new();
        for (rel, text) in &files {
            if rel.ends_with("test_isolation.rs") {
                continue;
            }
            if CHILD_HARNESSED.iter().any(|exempt| rel.ends_with(exempt)) {
                continue;
            }
            if FLIPPER_MODULES.iter().any(|module| rel.ends_with(module)) {
                let tests = count_test_fns(text);
                // Either isolation entry point counts: the mass isolate() line or the
                // closure form run_in_child( wrapping the body.
                let wrapped = text.matches("test_isolation::isolate()").count()
                    + text.matches("test_isolation::run_in_child(").count();
                if tests != wrapped {
                    failures.push(format!(
                        "{rel}: {tests} tests but {wrapped} child-isolation calls — every test in a                          session-machinery module re-execs in a child so its flips die with the process"
                    ));
                }
                continue;
            }
            let Some(tests_start) = text.rfind("mod tests") else {
                continue;
            };
            let test_code = &text[tests_start..];
            for verb in CLOSING_VERBS {
                if test_code.contains(verb) {
                    failures.push(format!(
                        "{rel}: test code calls {verb} — a gate-closing verb outside the                          child-isolated modules flips the process-wide sign-in state under parallel                          tests; move the scenario into a flipper module or wrap it with                          crate::test_isolation::isolate()"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
