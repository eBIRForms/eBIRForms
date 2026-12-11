//! End-to-end `bir serve --detach` / `logs` / `status` / `shutdown`.
//!
//! Isolated temp DB + log + pid. Never opens the live app-group / `~/.taxman-ebir`
//! database.

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

struct Harness {
    bin: PathBuf,
    _dir: tempfile::TempDir,
    addr: Mutex<String>,
    token: &'static str,
    db: PathBuf,
    log: PathBuf,
    pid: PathBuf,
    /// `GPUI_AGENT_RUNTIME_DIR`: discovery records stay out of the user's
    /// real per-user runtime directory.
    runtime: PathBuf,
}

impl Harness {
    /// Ask the daemon itself to bind port 0. Allocating a port in the test and
    /// dropping it before the detached child binds leaves a gap another process
    /// can take; port 0 makes the daemon's own bind the allocation.
    fn new() -> Self {
        Self::at_addr("127.0.0.1:0".to_owned())
    }

    fn at_addr(addr: String) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let db = dir.path().join("bir_data.db");
        let log = dir.path().join("logs/bir-headless.log");
        let pid = dir.path().join("bir-headless.pid");
        let runtime = dir.path().join("gpui-agent-runtime");
        Self {
            bin: PathBuf::from(env!("CARGO_BIN_EXE_bir")),
            _dir: dir,
            addr: Mutex::new(addr),
            token: "detach-e2e-secret",
            db,
            log,
            pid,
            runtime,
        }
    }

    /// Keep an ephemeral listener held for a test whose purpose is a busy bind.
    fn new_holding_port() -> (Self, TcpListener) {
        let holder = TcpListener::bind("127.0.0.1:0").expect("ephemeral port");
        let addr = holder.local_addr().expect("addr").to_string();
        (Self::at_addr(addr), holder)
    }

    fn addr(&self) -> String {
        self.addr.lock().expect("agent addr").clone()
    }

    /// The daemon reports the ephemeral port it bound in its listening line;
    /// later status/shutdown commands must ask that address, not port 0.
    fn read_reported_addr(&self) -> bool {
        let Ok(body) = std::fs::read_to_string(&self.log) else {
            return false;
        };
        let Some(addr) = body.lines().find_map(|line| {
            line.strip_prefix("gpui-agent listening on ")
                .and_then(|rest| rest.split_whitespace().next())
        }) else {
            return false;
        };
        *self.addr.lock().expect("agent addr") = addr.to_owned();
        true
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.bin);
        cmd.args(args)
            .env("GPUI_AGENT", "1")
            .env("GPUI_AGENT_TOKEN", self.token)
            .env("GPUI_AGENT_ADDR", self.addr())
            .env("BIR_DATABASE_PATH", &self.db)
            .env("EBIR_TEST_ENV", "1")
            // The keychain is off for the child whatever features its build has.
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_HEADLESS_LOG", &self.log)
            .env("BIR_HEADLESS_PID", &self.pid)
            .env("GPUI_AGENT_LOG_REQUESTS", "1")
            .env("GPUI_AGENT_RUNTIME_DIR", &self.runtime)
            .env_remove("GPUI_AGENT_CONNECT_ID")
            .env_remove("GPUI_AGENT_INSECURE_NO_TOKEN");
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        // Bound every CLI wait. Unbounded `.output()` previously hung Windows CI
        // for ~6h when a detached child inherited piped stdio.
        self.run_deadline(args, Duration::from_secs(45))
    }

    fn run_deadline(&self, args: &[&str], budget: Duration) -> Output {
        let child = self
            .cmd(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("spawn {} {:?}: {error}", self.bin.display(), args));
        let child_pid = child.id();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        match rx.recv_timeout(budget) {
            Ok(Ok(output)) => output,
            Ok(Err(error)) => panic!("wait {} {:?}: {error}", self.bin.display(), args),
            Err(_) => {
                terminate_pid(child_pid);
                if let Some(daemon_pid) = self.live_pid() {
                    terminate_pid(daemon_pid);
                }
                panic!(
                    "timed out after {:?} waiting for {} {:?}\nlog:\n{}",
                    budget,
                    self.bin.display(),
                    args,
                    std::fs::read_to_string(&self.log).unwrap_or_default()
                );
            }
        }
    }

    fn wait_ready(&self) {
        let started = Instant::now();
        loop {
            self.read_reported_addr();
            let output = self.run(&["status"]);
            if output.status.success() {
                let body = String::from_utf8_lossy(&output.stdout);
                assert!(
                    body.contains("headless") || body.contains("hello") || body.contains("ok"),
                    "unexpected status stdout: {body}"
                );
                return;
            }
            if started.elapsed() > Duration::from_secs(20) {
                panic!(
                    "daemon never became ready at {}\nstatus stderr: {}\nlog:\n{}",
                    self.addr(),
                    String::from_utf8_lossy(&output.stderr),
                    std::fs::read_to_string(&self.log).unwrap_or_default()
                );
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn live_pid(&self) -> Option<u32> {
        let text = std::fs::read_to_string(&self.pid).ok()?;
        let pid: u32 = text.trim().parse().ok()?;
        if pid_alive(pid) { Some(pid) } else { None }
    }

    fn stop_daemon(&self) {
        let _ = self.run(&["shutdown"]);
        if let Some(pid) = self.live_pid() {
            terminate_pid(pid);
            let started = Instant::now();
            while pid_alive(pid) && started.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.stop_daemon();
    }
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        windows_pid_alive(pid)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

#[cfg(windows)]
fn windows_pid_alive(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
    }
    // SAFETY: Win32 process-query handles; closed before return.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE
    }
}

fn terminate_pid(pid: u32) {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Whether the daemon's exit has been observed: the process is gone, or it
/// has already finished far enough to remove its pid file.
fn daemon_exit_seen(pid: u32, pid_file: &Path) -> bool {
    !pid_alive(pid) || !pid_file.exists()
}

/// Wait for the daemon's exit event, returning false only when `budget` is
/// exhausted with both the process and its pid file still present.
fn wait_for_daemon_exit(pid: u32, pid_file: &Path, budget: Duration) -> bool {
    let started = Instant::now();
    loop {
        if daemon_exit_seen(pid, pid_file) {
            return true;
        }
        if started.elapsed() >= budget {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Wait specifically for the process itself, not for the weaker exit signs a missing pid file can
/// give. A detached crash log is complete only after the crashing process has finished writing it.
fn wait_for_process_exit(pid: u32, budget: Duration) -> bool {
    let started = Instant::now();
    loop {
        if !pid_alive(pid) {
            return true;
        }
        if started.elapsed() >= budget {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn wait_log_contains(path: &Path, needle: &str, budget: Duration) -> String {
    let started = Instant::now();
    loop {
        let body = std::fs::read_to_string(path).unwrap_or_default();
        if body.contains(needle) {
            return body;
        }
        if started.elapsed() > budget {
            panic!("log {} never contained {needle:?}:\n{body}", path.display());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// L1: the real detached child installs logging before it serves, so a panic carrying a TIN reaches
/// bir-headless.log only masked. Pre-fix the raw default hook printed the payload straight into the log.
#[test]
fn a_panic_in_the_detached_daemon_is_masked_in_its_log() {
    let harness = Harness::new();
    let tin = "12345678900005";
    let mut cmd = harness.cmd(&["serve", "--detach"]);
    cmd.env(
        "BIR_TEST_PANIC_ON_START",
        format!("detached-proof panic tin={tin}"),
    );
    let output = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("spawn serve --detach");
    assert!(
        output.status.success(),
        "detach failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let pid: u32 = stdout
        .lines()
        .find_map(|line| line.strip_prefix("pid=")?.parse().ok())
        .unwrap_or_else(|| panic!("pid line in {stdout}"));
    wait_log_contains(&harness.log, "***-***-789-00005", Duration::from_secs(20));
    terminate_pid(pid);
    assert!(
        wait_for_process_exit(pid, Duration::from_secs(20)),
        "the detached daemon must finish before its log is checked"
    );
    let body = std::fs::read_to_string(&harness.log).expect("detached log");
    assert!(
        !body.contains(tin),
        "the raw TIN must never reach the daemon log:\n{body}"
    );
    assert!(
        body.contains("detached-proof panic"),
        "the panic message survives, masked:\n{body}"
    );
    harness.stop_daemon();
}

#[test]
fn logs_without_file_is_a_clear_error() {
    let harness = Harness::new();
    let output = harness.run(&["logs"]);
    assert!(!output.status.success(), "missing log must fail");
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("no bir-headless log"), "{err}");
    assert!(err.contains("serve --detach"), "{err}");
}

#[test]
fn daemon_exit_wait_times_out_while_the_process_and_pid_file_remain() {
    let dir = tempfile::tempdir().expect("temp dir");
    let pid_file = dir.path().join("daemon.pid");
    let pid = std::process::id();
    std::fs::write(&pid_file, format!("{pid}\n")).expect("pid file");
    assert!(
        pid_alive(pid),
        "the control process itself must be visible as alive"
    );
    assert!(
        !wait_for_daemon_exit(pid, &pid_file, Duration::from_millis(150)),
        "a process that does not stop must not satisfy the exit wait"
    );
}

#[test]
fn detach_status_logs_follow_shutdown_and_second_detach() {
    let harness = Harness::new();

    let detached = harness.run(&["serve", "--detach"]);
    let stdout = String::from_utf8_lossy(&detached.stdout);
    let stderr = String::from_utf8_lossy(&detached.stderr);
    assert!(
        detached.status.success(),
        "detach failed: status={:?} stdout={stdout} stderr={stderr}",
        detached.status
    );
    assert!(stdout.contains("pid="), "{stdout}");
    assert!(
        stdout.contains(&harness.log.display().to_string()),
        "stdout should print log path\n{stdout}"
    );
    let pid: u32 = stdout
        .lines()
        .find_map(|line| line.strip_prefix("pid=")?.parse().ok())
        .unwrap_or_else(|| panic!("pid line in {stdout}"));
    assert!(
        pid_alive(pid),
        "detached pid {pid} died immediately; log:\n{}",
        std::fs::read_to_string(&harness.log).unwrap_or_default()
    );

    harness.wait_ready();
    wait_log_contains(&harness.log, "gpui-agent listening", Duration::from_secs(5));
    assert_ne!(
        harness
            .addr()
            .parse::<std::net::SocketAddr>()
            .expect("reported agent addr")
            .port(),
        0,
        "the daemon must report the ephemeral port it bound"
    );
    assert_eq!(harness.live_pid(), Some(pid));

    let dumped = harness.run(&["logs"]);
    assert!(
        dumped.status.success(),
        "{}",
        String::from_utf8_lossy(&dumped.stderr)
    );
    let dump_body = String::from_utf8_lossy(&dumped.stdout);
    assert!(
        dump_body.contains("gpui-agent listening"),
        "logs dump missing listen banner:\n{dump_body}"
    );

    let tailed = harness.run(&["logs", "--tail", "2"]);
    assert!(tailed.status.success());

    let mut follow = harness
        .cmd(&["logs", "--follow"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("logs --follow");
    let stdout_pipe = follow.stdout.take().expect("follow stdout");
    let collected = Arc::new(Mutex::new(String::new()));
    let collected_thread = collected.clone();
    thread::spawn(move || {
        let reader = BufReader::new(stdout_pipe);
        for line in reader.lines() {
            let Ok(line) = line else {
                break;
            };
            collected_thread.lock().expect("lock").push_str(&line);
            collected_thread.lock().expect("lock").push('\n');
        }
    });

    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        if collected
            .lock()
            .expect("lock")
            .contains("gpui-agent listening")
        {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        collected
            .lock()
            .expect("lock")
            .contains("gpui-agent listening"),
        "follow never dumped existing listen line: {:?}",
        collected.lock().expect("lock")
    );

    let hello = harness.run(&["status"]);
    assert!(
        hello.status.success(),
        "{}",
        String::from_utf8_lossy(&hello.stderr)
    );

    let started = Instant::now();
    loop {
        let body = collected.lock().expect("lock").clone();
        if body.contains("op=hello") {
            break;
        }
        if started.elapsed() > Duration::from_secs(8) {
            panic!(
                "follow never saw request-log hello line\ncollected:\n{body}\nlog:\n{}",
                std::fs::read_to_string(&harness.log).unwrap_or_default()
            );
        }
        thread::sleep(Duration::from_millis(50));
    }

    let _ = follow.kill();
    let _ = follow.wait();

    let second = harness.run(&["serve", "--detach"]);
    assert!(
        !second.status.success(),
        "second detach must fail while the daemon is running"
    );
    let second_err = String::from_utf8_lossy(&second.stderr);
    assert!(
        second_err.contains("already running") || second_err.contains("in use"),
        "second detach error should mention the live instance:\n{second_err}"
    );

    // Negative control: before shutdown is sent, the live daemon must not
    // satisfy the same exit wait the post-shutdown assertion uses.
    assert!(
        !wait_for_daemon_exit(pid, &harness.pid, Duration::from_millis(150)),
        "negative control failed: the running daemon already looked stopped"
    );

    let stop = harness.run(&["shutdown"]);
    assert!(
        stop.status.success(),
        "shutdown failed: {}",
        String::from_utf8_lossy(&stop.stderr)
    );
    if !wait_for_daemon_exit(pid, &harness.pid, Duration::from_secs(30)) {
        panic!(
            "shutdown left the daemon's process alive (pid {pid}, alive={}) or its pid file present ({})",
            pid_alive(pid),
            harness.pid.exists()
        );
    }

    let started = Instant::now();
    loop {
        let after = harness.run(&["status"]);
        if !after.status.success() {
            break;
        }
        if started.elapsed() > Duration::from_secs(10) {
            panic!("status still succeeds after shutdown");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn foreground_serve_without_detach_still_refuses_busy_bind() {
    // Held since allocation, not re-bound after `Harness::new` dropped it.
    let (harness, holder) = Harness::new_holding_port();
    let output = harness.run(&["serve"]);
    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("in use"), "{err}");
    drop(holder);
}
