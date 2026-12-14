//! Long-running headless AgentHost (`bir serve`).
//!
//! Mirrors gpui-agent `apps/todo-headless`: clap `serve` (default) / `status` /
//! `shutdown` / `logs`, `from_env` + `spawn_mailbox_named`, no GPU window. Opens
//! the room of the account in the saved sign-in, or the legacy file only while
//! the saved account's own claim names it ([`serve_database_path`]; or `BIR_DATABASE_PATH` in a debug or test
//! run), not `Database::open_ephemeral()`. Starts the same in-process SFTP submission cron as shell GUI.
//! There is no protocol `Op::Yield`. Exclusivity is TCP bind + live-DB owner
//! lock. `serve --wait` (also `bir --wait`) polls until both are free.
//! `serve --detach` backgrounds the daemon (Docker `-d`); `logs --follow`
//! attaches to the logfile.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bir_core::db::{self, Database};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use gpui_agent::DEFAULT_ADDR_STR;
use gpui_agent::client::AgentClient;
use gpui_agent::mailbox::AgentMailbox;
use gpui_agent::protocol::Op;
use gpui_agent::security::from_env;
use gpui_agent::server::spawn_mailbox_named;

use super::APP;

macro_rules! redacted_eprintln {
    ($($arg:tt)*) => {
        bir_core::logging::redacted_stderr(&format!($($arg)*))
    };
}

/// One start-up failure line into the daemon log beside the stderr report. A serve running
/// in-process or in a foreground terminal keeps no capture of that stderr, so a dead start-up
/// otherwise reads as a bare refusal with an empty log — the matrix failure that could not
/// explain itself. A detached child already writes its stderr into the log; teeing there
/// would double every line. The line passes the same secret mask as every log write, and the
/// person's home folder never reaches it.
fn tee_startup_failure(line: &str) {
    if std::env::var_os(headless_daemon::DETACHED_ENV).is_some() {
        return;
    }
    use std::io::Write;
    let mut text = bir_core::logging::redact_secrets(line);
    for variable in ["HOME", "USERPROFILE"] {
        if let Some(home) = std::env::var_os(variable)
            && !home.is_empty()
        {
            text = text.replace(&home.to_string_lossy().into_owned(), "~");
        }
    }
    if let Ok(mut file) = headless_daemon::ensure_log_file(&headless_daemon::log_path()) {
        let _ = writeln!(file, "{text}");
    }
}

/// The executable the discovery record names. The binary is `bir`, as is the NSH app's record, so the daemon keeps
/// the old name here: `bir-mcp` reads it as headless mode and `connect_running` finds the daemon by it.
const RECORD_EXECUTABLE: &str = "bir-headless";
use super::headless_daemon;
use super::request_log;
use super::session::Session;

/// Headless BIR daemon: app domain logic, no GPUI / GPU window.
///
/// Bind policy comes from `from_env` (`GPUI_AGENT=1`, loopback default).
#[derive(Parser, Debug)]
#[command(name = "bir")]
struct Cli {
    /// Poll until bind and the live-DB owner lock are free, then serve.
    /// Without this flag, a busy bind or lock exits immediately.
    #[arg(long, global = true)]
    wait: bool,
    /// Background `serve` (Docker `-d`). Print pid + log path and exit.
    /// Only valid with `serve`. Follow later with `logs --follow`.
    #[arg(long, global = true)]
    detach: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
enum Command {
    /// Bind the agent protocol and serve until shutdown (default).
    Serve,
    /// Print hello/ready from a running daemon.
    Status,
    /// Ask a running daemon to exit.
    Shutdown,
    /// Dump or follow the daemon logfile (`docker logs` / `tail -f`).
    Logs {
        /// Follow new lines (`docker logs -f` / `tail -f`). Ctrl-C exits.
        #[arg(long, short = 'f')]
        follow: bool,
        /// Show only the last N lines (like `docker logs --tail N`).
        #[arg(long, value_name = "N")]
        tail: Option<usize>,
    },
}

/// The start-up panic the test hook asks for, or none. The whole read exists only in debug
/// builds: in a release build the `if` below is compiled out with the variable's name, so a
/// release binary carries no reference to the hook and it can never be armed there.
fn test_panic_on_start_armed() -> Option<String> {
    #[cfg(debug_assertions)]
    if bir_core::test_env::var_os("EBIR_TEST_ENV").is_some()
        && let Ok(message) = bir_core::test_env::var("BIR_TEST_PANIC_ON_START")
    {
        return Some(message);
    }
    None
}

pub fn run() -> ExitCode {
    // First, before any record: without it a real `serve --detach` panic went raw into bir-headless.log, TINs and all.
    bir_core::logging::install(bir_core::logging::InstallOptions {
        stdout: true,
        developer_mode: bir_core::logging::developer_mode_enabled(),
        default_filter: "warn,bir_app_api=info,bir_core=info,js=warn",
    });
    // Test-only hook: the detached-daemon logging proof needs a real panic carrying a TIN inside the real
    // child after it is serving. Debug builds only — a release binary does not carry the hook at all, so the
    // variable's name is not in it and nothing can arm it there.
    if let Some(message) = test_panic_on_start_armed() {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            panic!("{message}");
        });
    }
    bir_core::notification::enable_desktop_delivery();
    bir_core::env_file::load_dotenv().ok();
    match run_cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn executable_stem(argv0: &str) -> &str {
    let stem = std::path::Path::new(argv0)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("bir");
    if stem.is_empty() { "bir" } else { stem }
}

fn parse_cli() -> Cli {
    let mut command = Cli::command();
    if let Some(argv0) = std::env::args().next() {
        command.set_bin_name(executable_stem(&argv0));
    }
    let matches = command.get_matches();
    Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit())
}

fn run_cli() -> Result<(), ExitCode> {
    let cli = parse_cli();
    let command = cli.command.unwrap_or(Command::Serve);
    if cli.detach && !matches!(command, Command::Serve) {
        redacted_eprintln!("--detach is only valid with `serve` (example: bir serve --detach)");
        return Err(ExitCode::from(2));
    }
    match command {
        Command::Serve if cli.detach => detach_serve(cli.wait),
        Command::Serve => serve(cli.wait),
        Command::Status => status(),
        Command::Shutdown => shutdown(),
        Command::Logs { follow, tail } => logs(follow, tail),
    }
}

/// What `bir-headless serve` answers when there is no saved sign-in, or no room for it.
pub const NOT_SIGNED_IN: &str = "Sign in in the Buwiz Forms app first.";

/// The database `bir-headless serve` opens (accounts-and-lock PLAN §A.2, decided), in
/// `db::app_database_path`'s order:
/// - where single-room mode is allowed (a debug build or a test environment), the file an explicit
///   `BIR_DATABASE_PATH` names, as before; a debug build's separate dev database;
/// - the room of the account in the saved sign-in, found through `device.db`'s `rooms`;
/// - while no room exists yet (no `rooms/` folder: every install until A3a), the legacy `data_dir()/bir_data.db`
///   only when the durable claim record names the saved account as its claimant.
///
/// Otherwise it refuses with [`NOT_SIGNED_IN`]. It never creates `data_dir()/bir_data.db` or a room, and it never
/// makes `device.db`.
pub fn serve_database_path() -> Result<std::path::PathBuf, String> {
    serve_database_path_and_account().map(|(path, _)| path)
}

/// [`serve_database_path`] plus the stored sign-in its one read saw — #3: the read that picks
/// the room is the read the daemon captures its expected owner from, and it happens inside
/// serve's retry loop, so a `--wait` retry never opens the new account's room under the old
/// account's expectation. Single-room and dev modes carry the same read: the daemon's
/// sign-in check means the same there.
fn serve_database_path_and_account() -> Result<
    (
        std::path::PathBuf,
        Option<bir_core::cloud_account::StoredAccount>,
    ),
    String,
> {
    if let Some(why) = ignored_override_refusal(db::ignored_database_path().as_deref()) {
        return Err(why);
    }
    // #648: a read ERROR is not a sign-in state. Riding out as nobody here would open the
    // legacy file or the nobody refusal as if signed out — hiding a corrupt or unreadable
    // sign-in. Fail closed with a plain line instead.
    let stored = match bir_core::cloud_account::load_stored_account_shared() {
        Ok(stored) => stored,
        Err(error) => {
            return Err(format!(
                "refusing to start: the stored sign-in does not read ({error}); fix or remove it — serve does not ride out as nobody"
            ));
        }
    };
    if let Some(named) = db::single_room_database() {
        return Ok((named, stored));
    }
    if let Some(dev) = bir_core::dev_mode::dev_database_path() {
        return Ok((dev, stored));
    }
    serve_database_for(&bir_core::rooms::Layout::here(), stored.as_ref()).map(|path| (path, stored))
}

/// Why `serve` refuses a database it was named but would not obey (`BIR_DATABASE_PATH` or the in-process name in a
/// release build outside a test environment, accounts-and-lock I3): rather than run, and its cron, on the live data the
/// caller did not ask for. `None` when nothing is named, or the name is obeyed.
pub(crate) fn ignored_override_refusal(ignored: Option<&std::path::Path>) -> Option<String> {
    ignored.map(|path| {
        format!(
            "refusing to start: BIR_DATABASE_PATH ({}) is ignored in a release build outside a test environment, \
             so serve would open the live data instead; unset it, or use a debug build or EBIR_TEST_ENV=1.",
            path.display()
        )
    })
}

/// [`serve_database_path`] after single-room mode: the signed-in room under `layout`, else the legacy file while no
/// room exists, else [`NOT_SIGNED_IN`] (or why the device store could not be read, once rooms exist).
pub(crate) fn serve_database_for(
    layout: &bir_core::rooms::Layout,
    stored: Option<&bir_core::cloud_account::StoredAccount>,
) -> Result<std::path::PathBuf, String> {
    let room = signed_in_room_database(layout, stored);
    if room.is_ok() || layout.has_rooms() {
        return room;
    }
    let legacy = layout.legacy_database();
    // #648 + #527 box 13: the legacy file is the account-less single database from before
    // rooms. A sign-in alone is not ownership of it. Serve may open it only while the durable
    // claim record names this account as the claimant; before that claim exists it is nobody's
    // to serve, and after another account's claim it is never this account's.
    if !legacy.is_file() {
        return Err(NOT_SIGNED_IN.to_owned());
    }
    let Some(stored) = stored else {
        return Err("refusing to start: the legacy single database exists but nobody is signed in; serve does not open account-less data".to_owned());
    };
    if legacy_claimed_by(layout, stored) {
        Ok(legacy)
    } else {
        Err("refusing to start: the legacy single database exists but this account has not claimed it; serve does not open another account's data".to_owned())
    }
}

/// Whether the durable legacy-claim record names `stored` as the account that claimed the older
/// install's data. Any missing or unreadable proof is false: the server fails closed.
fn legacy_claimed_by(
    layout: &bir_core::rooms::Layout,
    stored: &bir_core::cloud_account::StoredAccount,
) -> bool {
    if !layout.device_db().is_file() {
        return false;
    }
    let Ok(origin) = bir_core::rooms::room_origin(&stored.server_url) else {
        return false;
    };
    let Ok(claim) = bir_core::legacy_claim::LegacyClaim::at(layout.clone()) else {
        return false;
    };
    let Ok(Some(record)) = claim.record() else {
        return false;
    };
    record.origin.as_deref() == Some(origin.as_str())
        && record.user_id.as_deref() == Some(stored.user_id.as_str())
}

/// The room file of `stored`'s account under `layout`, if `rooms` has it and the file is there.
pub(crate) fn signed_in_room_database(
    layout: &bir_core::rooms::Layout,
    stored: Option<&bir_core::cloud_account::StoredAccount>,
) -> Result<std::path::PathBuf, String> {
    let stored = stored.ok_or_else(|| NOT_SIGNED_IN.to_owned())?;
    let store = bir_core::rooms::DeviceStore::open_existing(layout)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| NOT_SIGNED_IN.to_owned())?;
    match bir_core::rooms::room_for(Some(&store), &stored.server_url, &stored.user_id) {
        Ok(bir_core::rooms::RoomLookup::Known(room)) => {
            let path = layout.room_database(&room.room_id);
            // R1(c): serve is a separate process that never runs the claim's start(). While the
            // record is at Copied or past it but not yet HashChecked — the move's hash evidence
            // still at stake (the orchestrator's widened ruling) — opening the room file would
            // migrate its bytes and close the move unfinished, so the room does not answer here.
            // The smaller fix of the two the reviewer offered: refuse, rather than running start()
            // in serve.
            if let Err(message) =
                bir_core::legacy_claim::room_move_evidence_clear(layout, &room.room_id)
            {
                return Err(format!("{message}; serve refuses the room"));
            }
            if path.is_file() {
                Ok(path)
            } else {
                Err(NOT_SIGNED_IN.to_owned())
            }
        }
        Ok(bir_core::rooms::RoomLookup::New { .. }) | Err(_) => Err(NOT_SIGNED_IN.to_owned()),
    }
}

/// Open the database [`serve_database_path`] names. Never ephemeral.
///
/// Uses [`db::open_serve_database_at`] (`Database::open` + exclusive owner lock),
/// not `open_or_recreate`: a daemon must not quarantine a taxpayer DB.
pub fn open_serve_database() -> Result<(Database, std::path::PathBuf), String> {
    open_serve_database_with_account().map(|(opened, path, _)| (opened, path))
}

/// [`open_serve_database`] plus the stored sign-in of the read that picked the room (#3).
fn open_serve_database_with_account() -> Result<
    (
        Database,
        std::path::PathBuf,
        Option<bir_core::cloud_account::StoredAccount>,
    ),
    String,
> {
    let (path, stored) = serve_database_path_and_account()?;
    db::open_serve_database_at(&path)
        .map(|(opened, opened_path)| (opened, opened_path, stored))
        .map_err(|error| format_serve_open_error(&path, error))
}

fn format_serve_open_error(path: &std::path::Path, error: db::DbError) -> String {
    if matches!(error, db::DbError::LiveDatabaseInUse(_)) {
        error.to_string()
    } else {
        format!(
            "failed to open live database {}: {error} \
             (bir will not quarantine or recreate this file; \
             shell GUI uses open_or_recreate on the same default path)",
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "database".to_owned())
        )
    }
}

pub fn bind_failure_message(addr: SocketAddr, error: &std::io::Error) -> String {
    if error.kind() == ErrorKind::AddrInUse {
        format!(
            "gpui-agent bind {addr} is in use. Quit shell GUI (in-process mailbox) \
             or this `bir` instance, or set GPUI_AGENT_ADDR. Two AgentHosts \
             must not share a bind (GUI embed vs headless). \
             `bir serve --wait` polls until the port and live-DB lock are free."
        )
    } else {
        format!("gpui-agent failed to bind {addr}: {error}")
    }
}

/// Why `serve` cannot start yet. No protocol `Op::Yield`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServeBlocker {
    BindInUse,
    DatabaseInUse(std::path::PathBuf),
}

/// Occupy `addr` without `listen`.
///
/// `TcpListener::bind` listens. A client can finish the TCP handshake into
/// that backlog before anything calls `accept`. On Windows, dropping the
/// listener without `accept` still lets a later socket bind and log that it
/// is listening, but new agent handshakes on the port then fail. `serve
/// --wait` polls this probe while a client may already be connecting, so the
/// probe must not listen. Connection attempts get refused; the port is still
/// busy for a real bind.
struct PortProbe {
    _socket: socket2::Socket,
}

impl PortProbe {
    fn bind(addr: SocketAddr) -> std::io::Result<Self> {
        let domain = match addr {
            SocketAddr::V4(_) => socket2::Domain::IPV4,
            SocketAddr::V6(_) => socket2::Domain::IPV6,
        };
        let socket =
            socket2::Socket::new(domain, socket2::Type::STREAM, Some(socket2::Protocol::TCP))?;
        if addr.is_ipv6() {
            socket.set_only_v6(true)?;
        }
        socket.set_reuse_address(false)?;
        socket.bind(&socket2::SockAddr::from(addr))?;
        Ok(Self { _socket: socket })
    }
}

/// Probe bind then the live-DB sidecar lock. Does not keep either.
pub fn serve_blocker(addr: SocketAddr) -> Result<Option<ServeBlocker>, String> {
    match PortProbe::bind(addr) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            return Ok(Some(ServeBlocker::BindInUse));
        }
        Err(error) => return Err(format!("gpui-agent failed to bind {addr}: {error}")),
    }
    // #648: the sign-in is read ONCE here and passed down — the database-in-use answer
    // carries the same read rather than taking a second one that could disagree with it.
    let path = serve_database_path()?;
    match db::try_acquire_live_owner_lock(&path) {
        Ok(lock) => drop(lock),
        Err(db::DbError::LiveDatabaseInUse(_)) => {
            return Ok(Some(ServeBlocker::DatabaseInUse(path)));
        }
        Err(error) => {
            return Err(format!(
                "failed to probe live DB lock {}: {error}",
                path.display()
            ));
        }
    }
    Ok(None)
}

/// If `wait` is false, the first blocker is an error. If true, poll until clear.
pub fn wait_until_unblocked(addr: SocketAddr, wait: bool) -> Result<(), String> {
    let mut last: Option<ServeBlocker> = None;
    let mut last_print = Instant::now() - Duration::from_secs(10);
    loop {
        match serve_blocker(addr)? {
            None => return Ok(()),
            Some(blocker) if wait => {
                if last.as_ref() != Some(&blocker) || last_print.elapsed() >= Duration::from_secs(2)
                {
                    match blocker {
                        ServeBlocker::BindInUse => {
                            redacted_eprintln!("waiting for bind {addr} …")
                        }
                        ServeBlocker::DatabaseInUse(_) => {
                            redacted_eprintln!("waiting for live DB owner lock …")
                        }
                    }
                    last = Some(blocker);
                    last_print = Instant::now();
                }
                thread::sleep(Duration::from_millis(200));
            }
            Some(ServeBlocker::BindInUse) => {
                return Err(bind_failure_message(
                    addr,
                    &std::io::Error::from(ErrorKind::AddrInUse),
                ));
            }
            Some(ServeBlocker::DatabaseInUse(path)) => {
                return Err(db::DbError::LiveDatabaseInUse(path).to_string());
            }
        }
    }
}

/// Live `default_database_path()` (no `BIR_DATABASE_PATH`) requires a token.
/// `from_env` already default-denies untokened binds; this still refuses
/// `GPUI_AGENT_INSECURE_NO_TOKEN=1` against the live taxpayer file.
pub fn live_database_token_required(token_set: bool, using_path_override: bool) -> bool {
    !using_path_override && !token_set
}

fn load_serve_config() -> Result<gpui_agent::security::AgentConfig, ExitCode> {
    // First: a named database this build would not obey opens nothing (accounts-and-lock I3).
    if let Some(why) = ignored_override_refusal(db::ignored_database_path().as_deref()) {
        redacted_eprintln!("{why}");
        tee_startup_failure(&why);
        return Err(ExitCode::from(2));
    }
    let config = match from_env() {
        Ok(Some(config)) => config,
        Ok(None) => {
            let message = "bir serve is an automation host. Start it with GPUI_AGENT=1.\n\
                 Example:\n\
                 export GPUI_AGENT=1\n\
                 export GPUI_AGENT_TOKEN=dev-secret\n\
                 export GPUI_AGENT_ADDR=127.0.0.1:17421\n\
                 cargo run --locked -p bir-cli -- serve\n\
                 (GPUI_AGENT_INSECURE_NO_TOKEN=1 is demo-only; never against the live DB)";
            redacted_eprintln!("{message}");
            tee_startup_failure(message);
            return Err(ExitCode::from(2));
        }
        Err(error) => {
            redacted_eprintln!("refusing to start automation: {error}");
            tee_startup_failure(&format!("refusing to start automation: {error}"));
            return Err(ExitCode::from(2));
        }
    };

    let token_set = config.token.is_some();
    // Single-room mode only where it is allowed (accounts-and-lock I3): in a release build an explicit path is
    // ignored, so the signed-in account's room is the live database and the token is required.
    let using_path_override = db::single_room_database().is_some();
    if live_database_token_required(token_set, using_path_override) {
        let message = "refusing to open the live app database (the signed-in account's room) without GPUI_AGENT_TOKEN.\n\
             export GPUI_AGENT_TOKEN=... (never log the value). \
             CI may set BIR_DATABASE_PATH to a temp file.";
        redacted_eprintln!("{message}");
        tee_startup_failure(message);
        return Err(ExitCode::from(2));
    }
    Ok(config)
}

fn detach_serve(wait: bool) -> Result<(), ExitCode> {
    let config = load_serve_config()?;
    if !wait {
        if let Some(pid) = headless_daemon::live_pid(&headless_daemon::pid_path()) {
            redacted_eprintln!("{}", headless_daemon::already_running_message(pid));
            return Err(ExitCode::from(2));
        }
        if let Err(error) = wait_until_unblocked(config.addr, false) {
            redacted_eprintln!("{error}");
            return Err(ExitCode::from(if error.contains("already open") {
                1
            } else {
                2
            }));
        }
    }

    let exe = std::env::current_exe().map_err(|error| {
        redacted_eprintln!("failed to resolve the bir executable: {error}");
        ExitCode::from(2)
    })?;
    match headless_daemon::spawn_detached_serve(&exe, wait) {
        Ok(info) => {
            print!("{}", headless_daemon::format_detach_report(&info));
            redacted_eprintln!(
                "detached. follow with: bir logs --follow   (log {})",
                info.log_path.display()
            );
            Ok(())
        }
        Err(error) => {
            redacted_eprintln!("{error}");
            Err(ExitCode::from(2))
        }
    }
}

fn logs(follow: bool, tail: Option<usize>) -> Result<(), ExitCode> {
    let path = headless_daemon::log_path();
    if !path.exists() {
        redacted_eprintln!("{}", headless_daemon::missing_log_message(&path));
        return Err(ExitCode::from(1));
    }
    let stop = std::sync::atomic::AtomicBool::new(false);
    headless_daemon::dump_or_follow(&path, follow, tail, &stop, &mut std::io::stdout()).map_err(
        |error| {
            redacted_eprintln!("failed to read {}: {error}", path.display());
            ExitCode::from(1)
        },
    )
}

struct ServePidGuard;

impl Drop for ServePidGuard {
    fn drop(&mut self) {
        headless_daemon::remove_pid_file_if_current(&headless_daemon::pid_path());
    }
}

/// True when a loopback client finishes the TCP handshake.
///
/// On Windows, `bind` + `listen` can succeed on a port whose previous
/// listener was closed, while every new handshake still fails. Logging
/// "listening" is not readiness. `serve --wait` drops that socket and
/// binds again instead of publishing a pid for a deaf port.
fn listener_accepts(addr: SocketAddr) -> bool {
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok()
}

fn abandon_deaf_listener(addr: SocketAddr, shutdown: &std::sync::atomic::AtomicBool) {
    shutdown.store(true, std::sync::atomic::Ordering::SeqCst);
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if PortProbe::bind(addr).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

pub(crate) const ACCOUNT_CHANGED: &str = "the signed-in account changed; start bir serve again";

type HeadlessRoomSlot = Arc<Mutex<Option<Arc<Mutex<Database>>>>>;

/// The running serve loop's shared account-change flag. The session-ended hook is process-global,
/// while the flag is per serve loop, so the loop deposits its flag here when it starts.
static SERVE_ACCOUNT_CLOSE: Mutex<Option<Arc<std::sync::atomic::AtomicBool>>> = Mutex::new(None);
static SERVE_ACCOUNT_OWNER: Mutex<Option<bir_core::account_session::OwnerKey>> = Mutex::new(None);
static SERVE_SESSION_HOOK_REGISTERED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The daemon's session-ended hook: the session machine clears the saved sign-in only when it is
/// the failed credential, then the serve loop closes if its account is gone or changed. The
/// account read after the machine run also covers another hook having cleared the credential first
/// in the one test process that exercises the GUI and the daemon together.
fn serve_session_ended(
    owner: bir_core::account_session::OwnerKey,
    epoch: u64,
    failed_refresh_token: String,
) {
    let ended = crate::session::server_ended(owner, epoch, failed_refresh_token);
    let expected = SERVE_ACCOUNT_OWNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let account_changed = match stored_owner_and_server() {
        Ok(read) => read.map(|(current, _, _)| current) != expected,
        Err(_) => false,
    };
    if !ended && !account_changed {
        tracing::info!("serve session-ended ignored: the stored credential is not the failed one");
        return;
    }
    if let Some(flag) = SERVE_ACCOUNT_CLOSE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

fn stored_owner_and_server()
-> Result<Option<(bir_core::account_session::OwnerKey, String, bool)>, String> {
    // #4: the shared read holds the account-session lock the save writes under — a same-owner
    // refresh is never read back in its write window — and an unchanged file (by content,
    // within the cache's bounded life) answers from memory, so a batch costs no keychain call.
    // N7: a read ERROR is not a sign-in state: it rides out as Err, never as nobody.
    let stored =
        bir_core::cloud_account::load_stored_account_shared().map_err(|error| error.to_string())?;
    let Some(stored) = stored else {
        return Ok(None);
    };
    let Some(owner) = bir_core::account_session::OwnerKey::of(&stored) else {
        return Ok(None);
    };
    Ok(Some((owner, stored.server_url, stored.practice)))
}

/// How the per-request account check failed (N7): a definite change — a different owner, or
/// definitely nobody — ends the daemon; a read ERROR refuses only that batch: the file is
/// mid-write or briefly unreadable, and the app treats a read error as "nothing closes", so
/// the daemon keeps running and exits only on a definite different owner or a definite nobody.
/// The open room belongs to the stored sign-in captured when serve started; any owner or
/// server change, including an empty store, ends that room's use.
pub(crate) enum AccountRefusal {
    Changed,
    ReadError(String),
}

impl std::fmt::Display for AccountRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Changed => write!(f, "{ACCOUNT_CHANGED}"),
            Self::ReadError(error) => write!(
                f,
                "the saved sign-in could not be read ({error}); the batch is refused, the daemon keeps running"
            ),
        }
    }
}

fn headless_account_error(
    expected: &Option<(bir_core::account_session::OwnerKey, String)>,
) -> Result<Option<bir_core::account_session::OwnerKey>, AccountRefusal> {
    headless_account_error_with_practice(expected)
        .map(|owner| owner.map(|(owner, _practice)| owner))
}

fn headless_account_error_with_practice(
    expected: &Option<(bir_core::account_session::OwnerKey, String)>,
) -> Result<Option<(bir_core::account_session::OwnerKey, bool)>, AccountRefusal> {
    // The owner is the account: the normalised origin key, so a trailing slash or a server
    // string rewrite resolving to the same origin is not a change (#4). The raw server string
    // rides in the tuple for the capture site only; it is never compared here.
    let read = stored_owner_and_server().map_err(AccountRefusal::ReadError)?;
    let owner = read.map(|(owner, _, practice)| (owner, practice));
    if owner.as_ref().map(|(owner, _)| owner.clone())
        != expected.as_ref().map(|(owner, _)| owner.clone())
    {
        return Err(AccountRefusal::Changed);
    }
    Ok(owner)
}

/// The daemon cron's room source: the same account check on every tick, with the handle held in
/// a slot so a change can really close the room instead of leaving the cron's Arc behind.
fn headless_room_source(
    slot: HeadlessRoomSlot,
    expected: Option<(bir_core::account_session::OwnerKey, String)>,
    close_flag: Arc<std::sync::atomic::AtomicBool>,
) -> bir_core::background_cron::RoomSource {
    Arc::new(move || {
        let owner = match headless_account_error_with_practice(&expected) {
            Ok(owner) => owner,
            Err(AccountRefusal::ReadError(_)) => {
                // N7: a read error is not an account change — no room this tick, no close.
                return None;
            }
            Err(AccountRefusal::Changed) => {
                // THE RULING: the first refusal from the worker's tick asks the serve loop for
                // the one shared close and the exit — the daemon does not live on.
                close_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                bir_core::account_session::cache_owner(None);
                return None;
            }
        };
        // Practice evidence fails closed: the row or the stored bit makes practice until a
        // fresh server-confirmed not-practice clears it. With no evidence at all an ordinary
        // account follows main's path even while the account server is unreachable.
        let owner_key = owner.as_ref().map(|(owner, _)| owner.clone());
        let stored = bir_core::cloud_account::load_stored_account_shared()
            .ok()
            .flatten();
        let row_practice = owner_key
            .as_ref()
            .map(|owner| {
                bir_core::rooms::device_store_here()
                    .with(false, |store| {
                        store.room(&bir_core::rooms::room_id_for(&owner.origin, &owner.user_id))
                    })
                    .ok()
                    .flatten()
                    .flatten()
                    .is_some_and(|record| record.practice)
            })
            .unwrap_or(false);
        let (practice, practice_evidence) = bir_core::account_session::practice_decision(
            row_practice,
            stored.as_ref(),
            owner_key.as_ref(),
            bir_core::cloud_account::unix_now(),
        );
        // The CLI is a whole process for this one stored sign-in, like the app's open room:
        // carry its practice fact into the process-wide transport gate as well as the tick.
        bir_core::transport::set_practice_account(practice);
        let owner = owner.map(|(owner, _)| owner);
        bir_core::account_session::cache_owner(owner.clone());
        slot.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            .map(|db| bir_core::background_cron::RoomTick {
                db,
                key: bir_core::background_cron::fixed_room_key(),
                owner,
                epoch: bir_core::session_epoch::current(),
                practice,
                practice_evidence,
            })
    })
}

/// THE RULING's one shared close (#613 follow-up): the daemon does not live on after an
/// account change. The FIRST refusal — a batch in the serve loop or the cron worker's tick
/// through `close_flag` — runs this once:
/// - an in-flight send that already holds the old account's token completes under it into the
///   old room, with a bounded wait for the sending keys to drain;
/// - mail and the other generic jobs STOP (`request_shutdown`) instead of running on in the
///   old room;
/// - every handle to the room drops — the host Session's Arc too — so the exclusive owner
///   lock is released and the room can be opened again;
/// - the pid file, the discovery record and the port belong to the serve loop's guards and
///   listener: setting `shutdown` ends the loop and they drop with it, and the process exits.
///
/// How one batch ended (the check runs before EACH request — #1, the unit-testable heart of
/// N2: the check is a parameter, so the test flips it between request 1 and request 2 of one
/// batch and watches the rest be refused).
pub(crate) enum BatchVerdict {
    Answered,
    RefusedFatal,
    RefusedReadError,
    Quit,
}

/// #648 box 6: the window between the account check and the serving of a request, written
/// down per request kind. The serve loop is single-threaded — batches, checks and the close
/// itself all run on this one loop — so no close can interleave between `check()` and
/// `handle_request_logged` from inside the process. The only interleaving is the account
/// changing ON DISK while a request runs. That window cannot be closed by any check timing:
/// moving the check later never excludes a change after it. What matters is that the window
/// is fail-closed for every request kind, and it is:
/// - reads and writes of returns go to the room database the check just validated. The room
///   handle is opened per-account, so a write in the window can only land in the room the
///   check validated — never in another account's room — and the close then drops every
///   handle before the process exits.
/// - sends never run inside a request: queue/send transitions start a background job, and
///   the close waits up to 30 s for the sending keys of this room to drain, then exits —
///   an in-flight send is never left running past the process's own end, and no send is
///   started after the close begins because every request path is refused by then.
/// - every later request, including any already posted to the mailbox, is refused with the
///   account-change error: the check runs before EACH request, and posts arriving during
///   the close are refused rather than left hanging.
/// - the cron thread is the one other thread touching the account. It never serves requests:
///   its account reads go through the same shared read the check uses, its token-rotation
///   writes go through the compare-and-save under the account-file lock (so a sign-out
///   mid-rotation is never overwritten back), and the close calls background_cron's shutdown
///   before dropping the room, so the thread ends with the process rather than after it.
pub(crate) fn process_batch(
    batch: Vec<gpui_agent::mailbox::MailboxRequest>,
    host: &Arc<Mutex<Session>>,
    account_close: &Arc<std::sync::atomic::AtomicBool>,
    check: &dyn Fn() -> Result<Option<bir_core::account_session::OwnerKey>, AccountRefusal>,
) -> BatchVerdict {
    let mut posts = batch.into_iter();
    while let Some(posted) = posts.next() {
        let refusal = if account_close.load(std::sync::atomic::Ordering::SeqCst) {
            Some(AccountRefusal::Changed)
        } else {
            check().err()
        };
        if let Some(refusal) = refusal {
            let fatal = matches!(refusal, AccountRefusal::Changed);
            let message = refusal.to_string();
            // the client that triggered the refusal still gets its clear error first,
            // and every later request of this batch is refused the same way
            let id = posted.request.id.clone();
            posted.reply(gpui_agent::Response::err(id, message.clone()));
            for rest in posts.by_ref() {
                let id = rest.request.id.clone();
                rest.reply(gpui_agent::Response::err(id, message.clone()));
            }
            return if fatal {
                BatchVerdict::RefusedFatal
            } else {
                BatchVerdict::RefusedReadError
            };
        }
        let req = posted.request.clone();
        let mut guard = host.lock().expect("host");
        let resp = request_log::handle_request_logged(&mut *guard, req, None, None);
        let stop = guard.should_quit();
        drop(guard);
        posted.reply(resp);
        if stop {
            return BatchVerdict::Quit;
        }
    }
    BatchVerdict::Answered
}

/// #648: the serve loop is inside the close for the whole bounded wait, so it never drains
/// the mailbox again — a request posted in that window would be left hanging until the
/// process exits. Every post that arrives during the close is refused with the account-change
/// error instead: answered or refused, never hanging.
fn refuse_waiting_posts(mailbox: &AgentMailbox) {
    for posted in mailbox.take() {
        let id = posted.request.id.clone();
        posted.reply(gpui_agent::Response::err(id, ACCOUNT_CHANGED.to_owned()));
    }
}

struct CronWorker {
    stop: bir_core::background_cron::CronStop,
    thread: Option<thread::JoinHandle<()>>,
    done: std::sync::mpsc::Receiver<()>,
}

const CRON_CLOSE_JOIN_TIMEOUT: Duration = Duration::from_secs(5);

impl CronWorker {
    fn stop_and_join(&mut self) {
        self.stop_and_join_within(CRON_CLOSE_JOIN_TIMEOUT);
    }

    fn stop_and_join_within(&mut self, timeout: Duration) {
        self.stop.stop();
        if let Some(thread) = self.thread.take() {
            match self.done.recv_timeout(timeout) {
                Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = thread.join();
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    redacted_eprintln!(
                        "headless cron worker did not stop within {} ms; closing without waiting for it",
                        timeout.as_millis()
                    );
                    drop(thread);
                }
            }
        }
    }
}

fn close_for_account_change(
    host: &Arc<Mutex<Session>>,
    room_slot: &HeadlessRoomSlot,
    shutdown: &std::sync::atomic::AtomicBool,
    mailbox: &AgentMailbox,
    cron_worker: &mut CronWorker,
) {
    close_and_stop(
        host,
        room_slot,
        shutdown,
        mailbox,
        cron_worker,
        "the signed-in account changed; bir serve has stopped",
    );
}

/// The one teardown for every serve stop that drains and exits: the account change above
/// prints its own line, the read-error backstop prints its own — the exit reason is never
/// misreported as an account change when the account simply could not be read.
fn close_and_stop(
    host: &Arc<Mutex<Session>>,
    room_slot: &HeadlessRoomSlot,
    shutdown: &std::sync::atomic::AtomicBool,
    mailbox: &AgentMailbox,
    cron_worker: &mut CronWorker,
    final_line: &str,
) {
    // 1. bounded wait: the sending keys of THIS room drain. A send holding the old account's
    //    token finishes into the old room; it is never cut off mid-flight here.
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let busy = bir_core::background_cron::get_active_jobs()
            .lock()
            .map(|jobs| {
                jobs.iter().any(|key| {
                    bir_core::background_cron::room_of_job_key(key)
                        == bir_core::background_cron::fixed_room_key()
                })
            })
            .unwrap_or(false);
        refuse_waiting_posts(mailbox);
        if !busy || std::time::Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    // N14: the line says what already happened, so it prints only now that the close is
    // running and the wait for the in-flight send has ended — never before the 30 s wait.
    eprintln!("{final_line}");
    // 2. mail and the generic jobs stop with the room. Join the worker before
    //    the handles drop: its shutdown is what aborts a detached feed read.
    bir_core::background_cron::request_shutdown();
    cron_worker.stop_and_join();
    // 3. every handle to the room drops.
    host.lock().expect("host").rebuild();
    *room_slot
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    bir_core::account_session::cache_owner(None);
    // 4. the guards and the listener end with the serve loop. One last refusal first: a post
    //    that landed in the wait's final sleep is answered or refused, never left hanging.
    refuse_waiting_posts(mailbox);
    shutdown.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// How often the headless daemon proves the sign-in it serves is still accepted. A send asks
/// only when a return is waiting; this watch is the daemon's own periodic revocation check.
const REVOCATION_WATCH_INTERVAL: Duration = Duration::from_secs(300);
const REVOCATION_WATCH_STEP: Duration = Duration::from_millis(100);

/// #799 D2: validate the daemon's own sign-in even when no return is sending. The check uses the
/// production AccountTokens path under an explicit owner/epoch context, so a rejected refresh token
/// runs the one session-ended hook exactly as a send's refresh does; a network failure changes
/// nothing and the next interval tries again. Tokens and credentials are never logged.
/// One forced validation through the production token path, with the owner and epoch explicit.
/// The answer itself is deliberately unused: offline and already-rotated records are retries, while
/// a rejected credential runs the registered session-ended hook inside AccountTokens.
async fn validate_sign_in_once(owner: bir_core::account_session::OwnerKey, epoch: u64) {
    let context = bir_core::account_session::SendContext::new(owner.clone(), epoch);
    let tokens = bir_core::account_session::AccountTokens;
    let accepted = bir_core::account_session::SEND_CONTEXT
        .scope(context, async move {
            bir_core::bir_submit::TokenSource::access_token(&tokens, true).await
        })
        .await
        .is_ok();
    if accepted {
        // The daemon otherwise only reads the stored bit. A successful `/me` here renews the
        // status timestamp; token rotation above deliberately does not.
        let database = bir_core::db::capture_database_path_override();
        let device = bir_core::platform::capture_device_dir_override();
        let _ = tokio::task::spawn_blocking(move || {
            device.run(|| {
                database.run(|| bir_core::account_session::confirm_not_practice_for_send(&owner))
            })
        })
        .await;
    }
}

fn spawn_revocation_watch(
    owner: bir_core::account_session::OwnerKey,
    epoch: u64,
    shutdown: Arc<std::sync::atomic::AtomicBool>,
) {
    // The watch reads the sign-in of the install the serve thread runs against: carry its
    // device-folder override down (thread-local; a pass-through in production).
    let device = bir_core::platform::capture_device_dir_override();
    thread::spawn(move || {
        device.run(|| {
            let Ok(runtime) = tokio::runtime::Runtime::new() else {
                redacted_eprintln!("Failed to initialize Tokio runtime for sign-in validation");
                return;
            };
            runtime.block_on(async move {
                let mut next_check = std::time::Instant::now() + REVOCATION_WATCH_INTERVAL;
                while !shutdown.load(std::sync::atomic::Ordering::SeqCst) {
                    if std::time::Instant::now() >= next_check {
                        validate_sign_in_once(owner.clone(), epoch).await;
                        next_check = std::time::Instant::now() + REVOCATION_WATCH_INTERVAL;
                    }
                    tokio::time::sleep(REVOCATION_WATCH_STEP).await;
                }
            });
        });
    });
}

fn serve(wait: bool) -> Result<(), ExitCode> {
    bir_core::account_session::fill_owner_cache();
    let mut config = load_serve_config()?;
    // `--wait` exists to wait for the port (restart handoff), so it must not
    // fall back to an ephemeral port while the old server still holds it.
    if !wait {
        config.addr = super::resolve_addr(config.addr);
    }
    let token_set = config.token.is_some();

    loop {
        // The real `listen` is the bind check. A throwaway successful bind
        // (what `serve_blocker` does) is closed before that listen. On
        // Windows, closing the previous socket — listening or not — can
        // leave the next listener unable to accept.
        let (opened, path, opened_account) = match open_serve_database_with_account() {
            Ok(opened) => opened,
            Err(error) if wait && error.contains("already open") => {
                redacted_eprintln!("waiting for live DB owner lock …");
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            Err(error) => {
                redacted_eprintln!("{error}");
                tee_startup_failure(&error);
                return Err(ExitCode::from(1));
            }
        };
        // #3: the expectation is the same read that opened this room, captured here in the
        // retry loop — a `--wait` retry re-reads and can never open the new account's room
        // still expecting the old one.
        let expected_account = opened_account.and_then(|stored| {
            bir_core::account_session::OwnerKey::of(&stored).map(|owner| (owner, stored.server_url))
        });

        let db = Arc::new(Mutex::new(opened));
        let room_slot: HeadlessRoomSlot = Arc::new(Mutex::new(Some(db.clone())));
        let mut session = Session::headless();
        session.set_db(db.clone(), None);
        let host = Arc::new(Mutex::new(session));
        let mailbox = AgentMailbox::new();
        let (addr, shutdown) = match spawn_mailbox_named(
            config.addr,
            config.token.clone(),
            mailbox.clone(),
            Duration::from_secs(8),
            APP,
        ) {
            Ok(started) => started,
            Err(error) if wait && error.kind() == ErrorKind::AddrInUse => {
                drop(host);
                drop(db);
                redacted_eprintln!("waiting for bind {} …", config.addr);
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            Err(error) => {
                let message = bind_failure_message(config.addr, &error);
                redacted_eprintln!("{message}");
                tee_startup_failure(&message);
                return Err(ExitCode::from(2));
            }
        };

        if !listener_accepts(addr) {
            drop(host);
            drop(db);
            abandon_deaf_listener(addr, &shutdown);
            if wait {
                redacted_eprintln!("waiting for bind {addr} …");
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            let message = format!(
                "gpui-agent bind {addr} accepted no connections. Quit shell GUI                  or the previous headless process and retry.                  `bir serve --wait` polls until a handshake succeeds."
            );
            redacted_eprintln!("{message}");
            tee_startup_failure(&message);
            return Err(ExitCode::from(2));
        }

        let account_close = Arc::new(std::sync::atomic::AtomicBool::new(false));
        *SERVE_ACCOUNT_CLOSE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(account_close.clone());
        *SERVE_ACCOUNT_OWNER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            expected_account.as_ref().map(|(owner, _)| owner.clone());
        if !SERVE_SESSION_HOOK_REGISTERED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            bir_core::account_session::on_session_ended(serve_session_ended);
        }
        let cron_source = headless_room_source(
            room_slot.clone(),
            expected_account.clone(),
            account_close.clone(),
        );
        // The same install as the serve thread: the cron reads the account file every tick,
        // and a test's device-folder override is thread-local — pass it down, as the session's
        // own claim threads do. In production there is no override and this is a pass-through.
        let cron_device = bir_core::platform::capture_device_dir_override();
        let cron_stop = bir_core::background_cron::CronStop::new();
        let cron_stop_in_thread = cron_stop.clone();
        let (cron_done, cron_done_rx) = std::sync::mpsc::channel();
        let cron_thread = thread::spawn(move || {
            cron_device.run(|| {
                if let Ok(rt) = tokio::runtime::Runtime::new() {
                    rt.block_on(async move {
                        bir_core::background_cron::run_cron_jobs(cron_source, cron_stop_in_thread)
                            .await;
                    });
                } else {
                    redacted_eprintln!(
                        "Failed to initialize Tokio runtime for headless background tasks"
                    );
                }
            });
            let _ = cron_done.send(());
        });
        let mut cron_worker = CronWorker {
            stop: cron_stop,
            thread: Some(cron_thread),
            done: cron_done_rx,
        };
        if let Some((owner, _)) = expected_account.as_ref() {
            spawn_revocation_watch(
                owner.clone(),
                bir_core::session_epoch::current(),
                shutdown.clone(),
            );
        }
        drop(db);

        if let Err(error) = headless_daemon::write_current_pid() {
            redacted_eprintln!("pid file: {error}");
        }
        let _pid_guard = ServePidGuard;
        // The serve thread's one write must land first, or it overwrites
        // this record after it is written (see try_start).
        crate::agent::wait_for_serve_record(&addr);
        let identity = gpui_agent::discovery::detect_identity();
        let record = gpui_agent::discovery::HostRecord {
            addr: addr.to_string(),
            pid: std::process::id(),
            app: APP.to_owned(),
            executable: RECORD_EXECUTABLE.to_owned(),
            bundle_id: identity.bundle_id,
            connect_id: identity.connect_id,
        };
        let root = gpui_agent::discovery::runtime_root();
        let _discovery_guard = match crate::agent::publish_record_retrying(&root, &record) {
            Ok(published) => Some(published),
            Err(error) => {
                redacted_eprintln!("gpui-agent discovery record not written: {error}");
                None
            }
        };

        redacted_eprintln!("gpui-agent listening on {addr} (platform=headless, app=bir)");
        redacted_eprintln!(
            "log file: {} (override with {})",
            headless_daemon::log_path().display(),
            headless_daemon::LOG_ENV
        );
        redacted_eprintln!(
            "opt-in: GPUI_AGENT=1 · bind via from_env · protocol v2 HMAC · GPUI_AGENT_TOKEN required unless GPUI_AGENT_INSECURE_NO_TOKEN=1"
        );
        if token_set {
            redacted_eprintln!(
                "auth: required (GPUI_AGENT_TOKEN set; CLI/MCP send protocol v2 HMAC, never the raw token)"
            );
        } else {
            redacted_eprintln!(
                "auth: none (GPUI_AGENT_INSECURE_NO_TOKEN=1 demo only; recipe/MCP still need a client token)"
            );
        }
        if request_log::log_requests_enabled() {
            redacted_eprintln!(
                "request log: {} (id/op/invoke/ok; token never logged)",
                request_log::LOG_REQUESTS_ENV
            );
        }
        redacted_eprintln!(
            "delivery: semantic only (virtual_unavailable — no GPUI event pipeline)"
        );
        redacted_eprintln!(
            "database: {} (the saved sign-in's room, the legacy file before rooms, or BIR_DATABASE_PATH in a debug or test run; exclusive owner lock; not ephemeral)",
            path.display()
        );
        redacted_eprintln!(
            "BIR: no GPU · screenshot_unavailable · form.print errors · in-process SFTP cron. \
             Single bind + single live-DB owner. `serve --wait` resumes after GUI quit. \
             No Op::Yield. Never restart automatically: exit 3 means the account changed; exit 4 means it could not be read."
        );

        // Poll fast while a client is sending steps back to back (a recipe
        // run), and fall back to the idle interval once it goes quiet.
        let mut read_error_streak = 0u32;
        let mut last_request = None::<std::time::Instant>;
        while !shutdown.load(std::sync::atomic::Ordering::SeqCst) {
            // THE RULING: the first refusal from the worker's tick — or right here below —
            // runs the one shared close and the daemon exits.
            if account_close.load(std::sync::atomic::Ordering::SeqCst) {
                close_for_account_change(&host, &room_slot, &shutdown, &mailbox, &mut cron_worker);
                // N13: an account-change exit is a failure, never a clean zero.
                return Err(ExitCode::from(3));
            }
            let batch = mailbox.take();
            if !batch.is_empty() {
                let check = || headless_account_error(&expected_account);
                match process_batch(batch, &host, &account_close, &check) {
                    BatchVerdict::Answered => {}
                    BatchVerdict::RefusedFatal => {
                        close_for_account_change(
                            &host,
                            &room_slot,
                            &shutdown,
                            &mailbox,
                            &mut cron_worker,
                        );
                        // N13: an account-change exit is a failure, never a clean zero.
                        return Err(ExitCode::from(3));
                    }
                    BatchVerdict::RefusedReadError => {
                        // N7: a read error refuses only this batch; the daemon keeps running —
                        // but a read error that never clears is nobody's sign-in in effect:
                        // the backstop exits after N consecutive refused batches.
                        read_error_streak += 1;
                        if read_error_streak >= 10 {
                            // #648: NOT the account-change close — the account never changed,
                            // it could not be read. Its own line and its own exit code, so a
                            // wrapper never mistakes an unreadable file for a sign-in change.
                            close_and_stop(
                                &host,
                                &room_slot,
                                &shutdown,
                                &mailbox,
                                &mut cron_worker,
                                "the saved sign-in cannot be read; bir serve has stopped",
                            );
                            return Err(ExitCode::from(4));
                        }
                    }
                    BatchVerdict::Quit => break,
                }
                // The fast-poll window starts when the batch has been answered: batch time is
                // already busy time, not a reason to spend an idle wait afterwards.
                last_request = Some(std::time::Instant::now());
                if read_error_streak > 0 && headless_account_error(&expected_account).is_ok() {
                    read_error_streak = 0;
                }
            }
            if host.lock().expect("host").should_quit() {
                break;
            }
            thread::sleep(drain_interval(last_request.map(|at| at.elapsed())));
        }
        if let Some(db) = room_slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
            && let Ok(guard) = db.lock()
            && let Err(error) = guard.checkpoint()
        {
            redacted_eprintln!("wal checkpoint on shutdown: {error}");
        }
        return Ok(());
    }
}

fn connect_running() -> Result<AgentClient, ExitCode> {
    let addr = bir_core::test_env::var("GPUI_AGENT_ADDR")
        .unwrap_or_else(|_| {
            let root = gpui_agent::discovery::runtime_root();
            gpui_agent::discovery::resolve_id(&root, RECORD_EXECUTABLE)
                .or_else(|_| gpui_agent::discovery::resolve_id(&root, APP))
                .map(|record| record.addr)
                .unwrap_or_else(|_| DEFAULT_ADDR_STR.to_owned())
        })
        .parse()
        .map_err(|error| {
            redacted_eprintln!("invalid GPUI_AGENT_ADDR: {error}");
            ExitCode::from(2)
        })?;
    let token = bir_core::test_env::var("GPUI_AGENT_TOKEN")
        .ok()
        .filter(|value| !value.is_empty());
    let allow_remote = gpui_agent::security::truthy_env("GPUI_AGENT_ALLOW_REMOTE");
    gpui_agent::authorize_client(addr, token.as_deref(), allow_remote).map_err(|error| {
        redacted_eprintln!("refusing agent address: {error}");
        ExitCode::from(2)
    })?;
    let mut client = AgentClient::connect(addr).with_timeout(Duration::from_secs(3));
    if let Some(token) = token {
        client = client.with_token(token);
    }
    Ok(client)
}

fn status() -> Result<(), ExitCode> {
    let mut client = connect_running()?;
    let resp = client.expect_ok(Op::Hello).map_err(|error| {
        redacted_eprintln!("status failed: {error}");
        ExitCode::from(1)
    })?;
    println!("{}", serde_json::to_string(&resp).expect("hello json"));
    Ok(())
}

fn shutdown() -> Result<(), ExitCode> {
    let mut client = connect_running()?;
    client.expect_ok(Op::Shutdown).map_err(|error| {
        redacted_eprintln!("shutdown failed: {error}");
        ExitCode::from(1)
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use clap::Parser;

    /// The hook arms in a debug build under EBIR_TEST_ENV and is compiled out in a
    /// release build: run in either configuration, the answer matches the build mode.
    #[test]
    fn the_start_up_panic_hook_arms_only_in_debug_builds() {
        bir_core::test_env::with_vars(
            [
                ("EBIR_TEST_ENV", Some("1")),
                ("BIR_TEST_PANIC_ON_START", Some("gate-proof")),
            ],
            || {
                assert_eq!(
                    super::test_panic_on_start_armed().as_deref(),
                    if cfg!(debug_assertions) {
                        Some("gate-proof")
                    } else {
                        None
                    },
                    "armed in debug builds only"
                );
            },
        );
    }

    /// Without the test environment the hook never arms, whatever the build mode.
    #[test]
    fn the_start_up_panic_hook_needs_the_test_environment() {
        bir_core::test_env::with_vars(
            [
                ("EBIR_TEST_ENV", None::<&str>),
                ("BIR_TEST_PANIC_ON_START", Some("gate-proof")),
            ],
            || {
                assert_eq!(super::test_panic_on_start_armed(), None);
            },
        );
    }

    #[test]
    fn the_cron_worker_close_join_has_a_deadline() {
        let stop = bir_core::background_cron::CronStop::new();
        let (done, done_rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let _ = done.send(());
        });
        let mut worker = super::CronWorker {
            stop,
            thread: Some(thread),
            done: done_rx,
        };
        let started = std::time::Instant::now();
        worker.stop_and_join_within(std::time::Duration::from_millis(20));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(400),
            "the close waited for the stuck worker instead of reaching its deadline"
        );
        assert!(worker.thread.is_none());
    }

    static REVOCATION_WATCH_ENDS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    fn revocation_watch_end_hook(
        _owner: bir_core::account_session::OwnerKey,
        _epoch: u64,
        _credential: String,
    ) {
        REVOCATION_WATCH_ENDS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// #799 D2: the daemon's periodic validation is not a parallel token path. Against the real
    /// in-process mock account it signs in through the device flow, the sign-in is revoked at the
    /// server, and one validation through the production AccountTokens path reports the ended
    /// session. bir-core's own single-flight tests cover the rotation and credential matching.
    #[test]
    fn the_revocation_watch_validation_notices_a_revoked_sign_in() {
        use bir_core::cloud_account::{BlockingHttp, poll_until, send_logout, start_device};
        use bir_core::mock_account::MockAccount;

        let _turn = crate::session::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        bir_core::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (
                    bir_core::cloud_account::ENV_ACCOUNT_FILE,
                    Some(account_path.to_str().unwrap()),
                ),
            ],
            || {
                static REGISTER_HOOK: std::sync::Once = std::sync::Once::new();
                REGISTER_HOOK.call_once(|| {
                    bir_core::account_session::on_session_ended(revocation_watch_end_hook);
                });
                let before = REVOCATION_WATCH_ENDS.load(std::sync::atomic::Ordering::SeqCst);
                let runtime = tokio::runtime::Runtime::new().unwrap();
                let mock = runtime
                    .block_on(MockAccount::start("127.0.0.1:0".parse().unwrap(), true))
                    .unwrap();
                let mut http = BlockingHttp::new();
                let challenge = start_device(
                    &mut http,
                    &mock.url(),
                    bir_core::cloud_account::unix_now(),
                    "revocation-watch-test",
                )
                .unwrap();
                let tokens = poll_until(
                    &mut http,
                    &challenge,
                    &mut bir_core::cloud_account::unix_now,
                    &mut |_| {},
                )
                .unwrap();
                let (user_id, email, practice) = bir_core::cloud_account::load_profile(
                    &mut http,
                    &mock.url(),
                    &tokens.access_token,
                )
                .unwrap();
                let stored = bir_core::cloud_account::StoredAccount {
                    server_url: mock.url(),
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    access_expires_at_unix: bir_core::cloud_account::unix_now() + 900,
                    user_id,
                    email,
                    offline: false,
                    last_refresh_unix: 0,
                    practice_confirmed_at_unix: 0,
                    practice,
                };
                bir_core::account_session::save_stored(&stored).unwrap();
                let owner = bir_core::account_session::OwnerKey::of(&stored).unwrap();

                assert_eq!(
                    send_logout(&mut http, &stored.server_url, &stored.access_token).unwrap(),
                    200
                );

                runtime.block_on(super::validate_sign_in_once(
                    owner,
                    bir_core::session_epoch::current(),
                ));

                assert_eq!(
                    REVOCATION_WATCH_ENDS.load(std::sync::atomic::Ordering::SeqCst),
                    before + 1,
                    "the revoked sign-in did not run the session-ended hook"
                );
            },
        );
    }

    /// The daemon's validation refreshes the account-status proof, separate from revocation:
    /// a successful `/me` merge writes the freshness timestamp the worker may trust.
    #[test]
    fn the_daemon_validation_renews_practice_freshness() {
        use bir_core::cloud_account::{BlockingHttp, poll_until, start_device};
        use bir_core::mock_account::MockAccount;
        let _turn = crate::session::test_turn();
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        bir_core::test_env::with_vars_scoped(
            [
                ("BUWIZ_NO_KEYCHAIN", Some("1")),
                (
                    bir_core::cloud_account::ENV_ACCOUNT_FILE,
                    Some(account_path.to_str().unwrap()),
                ),
            ],
            || {
                let runtime = tokio::runtime::Runtime::new().unwrap();
                let mock = runtime
                    .block_on(MockAccount::start("127.0.0.1:0".parse().unwrap(), true))
                    .unwrap();
                let mut http = BlockingHttp::new();
                let challenge = start_device(
                    &mut http,
                    &mock.url(),
                    bir_core::cloud_account::unix_now(),
                    "daemon-freshness-test",
                )
                .unwrap();
                let tokens = poll_until(
                    &mut http,
                    &challenge,
                    &mut bir_core::cloud_account::unix_now,
                    &mut |_| {},
                )
                .unwrap();
                let (user_id, email, practice) = bir_core::cloud_account::load_profile(
                    &mut http,
                    &mock.url(),
                    &tokens.access_token,
                )
                .unwrap();
                let stored = bir_core::cloud_account::StoredAccount {
                    server_url: mock.url(),
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    access_expires_at_unix: bir_core::cloud_account::unix_now() + 900,
                    user_id,
                    email,
                    offline: false,
                    last_refresh_unix: 0,
                    practice_confirmed_at_unix: 0,
                    practice,
                };
                bir_core::account_session::save_stored(&stored).unwrap();
                let owner = bir_core::account_session::OwnerKey::of(&stored).unwrap();
                runtime.block_on(super::validate_sign_in_once(
                    owner,
                    bir_core::session_epoch::current(),
                ));
                assert!(
                    bir_core::cloud_account::load_stored_account()
                        .unwrap()
                        .unwrap()
                        .practice_confirmed_at_unix
                        > 0,
                    "the daemon validation did not renew `/me` freshness"
                );
            },
        );
    }

    #[test]
    fn parses_default_serve_and_subcommands() {
        assert!(Cli::try_parse_from(["bir"]).is_ok());
        for command in ["serve", "status", "shutdown", "logs"] {
            assert!(Cli::try_parse_from(["bir", command]).is_ok(), "{command}");
        }
    }

    #[test]
    fn parses_wait_detach_and_log_options() {
        assert!(Cli::try_parse_from(["bir", "--wait"]).is_ok());
        assert!(Cli::try_parse_from(["bir", "serve", "--detach"]).is_ok());
        assert!(Cli::try_parse_from(["bir", "logs", "--tail", "20"]).is_ok());
    }

    fn signed_in(server_url: &str, user_id: &str) -> bir_core::cloud_account::StoredAccount {
        bir_core::cloud_account::StoredAccount {
            server_url: server_url.to_owned(),
            access_token: "access".to_owned(),
            refresh_token: "refresh".to_owned(),
            access_expires_at_unix: 0,
            user_id: user_id.to_owned(),
            email: Some("jane@buwiz.com".to_owned()),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        }
    }

    /// #648: the legacy single database never opens with nobody signed in — account-less
    /// data is nobody's to serve.
    #[test]
    fn headless_fails_closed_on_the_legacy_file_with_no_account() {
        use super::serve_database_for;
        use bir_core::rooms::Layout;
        let folder = tempfile::tempdir().unwrap();
        let layout = Layout::at(folder.path());
        std::fs::create_dir_all(layout.legacy_database().parent().unwrap()).ok();
        std::fs::write(layout.legacy_database(), b"data").unwrap();
        let err = serve_database_for(&layout, None).unwrap_err();
        assert!(
            err.contains("refusing to start") && err.contains("nobody is signed in"),
            "the refusal is a plain line, got: {err}"
        );
        // #527 box 13: a sign-in alone is not ownership of the account-less file. Until this
        // account's claim names it, serve never opens the older install's data for it.
        let jane = signed_in("https://api.buwiz.com/", "user-1");
        let err = serve_database_for(&layout, Some(&jane)).unwrap_err();
        assert!(
            err.contains("has not claimed"),
            "the unclaimed legacy file refuses, got: {err}"
        );
    }

    /// #648: a read ERROR of the stored sign-in at start-up is not a sign-in state — serve
    /// fails closed with a plain line rather than riding out as nobody.
    #[test]
    fn a_start_up_read_error_fails_closed_never_reads_as_nobody() {
        let folder = tempfile::tempdir().unwrap();
        let not_a_file = folder.path().join("account.json");
        std::fs::create_dir(&not_a_file).unwrap();
        bir_core::test_env::with_vars(
            [(
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(not_a_file.to_str().unwrap()),
            )],
            || {
                let err = super::serve_database_path_and_account().unwrap_err();
                assert!(
                    err.contains("refusing to start") && err.contains("does not read"),
                    "the refusal names the read error, got: {err}"
                );
            },
        );
    }

    #[test]
    fn a_serve_open_error_names_the_file_not_the_home_path() {
        let path = std::path::PathBuf::from("C:/private/bir_data.db");
        let error = super::format_serve_open_error(
            &path,
            bir_core::db::DbError::Other("cannot read".to_owned()),
        );
        assert!(error.contains("bir_data.db"), "{error}");
        assert!(
            !error.contains("private") && !error.contains("Users"),
            "{error}"
        );
    }

    /// Accounts-and-lock A1 (I3): with no explicit path and no legacy file, `serve` opens only the saved sign-in's
    /// room, found through `rooms`. No sign-in, no device store, no row, or no file: refused with the sentence, and
    /// nothing is made (no `bir_data.db`, no room, no `device.db`).
    #[test]
    fn headless_refuses_without_a_signed_in_room() {
        use super::{NOT_SIGNED_IN, serve_database_for};
        use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
        let folder = tempfile::tempdir().unwrap();
        let layout = Layout::at(folder.path());
        let jane = signed_in("https://api.buwiz.com/", "user-1");
        let nothing_made = |layout: &Layout| {
            assert!(!layout.legacy_database().exists(), "no bir_data.db");
            assert!(!layout.rooms_dir().exists(), "no room");
        };

        assert_eq!(
            serve_database_for(&layout, None).unwrap_err(),
            NOT_SIGNED_IN
        );
        assert_eq!(
            serve_database_for(&layout, Some(&jane)).unwrap_err(),
            NOT_SIGNED_IN
        );
        nothing_made(&layout);
        assert!(!layout.device_db().exists(), "no device.db");

        let store = DeviceStore::open(&layout).unwrap();
        assert_eq!(
            serve_database_for(&layout, Some(&jane)).unwrap_err(),
            NOT_SIGNED_IN
        );
        let room = room_id_for("https://api.buwiz.com", "user-1");
        store
            .add_room(&RoomRecord {
                room_id: room.clone(),
                origin: "https://api.buwiz.com".to_owned(),
                user_id: "user-1".to_owned(),
                email: Some("jane@buwiz.com".to_owned()),
                created_at: "2026-11-26T00:00:00+00:00".to_owned(),
                from_legacy: false,
                practice: false,
            })
            .unwrap();
        // The row without its file is still no room to open.
        assert_eq!(
            serve_database_for(&layout, Some(&jane)).unwrap_err(),
            NOT_SIGNED_IN
        );
        nothing_made(&layout);

        layout.create_room_dir(&room).unwrap();
        std::fs::write(layout.room_database(&room), b"").unwrap();
        assert_eq!(
            serve_database_for(&layout, Some(&jane)).unwrap(),
            layout.room_database(&room)
        );
        // Another account, or the same id on another server, has no room here.
        let other = signed_in("https://api.buwiz.com", "user-2");
        assert_eq!(
            serve_database_for(&layout, Some(&other)).unwrap_err(),
            NOT_SIGNED_IN
        );
        let test_server = signed_in("http://127.0.0.1:3008", "user-1");
        assert_eq!(
            serve_database_for(&layout, Some(&test_server)).unwrap_err(),
            NOT_SIGNED_IN
        );
        assert!(!layout.legacy_database().exists(), "no bir_data.db");
    }

    /// Accounts-and-lock A1 (I3): a database named where single-room mode is not allowed (a release build outside a
    /// test environment) is refused with one line, never ignored for the live data. Checked through the rule itself in
    /// every build, and through the process in a release build (`cargo test --release`).
    #[test]
    fn release_serve_refuses_an_ignored_database_path() {
        use super::ignored_override_refusal;
        let named = std::path::Path::new("/tmp/named/bir_data.db");
        let why = ignored_override_refusal(Some(named)).expect("refused");
        assert!(
            why.starts_with(
                "refusing to start: BIR_DATABASE_PATH (/tmp/named/bir_data.db) is ignored"
            ),
            "{why}"
        );
        assert_eq!(why.lines().count(), 1, "one line");
        assert_eq!(ignored_override_refusal(None), None);
        // Here (a debug test build) a named database is obeyed, so nothing is ignored.
        if cfg!(debug_assertions) {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("bir_data.db");
            bir_core::test_env::with_var("BIR_DATABASE_PATH", Some(&path), || {
                assert_eq!(bir_core::db::ignored_database_path(), None);
                assert_eq!(super::serve_database_path().unwrap(), path);
            });
        } else {
            bir_core::test_env::with_vars(
                [
                    ("EBIR_TEST_ENV", None),
                    ("BIR_DATABASE_PATH", Some("/tmp/named/bir_data.db")),
                ],
                || {
                    let refused = super::serve_database_path().unwrap_err();
                    assert!(refused.starts_with("refusing to start"), "{refused}");
                },
            );
        }
    }

    fn stored_for(server_url: &str, user_id: &str) -> bir_core::cloud_account::StoredAccount {
        bir_core::cloud_account::StoredAccount {
            server_url: server_url.to_owned(),
            access_token: format!("access-{user_id}"),
            refresh_token: format!("refresh-{user_id}"),
            access_expires_at_unix: bir_core::cloud_account::unix_now() + 3600,
            user_id: user_id.to_owned(),
            email: Some(format!("{user_id}@example.test")),
            offline: false,
            last_refresh_unix: 0,
            practice_confirmed_at_unix: 0,
            practice: false,
        }
    }

    fn reviewed_profile() -> bir_core::profile::TaxpayerProfile {
        use bir_core::profile::{IncomeTaxElection, TaxElectionHistory};
        let mut profile: bir_core::profile::TaxpayerProfile =
            serde_json::from_value(serde_json::json!({
                "id": null,
                "full_name": "Headless Queue Taxpayer",
                "tin": {"segment1":"123","segment2":"456","segment3":"789","branch":"000"},
                "rdo_code": "018",
                "line_of_business": "Retail",
                "registered_address": "Manila",
                "zip_code": "1000",
                "phone": "09123456789",
                "email": "headless@example.test",
                "default_form_type": "2551Qv2018",
                "taxpayer_type": "Individual",
                "business_start_date": "2010-01-01"
            }))
            .unwrap();
        profile.tax_elections.push(TaxElectionHistory {
            taxable_year: 2024,
            election: IncomeTaxElection::GraduatedUnspecified,
            elected_at: chrono::NaiveDateTime::default(),
            source_form: "2551Qv2018".to_owned(),
        });
        profile.ensure_profile_version_ledger();
        profile
    }

    /// A local OAuth server whose every token answer is invalid_grant. The test process exits
    /// with the threads still listening; the server is for one test's refresh calls only.
    fn invalid_grant_server() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                std::thread::spawn(move || {
                    let mut request = [0_u8; 4096];
                    let _ = stream.read(&mut request);
                    let body = br#"{"error":"invalid_grant"}"#;
                    let response = format!(
                        "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.write_all(body);
                });
            }
        });
        format!("http://{addr}")
    }

    /// A registered practice room never files through the daemon's production room source. The
    /// token-fetching transport stands in for a successful release-shaped send: if the practice
    /// refusal is missed, the old behaviour reaches it and this test turns red as `Submitted`.
    #[test]
    fn headless_room_source_refuses_a_registered_practice_room_before_transport() {
        if crate::test_isolation::isolate() {
            return;
        }
        use bir_core::forms::{FilingStatus, Form2551QDraft, form_2551q::Item13Election};
        use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
        let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::at(dir.path().join("device"));
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                bir_core::platform::set_device_dir_override(None);
                bir_core::transport::set_practice_account(false);
                bir_core::background_cron::use_token_fetching_transport(false);
                bir_core::account_session::cache_owner(None);
            }
        }
        let _reset = Reset;
        runtime.block_on(async {
            bir_core::transport::set_practice_account(false);
            bir_core::platform::set_device_dir_override(Some(
                layout.device_dir().to_path_buf(),
            ));
            let server = "http://localhost:3008";
            let mut stored = stored_for(server, "practice-user");
            stored.practice = true;
            bir_core::account_session::save_stored(&stored).unwrap();
            let owner = bir_core::account_session::OwnerKey::of(&stored).unwrap();
            let expected = Some((owner.clone(), stored.server_url.clone()));
            let room = room_id_for(&owner.origin, &owner.user_id);
            let store = DeviceStore::open(&layout).unwrap();
            layout.create_room_dir(&room).unwrap();
            store
                .add_room(&RoomRecord {
                    room_id: room.clone(),
                    origin: owner.origin.clone(),
                    user_id: owner.user_id.clone(),
                    email: Some("practice-user@example.test".to_owned()),
                    created_at: "2026-12-06T00:00:00+00:00".to_owned(),
                    from_legacy: false,
                    practice: true,
                })
                .unwrap();
            let (opened, _) =
                bir_core::db::open_serve_database_at(&layout.room_database(&room)).unwrap();
            let db = std::sync::Arc::new(std::sync::Mutex::new(opened));
            let profile = reviewed_profile();
            let queued_tin;
            {
                let guard = db.lock().unwrap();
                guard
                    .set_setting(
                        bir_core::background_cron::RELAY_SINCE_SETTING,
                        "2026-12-06T00:00:00+00:00",
                    )
                    .unwrap();
                guard.save_profile(profile.clone()).unwrap();
                let mut draft = Form2551QDraft::new_from_effective_profile(&profile, 2024, 1);
                queued_tin = draft.tin.clone();
                draft.item_13_election = Item13Election::Graduated;
                draft.transition_to_queued().unwrap();
                guard.save_queued_2551q_draft_and_election(&draft).unwrap();
            }
            let slot: super::HeadlessRoomSlot =
                std::sync::Arc::new(std::sync::Mutex::new(Some(db.clone())));
            let source = super::headless_room_source(
                slot,
                expected,
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            );
            assert!(
                source().is_some(),
                "the registered practice room has no worker tick"
            );
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::background_cron::use_token_fetching_transport(true);
            let stop = bir_core::background_cron::CronStop::new();
            let worker = tokio::spawn(bir_core::background_cron::run_cron_jobs(
                source,
                stop.clone(),
            ));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let final_draft = loop {
                let draft = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued_tin, 2024, 1)
                    .unwrap()
                    .unwrap();
                assert_ne!(
                    draft.status,
                    FilingStatus::Submitted,
                    "a registered practice room reached the submission path"
                );
                if draft.status == FilingStatus::Draft {
                    break draft;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the practice refusal did not return the return to Draft: {:?}",
                    draft.status
                );
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            };
            assert_eq!(
                final_draft.last_error.as_deref(),
                Some(
                    "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR. (account_practice)"
                )
            );
            assert!(
                final_draft.submitted_payload.is_none(),
                "the refused practice return still carried submitted payload evidence"
            );
            assert_eq!(
                bir_core::background_cron::token_transport_counts(),
                (0, 0),
                "the practice refusal still reached the test transport"
            );
            stop.stop();
            worker.await.unwrap();
        });
    }

    /// A practice account never files through the daemon's production room source, even when its
    /// room row carries no practice mark. The token-fetching transport stands in for a successful
    /// release-shaped send: if the refusal is missed, this test turns red as `Submitted`.
    #[test]
    fn headless_room_source_refuses_a_practice_account_before_transport_without_the_row() {
        if crate::test_isolation::isolate() {
            return;
        }
        use bir_core::forms::{FilingStatus, Form2551QDraft, form_2551q::Item13Election};
        use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
        let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::at(dir.path().join("device"));
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                bir_core::platform::set_device_dir_override(None);
                bir_core::transport::set_practice_account(false);
                bir_core::background_cron::use_token_fetching_transport(false);
                bir_core::account_session::cache_owner(None);
            }
        }
        let _reset = Reset;
        runtime.block_on(async {
            bir_core::transport::set_practice_account(false);
            bir_core::platform::set_device_dir_override(Some(
                layout.device_dir().to_path_buf(),
            ));
            let server = "http://localhost:3008";
            let mut stored = stored_for(server, "practice-user");
            stored.practice = true;
            bir_core::account_session::save_stored(&stored).unwrap();
            let owner = bir_core::account_session::OwnerKey::of(&stored).unwrap();
            let expected = Some((owner.clone(), stored.server_url.clone()));
            let room = room_id_for(&owner.origin, &owner.user_id);
            let store = DeviceStore::open(&layout).unwrap();
            layout.create_room_dir(&room).unwrap();
            store
                .add_room(&RoomRecord {
                    room_id: room.clone(),
                    origin: owner.origin.clone(),
                    user_id: owner.user_id.clone(),
                    email: Some("practice-user@example.test".to_owned()),
                    created_at: "2026-12-06T00:00:00+00:00".to_owned(),
                    from_legacy: false,
                    practice: false,
                })
                .unwrap();
            let (opened, _) =
                bir_core::db::open_serve_database_at(&layout.room_database(&room)).unwrap();
            let db = std::sync::Arc::new(std::sync::Mutex::new(opened));
            let profile = reviewed_profile();
            let queued_tin;
            {
                let guard = db.lock().unwrap();
                guard
                    .set_setting(
                        bir_core::background_cron::RELAY_SINCE_SETTING,
                        "2026-12-06T00:00:00+00:00",
                    )
                    .unwrap();
                guard.save_profile(profile.clone()).unwrap();
                let mut draft = Form2551QDraft::new_from_effective_profile(&profile, 2024, 1);
                queued_tin = draft.tin.clone();
                draft.item_13_election = Item13Election::Graduated;
                draft.transition_to_queued().unwrap();
                guard.save_queued_2551q_draft_and_election(&draft).unwrap();
            }
            let slot: super::HeadlessRoomSlot =
                std::sync::Arc::new(std::sync::Mutex::new(Some(db.clone())));
            let source = super::headless_room_source(
                slot,
                expected,
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            );
            assert!(
                source().is_some(),
                "the practice account's room has no worker tick"
            );
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::background_cron::use_token_fetching_transport(true);
            let stop = bir_core::background_cron::CronStop::new();
            let worker = tokio::spawn(bir_core::background_cron::run_cron_jobs(
                source,
                stop.clone(),
            ));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let final_draft = loop {
                let draft = db
                    .lock()
                    .unwrap()
                    .get_2551q_draft(&queued_tin, 2024, 1)
                    .unwrap()
                    .unwrap();
                assert_ne!(
                    draft.status,
                    FilingStatus::Submitted,
                    "a practice account reached the submission path"
                );
                if draft.status == FilingStatus::Draft {
                    break draft;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the practice refusal did not return the return to Draft: {:?}",
                    draft.status
                );
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            };
            assert_eq!(
                final_draft.last_error.as_deref(),
                Some(
                    "This is a practice account: you can prepare returns, but Buwiz never sends them to the BIR. (account_practice)"
                )
            );
            assert!(
                final_draft.submitted_payload.is_none(),
                "the refused practice return still carried submitted payload evidence"
            );
            assert_eq!(
                bir_core::background_cron::token_transport_counts(),
                (0, 0),
                "the practice refusal still reached the test transport"
            );
            stop.stop();
            worker.await.unwrap();
        });
    }

    /// A headless read error is stronger than the row fallback: the source gives no tick at all
    /// rather than treating the account as not-practice.
    #[test]
    fn headless_room_source_gives_no_tick_when_account_status_is_unreadable() {
        if crate::test_isolation::isolate() {
            return;
        }
        use bir_core::rooms::Layout;
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::at(dir.path().join("device"));
        std::fs::create_dir_all(layout.device_dir()).unwrap();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                bir_core::platform::set_device_dir_override(None);
                bir_core::account_session::cache_owner(None);
            }
        }
        let _reset = Reset;
        bir_core::platform::set_device_dir_override(Some(layout.device_dir().to_path_buf()));
        let server = "http://localhost:3008";
        let stored = stored_for(server, "practice-user");
        bir_core::account_session::save_stored(&stored).unwrap();
        let owner = bir_core::account_session::OwnerKey::of(&stored).unwrap();
        let expected = Some((owner, stored.server_url.clone()));
        std::fs::write(
            layout.device_dir().join("buwiz-cloud-account.json"),
            b"not json",
        )
        .unwrap();
        let (opened, _) = bir_core::db::open_serve_database_at(
            &layout.room_database(&bir_core::rooms::room_id_for(server, "practice-user")),
        )
        .unwrap();
        let slot: super::HeadlessRoomSlot = std::sync::Arc::new(std::sync::Mutex::new(Some(
            std::sync::Arc::new(std::sync::Mutex::new(opened)),
        )));
        let source = super::headless_room_source(
            slot,
            expected,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        );
        assert!(
            source().is_none(),
            "an unreadable account still gave a tick"
        );
    }

    /// F4 through the daemon's production room source and cron loop: A's queued return is sent
    /// while A remains signed in (the positive control); when the disk says B, the same source
    /// refuses, empties the room slot, and the owner lock can be taken again.
    #[test]
    fn headless_room_source_sends_for_a_then_refuses_b_and_closes_the_room() {
        use bir_core::forms::{FilingStatus, Form2551QDraft, form_2551q::Item13Election};
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        bir_core::test_env::with_vars_scoped(
            [
                (
                    bir_core::cloud_account::ENV_ACCOUNT_FILE,
                    Some(account_path.to_str().unwrap().to_owned()),
                ),
                ("BIR_SFTP_DRY_RUN", Some("1".to_owned())),
                ("BIR_RELAY_URL", None),
                ("BUWIZ_RELAY_SEND", None),
            ],
            || {
                runtime.block_on(async {
                    let stored_a = stored_for("http://localhost:3008", "user-a");
                    bir_core::account_session::save_stored(&stored_a).unwrap();
                    let owner_a = bir_core::account_session::OwnerKey::of(&stored_a).unwrap();
                    let expected = Some((owner_a.clone(), stored_a.server_url.clone()));
                    let (opened, _) = bir_core::db::open_serve_database_at(&db_path).unwrap();
                    let db = std::sync::Arc::new(std::sync::Mutex::new(opened));
                    let profile = reviewed_profile();
                    let queued_tin;
                    {
                        let guard = db.lock().unwrap();
                        guard.save_profile(profile.clone()).unwrap();
                        let mut draft =
                            Form2551QDraft::new_from_effective_profile(&profile, 2024, 1);
                        queued_tin = draft.tin.clone();
                        draft.item_13_election = Item13Election::Graduated;
                        draft.transition_to_queued().unwrap();
                        guard.save_queued_2551q_draft_and_election(&draft).unwrap();
                    }
                    let slot: super::HeadlessRoomSlot =
                        std::sync::Arc::new(std::sync::Mutex::new(Some(db.clone())));
                    let source = super::headless_room_source(
                        slot.clone(),
                        expected.clone(),
                        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    );
                    let stop = bir_core::background_cron::CronStop::new();
                    let worker = tokio::spawn(bir_core::background_cron::run_cron_jobs(
                        source.clone(),
                        stop.clone(),
                    ));
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    loop {
                        let status = db
                            .lock()
                            .unwrap()
                            .get_2551q_draft(&queued_tin, 2024, 1)
                            .unwrap()
                            .unwrap()
                            .status;
                        if status == FilingStatus::Submitted {
                            break;
                        }
                        assert!(
                            std::time::Instant::now() < deadline,
                            "the headless positive control did not send: {status:?}"
                        );
                        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                    }
                    assert_eq!(
                        bir_core::account_session::stored_owner(),
                        Some(owner_a.clone()),
                        "the daemon source did not fill the owner cache for the account path"
                    );

                    let stored_b = stored_for("http://localhost:3008", "user-b");
                    bir_core::account_session::save_stored(&stored_b).unwrap();
                    assert!(
                        matches!(
                            super::headless_account_error(&expected).unwrap_err(),
                            super::AccountRefusal::Changed
                        ),
                        "a different owner is the definite account change"
                    );
                    assert!(
                        source().is_none(),
                        "the changed account still had a room tick"
                    );
                    assert!(
                        slot.lock().unwrap().is_none(),
                        "the room slot stayed open after the account changed"
                    );
                    stop.stop();
                    worker.await.unwrap();
                    drop(db);
                    bir_core::db::open_serve_database_at(&db_path)
                        .expect("the room's owner lock was still held after the close");
                    bir_core::account_session::cache_owner(None);
                });
            },
        );
    }

    /// #527 box 13: until the account's own claim record names it, the legacy `bir_data.db` is
    /// not the background server's to open. A record for the signed-in account is the positive
    /// control: that account has claimed the file, so the in-progress move may still be served.
    #[test]
    fn headless_opens_legacy_only_for_the_account_that_claimed_it() {
        use super::{NOT_SIGNED_IN, serve_database_for};
        use bir_core::rooms::{DeviceStore, Layout, room_id_for};
        let folder = tempfile::tempdir().unwrap();
        let layout = Layout::at(folder.path());
        std::fs::write(layout.legacy_database(), b"").unwrap();
        let jane = signed_in("https://api.buwiz.com", "user-1");
        let other = signed_in("https://api.buwiz.com", "user-2");

        assert!(
            serve_database_for(&layout, None)
                .unwrap_err()
                .contains("nobody is signed in"),
            "the legacy file refuses with no account"
        );
        let err = serve_database_for(&layout, Some(&jane)).unwrap_err();
        assert!(
            err.contains("has not claimed"),
            "a sign-in alone opens the legacy file: {err}"
        );
        assert!(!layout.device_db().exists(), "no device.db made");
        assert!(!layout.rooms_dir().exists(), "no room made");

        let store = DeviceStore::open(&layout).unwrap();
        let room = room_id_for("https://api.buwiz.com", "user-1");
        let record = bir_core::legacy_claim::Record {
            stamp: "stamp".into(),
            room: Some(room.as_str().to_owned()),
            origin: Some("https://api.buwiz.com".into()),
            user_id: Some("user-1".into()),
            email: None,
            unlocked_by: Some(bir_core::legacy_claim::UnlockedBy::NoLock),
            os_login_used: false,
            raw_user_version: None,
            raw_sha256: None,
            zip: None,
            zip_sha256: None,
            copy_proof: None,
            legacy_aside_file: None,
            hash_checked: false,
            open_checked: false,
            step: bir_core::legacy_claim::Step::Copied,
            failure: None,
            done_at: None,
            launch_days: Vec::new(),
            room_opened_since: false,
            zip_deleted_at: None,
            legacy_file: None,
            owner_pin_phc: None,
        };
        drop(store);
        let conn = rusqlite::Connection::open(layout.device_db()).unwrap();
        conn.execute(
            "INSERT INTO migration (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                bir_core::legacy_claim::RECORD_KEY,
                serde_json::to_string(&record).unwrap()
            ],
        )
        .unwrap();
        drop(conn);
        assert_eq!(
            serve_database_for(&layout, Some(&jane)).unwrap(),
            layout.legacy_database(),
            "the claiming account's in-progress move is the positive control"
        );
        let err = serve_database_for(&layout, Some(&other)).unwrap_err();
        assert!(
            err.contains("has not claimed"),
            "another account opens the claimant's legacy file: {err}"
        );

        // Another account's room exists: the legacy file is no longer opened.
        layout
            .create_room_dir(&room_id_for("https://api.buwiz.com", "user-2"))
            .unwrap();
        assert_eq!(
            serve_database_for(&layout, Some(&jane)).unwrap_err(),
            NOT_SIGNED_IN
        );
        assert_eq!(
            serve_database_for(&layout, None).unwrap_err(),
            NOT_SIGNED_IN
        );
    }

    /// #527 box 18, THE MULTI-ACCOUNT MATRIX: one pass over two accounts, then three, through
    /// serve()'s own start-up, covering the four things the account-change test owed:
    /// - the rooms layout on disk: every account's `rooms/<id>/bir_data.db` and its device.db
    ///   row, all present at once, none disturbed by another account's serve;
    /// - the start-up wait: with the port held, `serve --wait` waits (no pid file, the waiting
    ///   line), then comes up the moment the port frees;
    /// - the discovery record: hosts/<pid>-<port>.json under the runtime root names app bir,
    ///   executable bir, this process and the serve address — and is gone once serve stops;
    /// - the signed-out case's process file: nobody signed in — serve never writes the pid
    ///   file and exits at once with the sign-in refusal.
    #[test]
    fn the_multi_account_matrix_two_and_three_accounts() {
        crate::test_isolation::run_in_child(
            "agent::headless::tests::the_multi_account_matrix_two_and_three_accounts",
            || {
                let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
                use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
                use gpui_agent::Op;
                let dir = tempfile::tempdir().unwrap();
                let layout = Layout::at(dir.path().join("device"));
                let account_path = layout.device_dir().join("buwiz-cloud-account.json");
                std::fs::create_dir_all(layout.device_dir()).unwrap();

                let seed_room = |server: &str, user: &str| -> bir_core::rooms::RoomId {
                    let room = room_id_for(server, user);
                    // The store first: once `rooms/` exists without device.db the store reads as lost.
                    let store = DeviceStore::open(&layout).unwrap();
                    layout.create_room_dir(&room).unwrap();
                    drop(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room)).unwrap(),
                    );
                    store
                        .add_room(&RoomRecord {
                            room_id: room.clone(),
                            origin: server.to_owned(),
                            user_id: user.to_owned(),
                            email: Some(format!("{user}@example.test")),
                            created_at: "2026-12-02T00:00:00+00:00".to_owned(),
                            from_legacy: false,
                            practice: false,
                        })
                        .unwrap();
                    room
                };
                let server = "http://localhost:3008";
                let account_a = stored_for(server, "user-a");
                let account_b = stored_for(server, "user-b");
                let account_c = stored_for(server, "user-c");
                let room_a = seed_room(server, "user-a");
                let room_b = seed_room(server, "user-b");

                let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let serve_addr = holder.local_addr().unwrap().to_string();
                let pid_path = dir.path().join("serve.pid");
                let runtime_dir = dir.path().join("rt");
                // No ENV_ACCOUNT_FILE here, deliberately: the device-folder override already scopes the
                // account file to this install, and a process-wide variable would invite every parallel
                // test's clear_stored or save_stored to delete or overwrite it (the first parallel-run
                // failure mode). What little env remains is inert for the other tests in this binary.
                let env: Vec<(&str, Option<String>)> = vec![
                    ("EBIR_TEST_ENV", Some("1".into())),
                    ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
                    ("GPUI_AGENT", Some("1".into())),
                    ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
                    ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
                    (
                        "BIR_HEADLESS_LOG",
                        Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
                    ),
                    (
                        "BIR_HEADLESS_PID",
                        Some(pid_path.to_str().unwrap().to_owned()),
                    ),
                    (
                        "GPUI_AGENT_RUNTIME_DIR",
                        Some(runtime_dir.to_str().unwrap().to_owned()),
                    ),
                ];
                bir_core::test_env::with_vars_scoped(env, || {
                    let _guards = ProofGuards::arm();
                    // Panic-safe: a failing assert must not leak this install's device folder into the
                    // tests sharing this thread.
                    struct DeviceDirReset;
                    impl Drop for DeviceDirReset {
                        fn drop(&mut self) {
                            bir_core::platform::set_device_dir_override(None);
                        }
                    }
                    let _device_reset = DeviceDirReset;
                    bir_core::platform::set_device_dir_override(Some(
                        layout.device_dir().to_path_buf(),
                    ));
                    let log = || {
                        std::fs::read_to_string(dir.path().join("serve.log")).unwrap_or_default()
                    };
                    let spawn_serve = |wait: bool| {
                        let device = bir_core::platform::capture_device_dir_override();
                        let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
                        let outcome_in_thread = outcome.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            tx.send(()).unwrap();
                            *outcome_in_thread.lock().unwrap() =
                                Some(device.run(|| super::serve(wait)));
                        });
                        rx.recv().unwrap();
                        outcome
                    };
                    let wait_for_hello = |outcome: &std::sync::Arc<
                        std::sync::Mutex<Option<Result<(), std::process::ExitCode>>>,
                    >| {
                        let mut client =
                            gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                                .with_timeout(std::time::Duration::from_secs(3))
                                .with_token("proof-token".to_owned());
                        let deadline =
                            std::time::Instant::now() + std::time::Duration::from_secs(30);
                        loop {
                            if client.expect_ok(Op::Hello).is_ok() {
                                return;
                            }
                            assert!(
                                outcome.lock().unwrap().is_none(),
                                "serve died; log: {}",
                                log()
                            );
                            assert!(
                                std::time::Instant::now() < deadline,
                                "the daemon never answered; log: {}",
                                log()
                            );
                            std::thread::sleep(std::time::Duration::from_millis(150));
                        }
                    };
                    // The loop notices an account change through a batch (or the cron's tick): hammer
                    // Hello until the refusal — the same pattern the account-change proof uses.
                    let hammer = || {
                        let mut client =
                            gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                                .with_timeout(std::time::Duration::from_secs(3))
                                .with_token("proof-token".to_owned());
                        for _ in 0..40 {
                            if client.expect_ok(Op::Hello).is_err() {
                                return;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(100));
                        }
                    };
                    let rows = || -> Vec<String> {
                        let mut rows: Vec<String> = DeviceStore::open(&layout)
                            .unwrap()
                            .rooms()
                            .unwrap()
                            .iter()
                            .map(|record| record.user_id.clone())
                            .collect();
                        rows.sort();
                        rows
                    };
                    let room_files = || -> usize {
                        std::fs::read_dir(layout.rooms_dir())
                            .map(|entries| {
                                entries
                                    .filter_map(|entry| entry.ok())
                                    .filter(|entry| entry.path().join("bir_data.db").is_file())
                                    .count()
                            })
                            .unwrap_or(0)
                    };
                    let record_files = || -> Vec<std::path::PathBuf> {
                        let hosts = runtime_dir.join("hosts");
                        if !hosts.is_dir() {
                            return Vec::new();
                        }
                        std::fs::read_dir(hosts)
                            .unwrap()
                            .filter_map(|entry| entry.ok())
                            .map(|entry| entry.path())
                            .filter(|path| {
                                path.extension()
                                    .is_some_and(|extension| extension == "json")
                            })
                            .collect()
                    };

                    // ---- TWO ACCOUNTS: A signed in, the port held — the start-up wait ----
                    bir_core::account_session::save_stored(&account_a).unwrap();
                    let outcome = spawn_serve(true);
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    assert!(
                        !pid_path.exists(),
                        "the start-up wait never publishes a pid while the port is held"
                    );
                    // (the "waiting for bind" line goes to stderr, never the daemon log — the pid
                    // file's absence above and the start-up below are the wait's observable proof)
                    drop(holder);
                    wait_for_hello(&outcome);

                    // the process file and the discovery record, while A is served
                    assert!(pid_path.exists(), "the pid file is written once up");
                    let pid: u32 = std::fs::read_to_string(&pid_path)
                        .unwrap()
                        .trim()
                        .parse()
                        .expect("the pid file holds a pid");
                    assert_eq!(pid, std::process::id(), "the pid is this process's");
                    let records = record_files();
                    assert_eq!(records.len(), 1, "one discovery record: {records:?}");
                    let record: serde_json::Value =
                        serde_json::from_str(&std::fs::read_to_string(&records[0]).unwrap())
                            .unwrap();
                    assert_eq!(record["app"], super::APP);
                    assert_eq!(record["executable"], super::RECORD_EXECUTABLE);
                    assert_eq!(record["pid"], std::process::id());
                    assert_eq!(record["addr"], serve_addr);

                    // A's room is what is served: it is owner-locked by the daemon (the test itself
                    // cannot open it), while B's room — not served — opens and closes fine.
                    assert!(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room_a))
                            .is_err(),
                        "A's room is owner-locked while served"
                    );
                    drop(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room_b))
                            .unwrap(),
                    );
                    assert_eq!(rows(), vec!["user-a".to_owned(), "user-b".to_owned()]);
                    assert_eq!(room_files(), 2, "both rooms on disk");
                    assert!(layout.room_database(&room_a).is_file());
                    assert!(layout.room_database(&room_b).is_file());

                    // the account change A→B: serve exits 3, the pid file and the record are gone
                    bir_core::account_session::save_stored(&account_b).unwrap();
                    hammer();
                    wait_for_serve_exit(&outcome);
                    assert!(
                        matches!(outcome.lock().unwrap().as_ref(), Some(Err(code)) if code == &std::process::ExitCode::from(3)),
                        "the account-change exit is 3: {:?}",
                        outcome.lock().unwrap()
                    );
                    assert!(!pid_path.exists(), "the pid file is gone once stopped");
                    assert!(
                        record_files().is_empty(),
                        "the discovery record is gone once stopped: {:?}",
                        record_files()
                    );

                    // ---- THREE ACCOUNTS: C's room joins; B serves, then C, layout intact throughout ----
                    let room_c = seed_room(server, "user-c");
                    assert_eq!(
                        rows(),
                        vec![
                            "user-a".to_owned(),
                            "user-b".to_owned(),
                            "user-c".to_owned()
                        ]
                    );
                    let outcome_b = spawn_serve(true);
                    wait_for_hello(&outcome_b);
                    assert!(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room_b))
                            .is_err(),
                        "B's room is owner-locked while served"
                    );
                    drop(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room_a))
                            .unwrap(),
                    );
                    assert_eq!(room_files(), 3, "all three rooms on disk");
                    bir_core::account_session::save_stored(&account_c).unwrap();
                    hammer();
                    wait_for_serve_exit(&outcome_b);
                    assert!(!pid_path.exists(), "the pid file is gone after B's exit");

                    let outcome_c = spawn_serve(true);
                    wait_for_hello(&outcome_c);
                    assert!(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room_c))
                            .is_err(),
                        "C's room is owner-locked while served"
                    );
                    drop(
                        bir_core::db::open_serve_database_at(&layout.room_database(&room_a))
                            .unwrap(),
                    );
                    assert_eq!(room_files(), 3, "no account's room is disturbed");
                    assert_eq!(
                        rows(),
                        vec![
                            "user-a".to_owned(),
                            "user-b".to_owned(),
                            "user-c".to_owned()
                        ]
                    );
                    // serve_database_for — the resolution the loop used — agrees for every account.
                    use super::serve_database_for;
                    assert_eq!(
                        serve_database_for(&layout, Some(&account_a)).unwrap(),
                        layout.room_database(&room_a)
                    );
                    assert_eq!(
                        serve_database_for(&layout, Some(&account_b)).unwrap(),
                        layout.room_database(&room_b)
                    );
                    assert_eq!(
                        serve_database_for(&layout, Some(&account_c)).unwrap(),
                        layout.room_database(&room_c)
                    );

                    // sign out under C: the running serve exits; then the signed-out START-UP case —
                    // serve refuses at once and never writes the process file.
                    let _ = std::fs::remove_file(&account_path);
                    bir_core::account_session::cache_owner(None);
                    hammer();
                    wait_for_serve_exit(&outcome_c);
                    assert!(!pid_path.exists(), "the pid file is gone after C's exit");

                    let outcome_out = spawn_serve(false);
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
                    loop {
                        if outcome_out.lock().unwrap().is_some() {
                            break;
                        }
                        assert!(
                            std::time::Instant::now() < deadline,
                            "the signed-out serve did not refuse at once"
                        );
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    assert!(
                        outcome_out
                            .lock()
                            .unwrap()
                            .as_ref()
                            .is_some_and(Result::is_err),
                        "the signed-out serve refuses: {:?}",
                        outcome_out.lock().unwrap()
                    );
                    assert!(
                        !pid_path.exists(),
                        "the signed-out case never writes the process file"
                    );
                    assert_eq!(
                        serve_database_for(&layout, None).unwrap_err(),
                        super::NOT_SIGNED_IN,
                        "the signed-out refusal is the sign-in line"
                    );
                });
            },
        );
    }

    /// A start-up failure explains itself in the daemon log even when serve runs in-process,
    /// the matrix's shape: before the tee the file stayed empty because start-up errors only
    /// went to stderr, and a dead serve read as `serve died; log:` with nothing after it.
    /// The port-held contrast the matrix relies on since rounds two and three spawn with the
    /// wait: with the port held, `serve(false)` dies at once while `serve(true)` waits and
    /// then serves — so a rebind that loses a scheduling race is a wait, never a death.
    #[test]
    fn serve_startup_errors_reach_the_log_and_the_wait_survives_a_held_port() {
        crate::test_isolation::run_in_child(
            "agent::headless::tests::serve_startup_errors_reach_the_log_and_the_wait_survives_a_held_port",
            || {
                let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
                use bir_core::rooms::{DeviceStore, Layout, RoomRecord, room_id_for};
                use gpui_agent::Op;
                let dir = tempfile::tempdir().unwrap();
                let layout = Layout::at(dir.path().join("device"));
                std::fs::create_dir_all(layout.device_dir()).unwrap();
                let server = "http://localhost:3008";
                let room = room_id_for(server, "user-a");
                let store = DeviceStore::open(&layout).unwrap();
                layout.create_room_dir(&room).unwrap();
                drop(bir_core::db::open_serve_database_at(&layout.room_database(&room)).unwrap());
                store
                    .add_room(&RoomRecord {
                        room_id: room.clone(),
                        origin: server.to_owned(),
                        user_id: "user-a".to_owned(),
                        email: Some("user-a@example.test".to_owned()),
                        created_at: "2026-12-02T00:00:00+00:00".to_owned(),
                        from_legacy: false,
                        practice: false,
                    })
                    .unwrap();

                let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let serve_addr = holder.local_addr().unwrap().to_string();
                let log_file = dir.path().join("serve.log");
                let env: Vec<(&str, Option<String>)> = vec![
                    ("EBIR_TEST_ENV", Some("1".into())),
                    ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
                    ("GPUI_AGENT", Some("1".into())),
                    ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
                    ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
                    (
                        "BIR_HEADLESS_LOG",
                        Some(log_file.to_str().unwrap().to_owned()),
                    ),
                    (
                        "BIR_HEADLESS_PID",
                        Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
                    ),
                    (
                        "GPUI_AGENT_RUNTIME_DIR",
                        Some(dir.path().join("rt").to_str().unwrap().to_owned()),
                    ),
                ];
                bir_core::test_env::with_vars_scoped(env, || {
                    let _guards = ProofGuards::arm();
                    struct DeviceDirReset;
                    impl Drop for DeviceDirReset {
                        fn drop(&mut self) {
                            bir_core::platform::set_device_dir_override(None);
                        }
                    }
                    let _device_reset = DeviceDirReset;
                    bir_core::platform::set_device_dir_override(Some(
                        layout.device_dir().to_path_buf(),
                    ));
                    bir_core::account_session::save_stored(&stored_for(server, "user-a")).unwrap();

                    // The port is held: serve without the wait dies at once — the death the
                    // matrix's rounds two and three risked on a lost rebind race — and the
                    // refusal explains itself in the daemon log, never in prose on stderr alone.
                    let died = super::serve(false);
                    assert!(died.is_err(), "a held port kills the no-wait serve");
                    let written = std::fs::read_to_string(&log_file).unwrap_or_default();
                    assert!(
                        written.contains("in use") || written.contains("failed to bind"),
                        "the start-up failure explains itself in the daemon log, got: {written:?}"
                    );

                    // The wait instead outlives the held port and serves once it frees.
                    let device = bir_core::platform::capture_device_dir_override();
                    let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
                    let outcome_in_thread = outcome.clone();
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        tx.send(()).unwrap();
                        *outcome_in_thread.lock().unwrap() =
                            Some(device.run(|| super::serve(true)));
                    });
                    rx.recv().unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(1200));
                    assert!(
                        outcome.lock().unwrap().is_none(),
                        "the waiting serve outlives the held port"
                    );
                    drop(holder);
                    let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                        .with_timeout(std::time::Duration::from_secs(3))
                        .with_token("proof-token".to_owned());
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                    loop {
                        if client.expect_ok(Op::Hello).is_ok() {
                            break;
                        }
                        assert!(
                            outcome.lock().unwrap().is_none(),
                            "the waiting serve died; log: {}",
                            std::fs::read_to_string(&log_file).unwrap_or_default()
                        );
                        assert!(std::time::Instant::now() < deadline, "never answered");
                        std::thread::sleep(std::time::Duration::from_millis(150));
                    }
                    // sign out so the serve exits and the thread joins the test's end cleanly
                    let account_path = layout.device_dir().join("buwiz-cloud-account.json");
                    let _ = std::fs::remove_file(&account_path);
                    bir_core::account_session::cache_owner(None);
                    for _ in 0..40 {
                        if client.expect_ok(Op::Hello).is_err() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    wait_for_serve_exit(&outcome);
                });
            },
        );
    }

    /// #5, THE PROOF: through serve()'s own start-up and one batch, on the token-fetching
    /// transport of #613's F6 tests — never the dry run, whose route never reaches
    /// AccountTokens or SEND_CONTEXT. A queued → sent: the transport's open really asked the
    /// process-wide AccountTokens for a token under the worker's SEND_CONTEXT (the counters
    /// count it), and the store counted the send. Then B on disk → the batch's client still
    /// gets its clear error, the daemon does the one shared close and exits: the room's lock
    /// is free (the test opens the room itself) and the pid file is gone. The nobody-on-disk
    /// case: the same. Positive control: with A still on disk the same batch is answered,
    /// never refused. STORED_OWNER is restored, the transport restored, and the global cron
    /// worker stopped at the end.
    #[test]
    fn serve_exits_on_the_account_change_through_the_relay_route() {
        let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
        use bir_core::forms::{Form2551QDraft, form_2551q::Item13Election};
        use gpui_agent::Op;
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");

        // the room before serve opens it: one reviewed profile, one queued 2551Q
        {
            let (opened, _) = bir_core::db::open_serve_database_at(&db_path).unwrap();
            let profile = reviewed_profile();
            let mut draft = Form2551QDraft::new_from_effective_profile(&profile, 2024, 1);
            draft.item_13_election = Item13Election::Graduated;
            draft.transition_to_queued().unwrap();
            opened.save_profile(profile).unwrap();
            opened.save_queued_2551q_draft_and_election(&draft).unwrap();
        }

        let account_a = stored_for("http://localhost:3008", "user-a");
        let account_b = stored_for("http://localhost:3008", "user-b");
        // the port is held until the env is set, then freed for serve to bind
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::background_cron::use_token_fetching_transport(true);
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();
            let pid_path = dir.path().join("serve.pid");
            let log = || std::fs::read_to_string(dir.path().join("serve.log")).unwrap_or_default();

            // POSITIVE CONTROL: with A on disk the batch is answered, never refused.
            let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered; log: {}",
                    log()
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }

            // A queued → SENT: the token fetch happened (the open counted it) and the send
            // was stored — never the dry-run route, which reaches neither.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
            loop {
                let (opens, stores) = bir_core::background_cron::token_transport_counts();
                if opens > 0 && stores > 0 {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "no token-fetching send happened (opens {opens}, stores {stores}); log: {}",
                    log()
                );
                std::thread::sleep(std::time::Duration::from_millis(300));
            }

            // B on disk: the next batch is refused with the clear error, then the daemon
            // does the one shared close and exits.
            bir_core::account_session::save_stored(&account_b).unwrap();
            // no pause: the batch must reach the serve loop before the cron's own tick can
            // close the room first — the batch path's clear error is what is asserted here
            // Either refusal order is the ruling working: the batch reaches the serve loop
            // first and is answered with the clear error, or the cron's own tick closes the
            // room first and the batch dies with the connection. What must NEVER happen is
            // the batch answered Ok — the change is always seen.
            // N1: STICKY, not resettable — B's save precedes the first Hello, so ANY Ok at
            // all fails, whether a later Err follows it or not. Either refusal order is the
            // ruling working: the clear error, or the close's own disconnect.
            for _ in 0..20 {
                match client.expect_ok(Op::Hello) {
                    Ok(_) => panic!("a batch under B is never answered Ok"),
                    Err(error) => {
                        assert!(
                            error.to_string().contains("the signed-in account changed")
                                || error.to_string().contains("no reply")
                                || error.to_string().contains("connect")
                                || error.to_string().contains("closed"),
                            "the clear error or the close's own disconnect, got: {error}"
                        );
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            wait_for_serve_exit(&outcome);
            assert!(
                !pid_path.exists(),
                "the pid file is gone once the daemon has stopped"
            );
            // the room's lock is FREE: the test opens the room itself
            drop(
                bir_core::db::open_serve_database_at(&db_path).unwrap_or_else(|error| {
                    panic!("the room must open again after the close: {error}")
                }),
            );

            // nobody on disk: the same. A fresh serve under B, then the file goes away.
            bir_core::account_session::save_stored(&account_b).unwrap();
            let outcome2 = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome2_in_thread = outcome2.clone();
            let (tx2, rx2) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx2.send(()).unwrap();
                *outcome2_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx2.recv().unwrap();
            let mut client2 = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client2.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the second daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // sign out entirely: nobody on disk
            let _ = std::fs::remove_file(&account_path);
            bir_core::account_session::cache_owner(None);
            // N1: sticky here too — nobody on disk precedes the first Hello, so ANY Ok fails.
            for _ in 0..20 {
                match client2.expect_ok(Op::Hello) {
                    Ok(_) => panic!("a batch with nobody on disk is never answered Ok"),
                    Err(error) => {
                        assert!(
                            error.to_string().contains("the signed-in account changed")
                                || error.to_string().contains("no reply")
                                || error.to_string().contains("connect")
                                || error.to_string().contains("closed"),
                            "the clear error or the close's own disconnect, got: {error}"
                        );
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            wait_for_serve_exit(&outcome2);
            drop(
                bir_core::db::open_serve_database_at(&db_path)
                    .unwrap_or_else(|error| panic!("the room must open again: {error}")),
            );

            // the Drop guards restore STORED_OWNER, the transport, and the cron worker even
            // when an assertion panics — the release workflows' cargo test runs these too.
        });
    }

    /// D3: a refresh the server rejects is the revoked account's end in the daemon too. The
    /// hook serve registered clears only the matching stored credential, asks for the shared
    /// close, and the serve loop exits with the account-change code instead of serving the room on.
    #[test]
    fn serve_exits_with_code_3_after_a_rejected_refresh() {
        let _queue_turn = bir_core::background_cron::queue_transport_test_turn_blocking();
        use bir_core::forms::{Form2551QDraft, form_2551q::Item13Election};
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        {
            let (opened, _) = bir_core::db::open_serve_database_at(&db_path).unwrap();
            let profile = reviewed_profile();
            let mut draft = Form2551QDraft::new_from_effective_profile(&profile, 2024, 1);
            draft.item_13_election = Item13Election::Graduated;
            draft.transition_to_queued().unwrap();
            opened.save_profile(profile).unwrap();
            opened.save_queued_2551q_draft_and_election(&draft).unwrap();
        }

        let server_url = invalid_grant_server();
        let mut account = stored_for(&server_url, "user-a");
        account.access_expires_at_unix = 0;
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            ("BIR_SFTP_DRY_RUN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::background_cron::use_token_fetching_transport(true);
            bir_core::background_cron::reset_token_transport_counts();
            bir_core::account_session::save_stored(&account).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();

            wait_for_serve_exit(&outcome);
            let finished = outcome.lock().unwrap();
            let result = finished.as_ref().unwrap().as_ref();
            assert!(
                matches!(result, Err(code) if *code == std::process::ExitCode::from(3)),
                "a rejected refresh exits with code 3, got {result:?}; log: {}",
                std::fs::read_to_string(dir.path().join("serve.log")).unwrap_or_default()
            );
            assert!(
                bir_core::cloud_account::load_stored_account()
                    .unwrap()
                    .is_none(),
                "the rejected credential stayed stored"
            );
        });
    }

    /// N8: the proof's global-state restores as Drop guards, so a panicking assertion can
    /// never leak them into the next test of the same process.
    struct ProofGuards;
    impl ProofGuards {
        fn arm() -> Self {
            ProofGuards
        }
    }
    impl Drop for ProofGuards {
        fn drop(&mut self) {
            bir_core::account_session::cache_owner(None);
            bir_core::background_cron::use_token_fetching_transport(false);
            bir_core::background_cron::request_shutdown();
        }
    }

    /// A serve under test is stopped even when the assertion that fails is one of the
    /// polling waits: dropping the guard asks it to shut down and joins its thread when
    /// it exits in time. A serve that never exits is detached rather than hanging CI.
    struct ServeShutdownGuard {
        client: gpui_agent::AgentClient,
        serve: Option<std::thread::JoinHandle<()>>,
        detached: bool,
    }

    impl ServeShutdownGuard {
        fn new(addr: std::net::SocketAddr, serve: std::thread::JoinHandle<()>) -> Self {
            Self {
                client: gpui_agent::AgentClient::connect(addr)
                    .with_timeout(std::time::Duration::from_secs(3))
                    .with_token("proof-token".to_owned()),
                serve: Some(serve),
                detached: false,
            }
        }

        fn client(&mut self) -> &mut gpui_agent::AgentClient {
            &mut self.client
        }

        fn shutdown_and_join(&mut self) {
            if self.serve.is_none() {
                return;
            }
            let _ = self.client.expect_ok(gpui_agent::Op::Shutdown);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                if self.serve.as_ref().is_some_and(|serve| serve.is_finished()) {
                    if let Some(serve) = self.serve.take() {
                        let _ = serve.join();
                    }
                    return;
                }
                if std::time::Instant::now() >= deadline {
                    // Dropping the handle detaches the thread. A failed polling assertion must
                    // still report instead of hanging the whole test binary behind join().
                    let _ = self.serve.take();
                    self.detached = true;
                    eprintln!(
                        "serve thread did not exit within 10 seconds after Shutdown; detaching it"
                    );
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }

    impl Drop for ServeShutdownGuard {
        fn drop(&mut self) {
            self.shutdown_and_join();
        }
    }

    fn wait_for_serve_exit(
        outcome: &std::sync::Arc<std::sync::Mutex<Option<Result<(), std::process::ExitCode>>>>,
    ) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
        loop {
            if outcome.lock().unwrap().is_some() {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the daemon did not exit after the account change"
            );
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    /// N2, the proof that discriminates: ONE batch — the mailbox's own posts — worked through
    /// by the production loop body, with the account check FLIPPING between request 1 and
    /// request 2. Request 1 is answered; request 2 and every later request are refused with
    /// the clear error and the verdict is the fatal close. With the check at batch level the
    /// whole batch is answered — the test fails. (The pipeline-shaped proof could never batch:
    /// the driver answers one request per connection, so the second loop iteration never ran.)
    #[test]
    fn a_batch_is_checked_before_each_request() {
        use gpui_agent::{Op, protocol::Request};
        use std::sync::{Arc, Mutex};
        let mailbox = gpui_agent::AgentMailbox::new();
        let rx1 = mailbox.push(Request::new("r1", Op::Hello));
        let rx2 = mailbox.push(Request::new("r2", Op::Hello));
        let rx3 = mailbox.push(Request::new("r3", Op::Hello));
        let batch = mailbox.take();
        assert_eq!(
            batch.len(),
            3,
            "positive control: one batch of three requests"
        );
        let host = Arc::new(Mutex::new(crate::agent::session::Session::new(
            crate::agent::session::UiQueue::discarding(),
        )));
        let close = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // the check flips after the first call: request 1 passes, request 2 is the change
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let check = || {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                Ok(None)
            } else {
                Err(super::AccountRefusal::Changed)
            }
        };
        let verdict = super::process_batch(batch, &host, &close, &check);
        assert!(
            matches!(verdict, super::BatchVerdict::RefusedFatal),
            "the batch ends in the fatal close"
        );
        assert!(rx1.recv().unwrap().ok, "request 1 is answered");
        let err2 = rx2.recv().unwrap();
        assert!(!err2.ok, "request 2 is refused");
        assert!(
            err2.error
                .unwrap_or_default()
                .contains("the signed-in account changed"),
            "the refusal is the clear error"
        );
        assert!(
            !rx3.recv().unwrap().ok,
            "request 3 — the rest of the batch — is refused"
        );
    }

    /// N7: a read ERROR of the sign-in file is not an account change. The batch is refused
    /// with the read error, and the daemon KEEPS RUNNING — where the old code read
    /// `.ok().flatten()`, counted the error as nobody-on-disk and exited. Positive control:
    /// once the file reads again, the next batch is answered Ok.
    #[test]
    #[cfg(unix)]
    fn a_read_error_refuses_the_batch_but_the_daemon_keeps_running() {
        use gpui_agent::Op;
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("skipped as root: chmod 000 is ignored for root");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let account_a = stored_for("http://localhost:3008", "user-a");
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();
            let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // the file is there but cannot be READ. A trailing newline first: the
            // mtime/length/inode cache must MISS or the cached owner answers and the file
            // is never read at all.
            let mut bytes = std::fs::read(&account_path).unwrap();
            bytes.push(b'\n');
            std::fs::write(&account_path, &bytes).unwrap();
            std::fs::set_permissions(&account_path, std::fs::Permissions::from_mode(0o000))
                .unwrap();
            let error = client
                .expect_ok(Op::Hello)
                .expect_err("the batch is refused")
                .to_string();
            assert!(
                error.contains("could not be read"),
                "the refusal is the read error, got: {error}"
            );
            // restore: the daemon is still running and answers again — it did NOT exit
            std::fs::set_permissions(&account_path, std::fs::Permissions::from_mode(0o600))
                .unwrap();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "positive control failed: the daemon must keep running after a read error"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            let _ = client.expect_ok(Op::Shutdown);
            // the shutdown is real: the serve thread ends, never a slept-for assumption
            wait_for_serve_exit(&outcome);
        });
    }

    /// #4: the account check compares the OwnerKey — the normalized origin — not the raw
    /// server_url string: a trailing slash appearing or going in a same-account token refresh
    /// is not an account change, and the daemon does not exit for nothing.
    /// Positive control: a different user_id still errors.
    #[test]
    fn the_account_check_compares_the_owner_not_the_raw_url() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("account.json");
        bir_core::test_env::with_var(
            bir_core::cloud_account::ENV_ACCOUNT_FILE,
            Some(path.to_str().unwrap()),
            || {
                let slashed = stored_for("http://localhost:3008/", "user-1");
                bir_core::account_session::save_stored(&slashed).unwrap();
                let owner = bir_core::account_session::OwnerKey::of(&slashed).unwrap();
                // The expected tuple as a start under the unslashed spelling captured it.
                let unslashed = stored_for("http://localhost:3008", "user-1");
                let expected = Some((
                    bir_core::account_session::OwnerKey::of(&unslashed).unwrap(),
                    unslashed.server_url.clone(),
                ));
                assert_eq!(owner, expected.clone().unwrap().0, "the owner keys are one");
                assert!(
                    super::headless_account_error(&expected).is_ok(),
                    "a trailing slash is not an account change"
                );
                // Positive control: another user really is a change.
                let other = stored_for("http://localhost:3008", "user-2");
                bir_core::account_session::save_stored(&other).unwrap();
                assert!(
                    super::headless_account_error(&expected).is_err(),
                    "another account errors"
                );
            },
        );
    }

    /// The ruling, test (a): a reader that sees ZERO BYTES — the torn read of the in-place
    /// PermissionDenied fallback, common on Windows — gets a read error and the daemon keeps
    /// running; it does not exit as if signed out. The empty file here is exactly what the
    /// torn fallback write exposes mid-write.
    #[test]
    fn zero_bytes_is_a_read_error_and_the_daemon_keeps_running() {
        use gpui_agent::Op;
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let account_a = stored_for("http://localhost:3008", "user-a");
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();
            let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // zero bytes — the torn read of the in-place fallback. The trailing-newline cache
            // miss of the chmod test is not needed: empty differs in length from any save.
            std::fs::write(&account_path, "").unwrap();
            assert!(
                client.expect_ok(Op::Hello).is_err(),
                "the batch over a torn read is refused, not answered"
            );
            // restore: the daemon is still running and answers again — it did NOT exit
            bir_core::account_session::save_stored(&account_a).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "positive control failed: the daemon must keep running after a torn read"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            let _ = client.expect_ok(Op::Shutdown);
            wait_for_serve_exit(&outcome);
        });
    }

    /// The ruling, test (c): an old-format EMPTY file left by an earlier build is a read
    /// error, and the backstop — ten consecutive read-error batches — ends the daemon, so it
    /// is not held refusing for ever.
    #[test]
    fn an_old_empty_file_is_a_read_error_and_the_backstop_ends_it() {
        use gpui_agent::Op;
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let account_a = stored_for("http://localhost:3008", "user-a");
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();
            let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // the old-format empty file: a read error now, every batch refused
            std::fs::write(&account_path, "").unwrap();
            for batch in 1..=10 {
                assert!(
                    client.expect_ok(Op::Hello).is_err(),
                    "batch {batch} over the empty file is refused"
                );
            }
            // the backstop ends the daemon — never a slept-for assumption
            wait_for_serve_exit(&outcome);
            let end = outcome.lock().unwrap();
            let Some(result) = end.as_ref() else {
                panic!("the backstop ended the daemon after the consecutive read errors")
            };
            assert!(
                matches!(result, Err(code) if *code == std::process::ExitCode::from(4)),
                "the backstop exits 4 — never the account change's 3 — got {result:?}"
            );
        });
    }

    /// The daemon half of (b): the sentinel file — what a sign-out leaves when the remove
    /// fails — is a definite nobody, and the daemon exits AT ONCE (no backstop count, no
    /// refusal streak): one batch is enough.
    #[test]
    fn the_sentinel_file_exits_the_daemon_at_once() {
        use gpui_agent::Op;
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let account_a = stored_for("http://localhost:3008", "user-a");
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();
            let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // the sign-out's sentinel: a definite nobody — one batch ends the daemon
            // the sentinel literal pinned, not the constant: the format is a contract with
            // every build that ever wrote it, so the test spells it out
            std::fs::write(&account_path, "{\"signed_out\":true}\n").unwrap();
            let _ = client.expect_ok(Op::Hello);
            wait_for_serve_exit(&outcome);
            let end = outcome.lock().unwrap();
            assert!(
                end.is_some(),
                "the sentinel ended the daemon at once — one batch, no backstop count"
            );
        });
    }

    /// #648: a request already waiting when the server begins to stop is answered or refused,
    /// never left hanging, during the stop's wait. A jammed sending key of this room holds the
    /// close inside its bounded 30 s drain; a Hello posted in that window must come back with
    /// the account-change refusal, not a silence the client times out on.
    #[test]
    fn requests_waiting_during_the_close_are_refused_not_left_hanging() {
        use gpui_agent::Op;
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let account_a = stored_for("http://localhost:3008", "user-a");
        let account_b = stored_for("http://localhost:3008", "user-b");
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            rx.recv().unwrap();
            let mut client = gpui_agent::AgentClient::connect(serve_addr.parse().unwrap())
                .with_timeout(std::time::Duration::from_secs(3))
                .with_token("proof-token".to_owned());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if client.expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // Jam the drain: a sending key of this room never finishes, so the close waits.
            // #648 box 5: the jam key is process-wide; the guard removes it even when the test
            // fails, or every later close of the process would jam on it.
            struct JamKeyReset;
            impl Drop for JamKeyReset {
                fn drop(&mut self) {
                    bir_core::background_cron::get_active_jobs()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .remove(&bir_core::background_cron::room_job_key(
                            &bir_core::background_cron::fixed_room_key(),
                            "test-jam",
                        ));
                }
            }
            let _jam_reset = JamKeyReset;
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .insert(bir_core::background_cron::room_job_key(
                    &bir_core::background_cron::fixed_room_key(),
                    "test-jam",
                ));
            // The account changes on disk; this batch is the fatal refusal, and the close
            // begins its bounded wait right after the refusal is posted.
            bir_core::account_session::save_stored(&account_b).unwrap();
            let trigger = client.expect_ok(Op::Hello);
            // By the time the refusal is back the loop is inside the drain wait, held there
            // by the jam for up to 30 s. A small settle is not a counted tick: it only orders
            // this post after the close's start, which the jam then holds open either way.
            std::thread::sleep(std::time::Duration::from_millis(300));
            let waiting = client.expect_ok(Op::Hello);
            let _ = trigger;
            // Let the close finish so the daemon can exit.
            bir_core::background_cron::get_active_jobs()
                .lock()
                .unwrap()
                .remove(&bir_core::background_cron::room_job_key(
                    &bir_core::background_cron::fixed_room_key(),
                    "test-jam",
                ));
            let error = waiting.expect_err("the waiting request is refused, never answered");
            assert!(
                error.to_string().contains("the signed-in account changed"),
                "the refusal is the account change, got: {error}"
            );
            wait_for_serve_exit(&outcome);
        });
    }

    /// #648: the request loop itself keeps the fast polling interval right after a request
    /// and falls back to the quiet interval only after a quiet spell — the loop wiring, not
    /// only the interval arithmetic. Proven against the intervals the running loop chose.
    #[test]
    fn the_loop_polls_fast_after_a_request_and_quietly_after_a_quiet_spell() {
        use gpui_agent::Op;
        let dir = tempfile::tempdir().unwrap();
        let account_path = dir.path().join("account.json");
        let db_path = dir.path().join("bir_data.db");
        let account_a = stored_for("http://localhost:3008", "user-a");
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let serve_addr = holder.local_addr().unwrap().to_string();
        let env: Vec<(&str, Option<String>)> = vec![
            (
                bir_core::cloud_account::ENV_ACCOUNT_FILE,
                Some(account_path.to_str().unwrap().to_owned()),
            ),
            ("EBIR_TEST_ENV", Some("1".into())),
            ("BUWIZ_NO_KEYCHAIN", Some("1".into())),
            (
                "BIR_DATABASE_PATH",
                Some(db_path.to_str().unwrap().to_owned()),
            ),
            ("GPUI_AGENT", Some("1".into())),
            ("GPUI_AGENT_TOKEN", Some("proof-token".into())),
            ("GPUI_AGENT_ADDR", Some(serve_addr.clone())),
            (
                "BIR_HEADLESS_LOG",
                Some(dir.path().join("serve.log").to_str().unwrap().to_owned()),
            ),
            (
                "BIR_HEADLESS_PID",
                Some(dir.path().join("serve.pid").to_str().unwrap().to_owned()),
            ),
            (
                "GPUI_AGENT_RUNTIME_DIR",
                Some(dir.path().join("rt").to_str().unwrap().to_owned()),
            ),
        ];
        bir_core::test_env::with_vars_scoped(env, || {
            drop(holder);
            let _guards = ProofGuards::arm();
            bir_core::account_session::save_stored(&account_a).unwrap();
            let outcome = std::sync::Arc::new(std::sync::Mutex::new(None));
            let outcome_in_thread = outcome.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let serve = std::thread::spawn(move || {
                tx.send(()).unwrap();
                *outcome_in_thread.lock().unwrap() = Some(super::serve(false));
            });
            let serve_addr = serve_addr.parse().unwrap();
            let mut serve_guard = ServeShutdownGuard::new(serve_addr, serve);
            rx.recv().unwrap();
            let start = std::time::Instant::now();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            loop {
                if serve_guard.client().expect_ok(Op::Hello).is_ok() {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the daemon never answered"
                );
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            let fast = std::time::Duration::from_millis(1);
            let quiet = std::time::Duration::from_millis(50);
            let fast_window = crate::agent::DRAIN_BUSY_WINDOW;
            assert_eq!(
                fast_window,
                std::time::Duration::from_millis(500),
                "the production fast-polling window stays 500 ms"
            );
            let entries_since = |since_start: std::time::Instant| {
                let all = super::recorded_intervals_for_test()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                all.iter()
                    .filter(|(at, _, _)| *at >= since_start)
                    .cloned()
                    .collect::<Vec<_>>()
            };

            let first_at = std::time::Instant::now();
            let quiet_deadline = first_at + std::time::Duration::from_secs(10);
            let quiet_between = loop {
                if let Some(entry) = entries_since(start).into_iter().find(|(at, since, _)| {
                    *at >= first_at && since.is_some_and(|since| since >= fast_window)
                }) {
                    break entry;
                }
                assert!(
                    std::time::Instant::now() < quiet_deadline,
                    "the loop never recorded a quiet interval after the first request"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            };

            assert!(
                serve_guard.client().expect_ok(Op::Hello).is_ok(),
                "positive control: the second request is answered"
            );
            let second_at = std::time::Instant::now();
            let fast_deadline = second_at + std::time::Duration::from_secs(10);
            let fast_after_second = loop {
                if let Some(entry) = entries_since(start).into_iter().find(|(at, since, _)| {
                    *at >= second_at && since.is_some_and(|since| since < fast_window)
                }) {
                    break entry;
                }
                assert!(
                    std::time::Instant::now() < fast_deadline,
                    "the loop never recorded a fast interval after the second request"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            };

            serve_guard.shutdown_and_join();
            wait_for_serve_exit(&outcome);
            assert!(
                !serve_guard.detached,
                "the serve thread exited within the shutdown guard's deadline"
            );

            // The uniform check starts after the first request; entries recorded while the
            // client waited for the server to bind are startup records, not request-loop proof.
            let entries = entries_since(first_at);
            for (_, since, answer) in &entries {
                // Production passes None only before the first request, and drain_interval(None)
                // is the quiet interval. After the first request the same match still states it.
                if since.is_some_and(|since| since < fast_window) {
                    assert_eq!(
                        *answer, fast,
                        "every entry inside the fast window uses the fast interval: {entries:?}"
                    );
                } else {
                    assert_eq!(
                        *answer, quiet,
                        "None is before the first request; it and entries outside the fast window use quiet: {entries:?}"
                    );
                }
            }
            assert!(
                entries.iter().any(|entry| *entry == quiet_between
                    && entry.0 >= first_at
                    && entry.0 < second_at),
                "a quiet entry falls between the requests"
            );
            assert!(
                entries.iter().any(|(at, since, answer)| {
                    *at >= first_at
                        && *at < second_at
                        && since.is_some_and(|since| since < fast_window)
                        && *answer == fast
                }),
                "a fast entry follows the first request"
            );
            assert!(
                entries
                    .iter()
                    .any(|entry| *entry == fast_after_second && entry.0 >= second_at),
                "a fast entry follows the second request"
            );
        });
    }
}

/// How long the serve loop sleeps between mailbox drains, given the time
/// since the last request (`None` before the first one).
///
/// Only the wait between drains changes: requests are still taken and
/// answered one at a time, in arrival order, on the one thread that owns the
/// database, so the system model is unaffected.
fn drain_interval(since_last_request: Option<Duration>) -> Duration {
    let answer = super::drain_interval(since_last_request, Duration::from_millis(50));
    #[cfg(test)]
    recorded_intervals_for_test()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push((std::time::Instant::now(), since_last_request, answer));
    answer
}

/// #648 test instrumentation: every interval the serve loop chose, with when it chose it,
/// so a test of the request loop can prove the fast polling right after a request and the
/// fall back to the quiet interval only after a quiet spell.
#[cfg(test)]
fn recorded_intervals_for_test()
-> &'static Mutex<Vec<(std::time::Instant, Option<Duration>, Duration)>> {
    static INTERVALS: Mutex<Vec<(std::time::Instant, Option<Duration>, Duration)>> =
        Mutex::new(Vec::new());
    &INTERVALS
}

#[cfg(test)]
mod drain_interval_tests {
    use super::drain_interval;
    use std::time::Duration;

    #[test]
    fn idle_until_first_request() {
        assert_eq!(drain_interval(None), Duration::from_millis(50));
    }

    #[test]
    fn fast_while_busy_then_back_to_idle() {
        assert_eq!(
            drain_interval(Some(Duration::ZERO)),
            Duration::from_millis(1)
        );
        assert_eq!(
            drain_interval(Some(Duration::from_millis(499))),
            Duration::from_millis(1)
        );
        assert_eq!(
            drain_interval(Some(Duration::from_millis(500))),
            Duration::from_millis(50)
        );
        assert_eq!(
            drain_interval(Some(Duration::from_secs(60))),
            Duration::from_millis(50)
        );
    }
}
