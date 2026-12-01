# gpui-agent integration

The BIR agent control plane is the session in `crates/bir-app-api/src/agent/`, hosted by the
NSH app and the headless `bir` command (`crates/bir-cli`).
`bir` runs the same DB-backed `agent::session::Session` without opening a window; UI
commands are discarded and screenshots are unavailable. Discovery records use
app `bir-shell` (the name `bir-mcp` and the NSH tests select on); the headless
daemon's record names the executable `bir-headless`, so `bir-mcp` reports it as
headless mode.

## Build and install

`bir-cli` is a root workspace member, built on plain SQLite (no SQLCipher), as the NSH app:

```sh
cargo build --locked -p bir-cli
cargo install --path crates/bir-cli --locked
```

The development binary is `target/debug/bir`.

## Start a headless host

Set a non-empty token and opt into the agent before starting the daemon:

```sh
GPUI_AGENT=1 \
GPUI_AGENT_TOKEN='<local-development-token>' \
GPUI_AGENT_ADDR=127.0.0.1:17421 \
target/debug/bir serve
```

`GPUI_AGENT_ADDR` defaults to loopback port `17421`. The discovery record
advertises the actual bound address, including a dynamically assigned port.
`bir-mcp` selects records by app and executable; it identifies the
record executable `bir-headless` as headless mode.

When the signed-in account changes on disk — a sign-in or a sign-out in the app, or another
serve host — `bir serve` stops on its own: it waits up to 30 s for the old account's in-flight
sends, refuses every request still waiting, prints `the signed-in account changed; bir serve has
stopped` and exits with code 3. A wrapper or service manager must not restart it into the same
data unattended: the serve was reading the OLD account's room, and a blind restart would open
the NEW account's data without anyone choosing that. Restart only after the operator (or the
app that owns the account change) decides.

The backstop is a different stop: when the saved sign-in cannot be READ for ten batches in a
row — the file is corrupt, empty or unreadable, with no sign-in change involved — the daemon
prints `the saved sign-in cannot be read; bir serve has stopped` and exits with code 4. It is
never reported as an account change: nothing signed in or out, the read itself failed, so the
wrapper treats it as its own failure (the file needs repairing, not the account re-deciding). The repository ships no systemd/launchd service
files for `bir serve` for exactly this reason; if you write your own, do not use an automatic
`Restart=always`/`KeepAlive` without a check for exit code 3.

Use `serve --wait` when another BIR host owns the database lock, or
`serve --detach` to run in the background. `status`, `logs`, and `shutdown`
operate on the headless daemon. A host may use `BIR_DATABASE_PATH` to select a
database; automated tests use ephemeral databases and set `EBIR_TEST_ENV=1`
and `BIR_SFTP_DRY_RUN=1`.

The headless host has no painted window, screenshot backend, or UI queue.
Validation and queue transitions remain guarded by the same core capabilities
as the shell UI. `GPUI_AGENT_INSECURE_NO_TOKEN=1` is only for local demos and
must not be used for remote binds.

`form.dismiss` refuses to close a form with unsaved edits by default. To
close without writing the agent's copy of the return, invoke `form.dismiss`
with `{"discard": true}`; the result includes `"discarded": true`. The NSH
window saves what the filer typed as it leaves. (The retired GPUI shell's
`enterView` switched views without saving, so unsaved typing there was not
stored.)

`form.fields` lists boxes the agent can fill. Pass `{"locked": true}` to
include locked boxes as read-only, marked with their lock name; this does not
make them fillable, and `form.fill` still refuses locked boxes.

An invoke error beginning with `approval required:` means the window is
holding the change for the filer. It is not an ordinary failure to retry;
after the filer answers, read the return again with `form.fields`.

## Where the code lives

The session (every `invoke`), the UI-command queue, the opt-in rules, the batch drain and the headless daemon with its CLI are UI-free and
live in `crates/bir-app-api/src/agent/` (cargo features `agent`, and `headless` for the daemon): one copy, used by
the `bir` command and by the NSH app. Their tests run with `cargo test -p bir-app-api --features headless --lib agent::` (the four safety variables); the daemon end to end (`serve --detach`, `status`, `logs`, `shutdown`) with `cargo test -p bir-cli`.

## NSH app

Build with `cargo ... --manifest-path nsh/Cargo.toml --features agent` (off by default). Same opt-in as above, with two differences: the NSH
app listens on loopback only (any other `GPUI_AGENT_ADDR` is refused, token or not), and its discovery record names the executable `bir`, so
`bir-mcp` lists it (the real executable is in `hello`). `nsh/src/agent.rs` is the host: `Agent.start()` (the door boots first, so the send
guard and the database guard have run) and `Agent.drain()` (TSX calls it every 32 ms, on the thread that owns the database). `nsh/shell/agent`
polls `agent_take` every 50 ms, only while the listener runs, and applies `refresh`, `go`, `open`, `choose`, `review` and `quit` to the
frame as `app/main.js` did. An agent's queue request is the host function `agent_send_draft`: the same validate, standing OK and Queue as the
UI; the door's send guard has forced a dry run (`nsh/tests/agent_send.rs`).

The window itself has a second control plane, from `hexuria/nsh-gpui-agent` (one crate per platform, linked by `agent` on macOS, Linux,
Windows, iOS and Android; `nsh/src/agent.rs` installs it before the first surface opens): the semantic tree, press, type, key, scroll and
a PNG of the window. It listens at `GPUI_AGENT_ADDR` (the data plane then takes another port;
read it from the discovery record) and is not in `bir-mcp`: use the `gpui-agent` CLI. The `nsh` CLI builds its hosts without app features, so
`just nsh-agent-check` sets `nsh/agent/cargo-with-agent.sh` as `$CARGO`, which adds the feature to the generated host's build. That
script also stops the build when the generated workspace does not redirect the plug's NSH to the app's checkout, which means the `nsh`
command line is older than the pin and must be rebuilt.
`nsh/tests/window_plane.rs` drives a real window with both planes.
