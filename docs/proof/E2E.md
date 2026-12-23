# End-to-end runs: `just e2e`

One shared way for a test machine (a Devin VM, a CI runner) to drive the real app as a person does, on every
platform, so that no machine writes a driver of its own. A run starts the app, runs a suite of
[gpui-agent recipes](https://github.com/hexuria/gpui-agent/blob/main/docs/RECIPES.md), and writes one report.

```sh
just e2e check smoke                                                   # no app: is every recipe of the suite sound?
just e2e macos smoke --allow-send                                      # the whole smoke suite in a real window
just e2e android smoke --only sign-up --only navigate                  # a part of it (no Queue: no --allow-send)
just store-shots windows                                               # the Microsoft Store captures through the mock sign-in
just store-shots-apple ios                                            # the App Store captures through the mock sign-in
```

`target` is `macos`, `linux`, `windows`, `ios` (the Simulator) or `android` (the emulator). The command is
`python3 scripts/e2e <target> [suite] [options]` under the hood; `--help` lists the options. `just` passes the
options on as words (this justfile supports `just` releases without per-argument quoting): an option value with a
space in it (an `--out` folder) goes to `python3 scripts/e2e` directly.

The run does not depend on `.env`: the runner launches the app in the dry-run test environment itself, and removes
the live SFTP and relay variables (`BIR_SFTP_HOST`, `_PORT`, `_USERNAME`, `_PASSWORD`, `_LIVE`,
`_ACCEPT_ANY_HOST_KEY`, `BIR_RELAY_URL`, `BUWIZ_RELAY_SEND`) that `just` reads from `.env`; `nsh-run-agent` removes
them again after its own read of `.env`. The recipe also names every pinned or removed safety key in
`BIR_DOTENV_SKIP` (names only, never values), and the app's own startup `.env` read skips those names, so the file
cannot restore a removed key or replace a pinned one. Before recipes run, the runner asks `app.env_guard` for the redacted
skip/presence report and fails the launch if a removed key is present or unguarded. An account server that is not on
this machine (`BUWIZ_SERVER_URL`, `BUWIZ_ACCOUNT_URL`) is removed too, by both, so a debug build talks to the local
mock.

A controlled sign-in mode may remove `BIR_AUTH_BYPASS`, an account address or a live-send name by listing only those
names in `BIR_LAUNCH_REMOVE` for the launch (`remove_launch_key` in the runner does this and guards the same name).
The dry-run, test-mode and no-keychain pins are never removable. This is the seam the mock-account sign-in mode uses;
it is not a way to make a live build.

## `--accounts test`

`--accounts test` is the one production-account exception. The runner itself launches signed out in rooms mode, then signs in through the real sign-in page only as `jane@buwiz.com`. It requires the fixed code from the organisation's `VERIFICATION_CODE` secret in the runner's environment, passes it to `gpui-agent type --stdin` (never as a recipe parameter or command-line argument), removes it from the app's environment, takes no screenshot while the code is visible, and scans uncompressed evidence bytes for the code in UTF-8 and UTF-16 forms, deleting a leaking evidence file before the run fails; compressed evidence is not scanned. The account URLs are exactly the production account/API hosts. The API host is required for sign-in and its account session: `POST /auth/email/start`, `/auth/email/resend` and `/auth/email/verify`; then `GET /me`, token refresh at `POST /oauth/token`, account TIN reads/writes at `GET` or `POST /api/tax-profiles`, and sign-out at `POST /api/auth/logout`. The account host is the browser/account-site origin used by the sign-in fallback and account links. No filing or relay endpoint is needed. Non-host relay and filing selectors are removed (`BUWIZ_RELAY_SEND` and every `BIR_SFTP_*` live-send variable), a caller-set `BIR_RELAY_URL` or `BIR_SFTP_HOST` is refused before launch, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_LIVE=1` are refused, and `EBIR_TEST_ENV=1` plus `BIR_SFTP_DRY_RUN=1` force every filing route to dry-run, so no relay or filing call can go to the API host, the production relay or the real BIR. Suite `sign_in` recipes are refused in this mode: sign-in is runner-owned, and no other account may be named. On a fresh device the runner completes the first-sign-in Set PIN page with an invented four-digit device PIN independent of the verification code and typed on stdin, then waits for first-run setup. `--allow-send` is refused before launch. The suite's own sign-out recipe may run in this mode. Before stopping, the runner signs out best-effort through Settings > Account, using the narrow path on phone/Linux; an already signed-out gate is success, and cleanup failure fails the run because the account may still be signed in. On POSIX the per-run marker is owner-only before the token is written; on Windows the per-run folder's own permissions are the protection (no ACL change is made). If sign-in stops while a request is pending, before or after the code page, the report says `pending, not cancelled`: the run's local pending state is removed, but no server cancel has happened.

## `--accounts mock`

A plain run keeps the old development bypass: the account gate is open and no account exists. `--accounts mock` is for
recipes that must prove sign-in and per-account behavior in the real app. It starts `just mock-account --auto-approve`
(the same loopback in-memory server the Android development scripts use, pinned to `127.0.0.1:3008`), stops it at the
end, points both `BUWIZ_SERVER_URL` and `BUWIZ_ACCOUNT_URL` at `http://127.0.0.1:3008`, and sets `BIR_AUTH_BYPASS`
to `0`: the gate opens only for the exact value `1`, the app's dotenv does not replace a variable that is already set,
and PowerShell does not treat `0` as an unset variable the way it treats an empty one. The run sets both variables:
`BIR_DEVICE_DIR` is its own absolute `~/BuwizNsh/agents/e2e-<target>-<time>-<id>/` folder, and `BIR_DATABASE_PATH`
is `<that folder>/bir_data.db`. An app built with the seam lets `BIR_DEVICE_DIR` win and runs in rooms mode
(`device.db`, `rooms/<id>/bir_data.db`, and the sign-in files inside that folder); an app built before it ignores the
device variable but stays in single-room mode inside the same per-run folder, never in the machine user's real data
folder, and is refused by the launch proof below. The saved and pending sign-in files are pinned inside the same
per-run folder, removed before launch, and
go with that folder afterwards, so no earlier sign-in or half-finished sign-in can carry into the run. A plain run
keeps one scratch database file directly in `~/BuwizNsh/agents/`; it still shares the device store and identity there,
and this change leaves it alone. Only the mock run's pinned sign-in files are removed: scratch cleanup never touches a sign-in file in the app's
shared device folder, and a plain bypass-mode run touches no shared sign-in file there. After launch the runner waits a bounded time for the app's real sign-in-gate
node (`gate-root`) before the first recipe; `setup-root`, `home` or `sign-in` appearing first proves the run is already
past the gate and refuses at once. When the suite has no `sign_in` recipe, the runner itself then signs in as the
invented `$account_a` through the gate: the first mock code goes to `gpui-agent type --stdin` only, never to a recipe
parameter, command line, screenshot or log, and every mock `$code_N` value is redacted from the evidence files. Suites
with a `sign_in` recipe keep that recipe-owned boundary instead.

`--mock-state DIR` gives the loopback server a persistent state directory (absolute, scratch only). The server writes
its accounts, sessions, grants, registered devices and TIN claims there after every request and restores them on
startup, so a harness can restart the server or app and remain the same invented account. It does not make the app's
device directory persistent: the runner-owned relaunch op above keeps the same app scratch device and data inside one
run, and cleanup still removes that device directory at the end.

`--accounts mock` on the `android` target uses a device-side per-run folder under the host app's private
`test-data` folder, never a runner-machine path. The emulator reaches the loopback mock through `adb reverse`.
On a first install the folder and private `dev.env` cannot be written before the host exists; the launch hand-off
writes them as soon as the host is installed and before it relaunches the host with the agent settings. The seam's
marker and rooms-mode `app.info` proofs are then read through adb. The older single-room Android mock behavior is
not part of this mode. A plain fresh Android run still removes only the emulator's guarded test database.
A bypass-mode Android run first reads the host app's private `dev.env` and refuses one carrying stale mock settings,
because dev.env wins over the next launch's baked settings; its refusal includes the exact adb `rm -f` command,
quoted for PowerShell on Windows (the shell this page tells Windows users to paste into) and for a POSIX shell
elsewhere.

The mode refuses `--no-launch`, refuses when either account URL in the environment is not loopback (`127.0.0.1`,
`[::1]` or `localhost`), and refuses when port 3008 is already taken: the mock has no health or version route by
which another listener can be identified. The dry-run release and database guards are the same as any other run.
Recipes can use the runner-supplied `$account_a` and `$account_b` (both invented
`example.com` addresses) and `$code_1` through `$code_8` (`246810`, then counting up as the mock does). In mock mode
only, a `type` step may put exactly one of those runner-supplied `$code_N` fixtures into the sign-in gate's code box;
the literal code, any other placeholder or value, any other secret box, and every other input operation or mode stay
refused. The exception is pinned to the gpui-agent `type` schema (`op`, `id`, `target`, `text`, `key_delay_ms`, plus
the runner's own `needs`, `screenshot`, `line` and `words` metadata, and gpui-agent's `delivery` /
`expect_fingerprint`): any extra digit-carrying field is read as the secret it could carry. Whether a typed digit then lands in the real page is the sign-in page fix of #608, not part of this runner
change.

The rooms-mode proof replaces the old scratch-database proof in mock mode. Before launch the per-run folder must be
fresh: an existing folder, with or without a marker, is refused. A seam app atomically writes
`<device_dir>/.ebirforms-test-device.json` (a temporary file in the same folder, then a rename) as the first thing it
does, before the account gate locks even the info planes, and the marker must exist by the time the window's control
plane answers `hello`: `{"device_dir": "<plain absolute path>", "rooms": true, "pid": <pid>, "seam": 1}`. The path is
never Windows' extended `\\?\` or `\\?\UNC\` spelling, although the runner normalises those spellings before its own
comparisons. Because the build inside the launcher can take most of `--launch-timeout`, the runner waits for that
`hello` first and only then polls the marker about every 250 ms for up to 10 seconds. A partial marker, unreadable
JSON, or a transient operating-system read error is retried until that deadline and the last error is named; a marker
whose complete JSON says the wrong thing is refused at once. The marker must say `seam: 1` and `rooms: true`, its
canonical `device_dir` must be exactly the per-run folder, and `pid` must be a positive integer. The pid is not
required to be the launcher's pid (the launcher is a shell or PowerShell wrapper); on POSIX a dead pid is only
logged. A launcher that exits early is reported from the app's own launcher output, not as a marker timeout. No
marker in the bound is exactly: `this app build has no BIR_DEVICE_DIR seam: mock sign-in runs need an app with it
(see docs/proof/E2E.md)`.

With `BIR_DEVICE_DIR` set, single-room mode is off: `BIR_DATABASE_PATH` and `set_database_path_override` are ignored
for room choice, and the device and data directories are the named device folder. The runner still passes the
contained fallback `BIR_DATABASE_PATH` so a pre-seam app stays inside the per-run folder and fails the marker proof.
After the runner-owned sign-in or the sign-in recipes and before the first recipe that can write, the runner retries `app.info` for up to 30
seconds and refuses unless it reports rooms mode in the per-run folder and an existing open database whose
`database_path` is exactly `<device_dir>/rooms/<one non-empty room id>/bir_data.db` by path components. Any other
shape, including the fallback `<device_dir>/bir_data.db`, is refused as single-room. Mock mode therefore needs an app
built with the `BIR_DEVICE_DIR` seam; plain bypass mode is unchanged (single-room, `BIR_DATABASE_PATH`,
`"database": "test"`).

The account gate locks the data plane as well as the window: even `hello` is refused there. The runner-owned
first sign-in, or recipes marked `"sign_in": true` when a suite carries them, is the boundary that may run first
(they write account sign-in state, not the filing database).
Such a recipe is allow-listed: only `click`, `press`, `type`, `key`, `assert`, `wait_until` or `scroll`, and only on
`gate-*`, `sign-in-*`, or selected first-run setup ids. The ids that exist in `nsh/screens/auth/Setup.tsx` are
`setup-root`, `setup-card`, `setup-solo`, `setup-helpdesk`, `setup-pin-card`, `setup-admin-pin`, `setup-back`,
`setup-pin-submit`, `setup-key-card`, `setup-key`, `setup-key-done` and `setup-taxpayer`; there are no
`setup-solo-card` or `setup-helpdesk-card` ids. The containers `setup-root`, `setup-card`, `setup-pin-card`,
`setup-key-card` and `setup-taxpayer` may be targets only of `assert` and `wait_until`: they hold writing children,
and gpui-agent's `press <container> --within X,Y` or virtual delivery can hit one. `--within` and `--delivery` are
refused in every sign_in recipe. The non-writing leaf ids `setup-helpdesk`, `setup-admin-pin`, `setup-back` and
`setup-key` may be acted on. `setup-solo` is the one setup-writing control a sign-in recipe may click or press:
it names no secret, and a planted fixture taxpayer lets it finish first-run setup. `setup-pin-submit` writes
`setup_helpdesk`; `setup-key-done` crosses the post-setup boundary, so both stay outside sign_in. Settings' `setup-change-*` ids are outside
the first-run page and are refused too. A backslash, non-ASCII whitespace, or an assertion flag the runner does not
model for this boundary (`--screenshot`, `--value`, `--role` and the state flags) is refused rather than reparsed
differently from gpui-agent-recipe 0.5.0. A parameter is checked again after `resolve` binds its real node id. The rule is
allow-list based because the runner's op names and the app's stable ids are not recipe-chosen: a recipe can choose
`fp-queue`, but cannot make that filing node one of the allowed ids. In a plain run the `"database": "test"` proof
still happens before the first recipe, as before.

## The rule

- **Never fixed-coordinate taps, never OS keystroke injection, never burst typing for proof.** Every press goes
  through gpui-agent to an element the app's own tree names. Before it acts, the host proves with a native hit test
  that the element is on screen, enabled and not covered (the software keyboard included, from
  hexuria/nsh-gpui-agent#11). Typing goes through a recipe `type` step with `key_delay_ms`: one key at a time, at a
  person's pace (gpui-agent-cli 0.4.1, hexuria/gpui-agent#118).
- **A fault seen only under synthetic burst input, or only from a driver of your own, is not a finding.** Re-run it
  through `just e2e` before reporting it.
- **A new flow is a new recipe** in a suite (`agent-recipes/e2e/`), checked with `just e2e check <suite>`.

## What a run does

**Cancellation model.** The runner owns only the processes it started: the mock-account server, the app launcher, and
any emulator reverse it added. Ctrl+C, SIGTERM and SIGHUP (where the platform has them) are one boundary at the
runner: `finally` stops the app process group and the mock in reverse ownership order, closes the device-side app
and forwards, redacts and writes the evidence, and only then removes the mock run's per-run folder (or the plain
run's scratch database). A second Ctrl+C can interrupt that
`finally`: what remains is the per-run folder (with any room database, device database and pinned sign-in files), and
possibly the mock or app processes the first interrupt had not yet stopped. Verification boundary: `scripts/tests/test_e2e.py`
proves the SIGTERM/SIGHUP conversion and handler restoration in Python and the cleanup seams with fakes; it does not
prove OS signal delivery or process-group behavior inside every platform terminal, only the runner's ownership and
ordering once the signal or interrupt reaches Python.

On Windows a CI cancel can kill the runner before Python gets that boundary, and because Windows does not keep a
killable tree for grandchildren after their launcher exits, the app or mock can survive even when the launcher did not.
The mock-account process, the app, or the per-run folder can then be left behind. Recover with this command after
confirming the run is dead and using the process id from the run's own window or process list (never an image-name
kill, which could hit another mock). The command is PowerShell, the shell the Windows setup uses; a full adb path the
runner prints for a stale Android dev.env is quoted for this same shell and starts with PowerShell's call operator
`&` when it needs quotes:

```powershell
taskkill /PID <pid> /T /F
```

If an older or interrupted Android mock attempt left its own artifacts behind, remove exactly those too:

```powershell
adb -s <serial> shell run-as com.longbridge.nsh.host rm -f files/nsh/dev.goldcoders.bir/dev.env
adb -s <serial> reverse --remove tcp:3008
```

1. Checks the suite (below), and refuses to start if anything already listens on the agent's ports.
2. Starts the app with `just nsh-run-agent <target> <db>`. That is a debug build in dry-run mode
   (`EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1`, never `BIR_SFTP_LIVE`); a plain run adds
   `BIR_AUTH_BYPASS=1`, while `--accounts mock` sets it to `0`.
   - A plain run's database is new, under `~/BuwizNsh/agents/`; mock mode gives the app both its per-run rooms-mode
     device folder there and `BIR_DATABASE_PATH` inside it.
   - On Android, the emulator's guarded test database is removed first, so the run starts at first-run setup.
   - The token is `GPUI_AGENT_TOKEN` if set, else one made for the run. It is never printed, and the run log masks it.
3. Waits for the window's control plane (`GPUI_AGENT_ADDR`, default `127.0.0.1:17421`); the first build can take a
   long time and `--launch-timeout` is an hour by default. In mock mode the seam marker is expected by that `hello`,
   so the runner then gives it only the short bounded retry described above. A plain run also proves the data plane
   on the next port now; a mock run proves the open room database from `app.info` before the first recipe that can
   write, as above.

   A suite's `launch_env` is an allow-list of test-only variables, never a pass-through. `BIR_PRINT_SAVE_PATH` must
   be `$out/<name>.pdf`; the runner rewrites it to that file inside the run's evidence folder, where a macOS Save as
   PDF recipe can write without the system save panel (which is outside the semantic tree).
4. Runs each recipe with `gpui-agent recipe run`, in the variant for what the host reports:
   - **Variant.** `phone` when `hello.platform` is mobile (iPhone, iPad and Android tablets use the phone layout),
     otherwise `desktop`. A variant named after the target (`windows`, `linux`, `android`, ...) wins on that target
     when the suite has one. Linux needs its own: its window opens 420 px wide (although `nsh.json` asks 1440x900),
     so the app shows the narrow layout on a desktop host.
   - **Generated ids.** Ids the app generates (the TIN box, a schedule's table) are read from a snapshot before the
     recipe, or after a named step when the `resolve` spec carries `after`.
   - **Screenshots.** Steps marked `--screenshot` / `"screenshot": true` are saved in the recipe's folder.
5. Stops the app and writes, under `~/BuwizNsh/evidence/e2e/<target>-<time>/` (or `--out`):
   - `report.md` and `report.json`: per recipe, the result, the time, the failing step with its `.wants` line and
     error, the failure screenshot and the tree at the failure;
   - `run.log`: one line per action (time, verb, target, result, ms), for a proof README to include;
   - `app.log`: the app's own output;
   - one folder per recipe, with `receipt.json` (gpui-agent's receipt), the screenshots and, with `--record`, the
     recording. `--record` records only iOS and Android; a desktop video is the machine recorder's, not the runner's.

Results:
- `pass`;
- `fail`;
- `known gap`: failed where the suite already names a gap;
- `needs`: skipped until a gpui-agent release or a host build carries what it needs;
- `refused`: a send step without the safety conditions;
- `skipped`: no variant for this form factor;
- `skipped (needs --allow-send)`: a send recipe run without `--allow-send` (never a failure);
- `setup`: a generated id was not found, before the recipe or at its `after` step;
- `not run`: a required recipe before it failed.

The exit status is 0 only when every recipe passed or has one of the skipped results.

## Safety, in code (`scripts/e2e/runner.py`)

The checks read every word of a step (flag values included) and every string of a JSON step, split camelCase ids
(`fpQueue` is fp, queue), and run again on each id resolved from the tree, with the node's id, name and role.

- **Send steps.** A recipe that presses Queue, Send, Submit or File (or invokes a send) must be marked `"send": true`
  in its suite, or the suite does not run. It runs only with `--allow-send`, in the dry-run test environment
  (`EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, no `BIR_SFTP_LIVE`: the launch environment, or the runner's own with
  `--no-launch`), and only after the scratch proof for its mode: `"database": "test"` in a plain run, or the open
  room database inside the per-run folder in a mock run. Without `--allow-send` it is `skipped (needs
  --allow-send)`; with it, a missing safety condition is `refused`.
- **`--no-launch`** drives an app that is already running only when it answers `app.info` with `"database":
  "test"`; otherwise nothing runs.
- **Secret boxes.** No step types, sets, pastes or keys into a box that says password, PIN, passcode, secret,
  token, recovery, OTP or TOTP, also inside a word (`newpin`, `confirmPin`, `adminotp`, `newcode`), or a code box
  (`…-code-boxes`, `…-code-cells`, a node named "6-digit code", "Authenticator code" or "Verification code"), and no
  step presses the software keyboard's keys (`system-keyboard…`). Nested selectors (`{"target": {"id": …}}`) are
  read, and a resolved id is checked by its node's name and role wherever it appears in a selector. The one exception
  is the mock-account mode's exact runner-generated `$code_N` in a `type` step into exactly `gate-code-boxes`:
  invented loopback fixture data only, never a stored or typed secret. The store review
  account's fixed code never goes in a file.
- **Sign-in.** Every press, key or typing on a sign-in screen (`gate-*`, `auth-*`: Enter in the email box sends the
  code), and Continue, Verify or Resend there, only in a recipe marked `"sign_in": true`, in an app this run launched,
  against an account server on this machine. `assert` and `wait_until` there are fine.
- **The token** stays in the environment of the processes that need it, and is masked in `run.log`, the receipts,
  the failure trees and `app.log`.
- **Afterwards** the app is stopped, on the Simulator or emulator too (and the emulator's forwarded ports removed);
  then the plain run's scratch database is deleted or the mock run's whole per-run rooms folder is deleted. Shared
  default-location sign-in files are never deleted. The evidence folder stays.

## Per machine type

Every machine needs the setup script for its platform. That script installs `just` and `gpui-agent-cli` at the
version `Cargo.lock` pins. Each machine then runs one script from `scripts/e2e/machines/`. Each script checks the
tools, runs `just e2e check smoke`, then the smoke suite with `--allow-send` in the dry-run environment. That smoke
run is the default bypass mode: mock-only entries are reported `skipped` while the plain entries still run. A run is
refused before launch when the suite's own `accounts` excludes the mode, or when every entry selected after any
`--only` would be skipped for its accounts mode; a run that does launch fails when every proof entry was skipped.

| Machine | Script | Needs | Screenshots / recording |
| --- | --- | --- | --- |
| macOS (desktop) | `scripts/e2e/machines/macos.sh` | Xcode command line tools; Screen Recording granted to the app's host binary | gpui-agent window PNGs; record with the machine's own recorder |
| Linux (desktop) | `scripts/e2e/machines/linux.sh` | `scripts/setup-linux-nsh.sh`; a display, or `xvfb-run` (the script uses it when there is none) | gpui-agent has none on Linux (`screenshot_unavailable`); record with the machine's recorder |
| Windows (desktop) | `scripts/e2e/machines/windows.ps1` | `scripts/setup-windows.ps1`, PowerShell 7 | gpui-agent has none on Windows; record with the machine's recorder |
| macOS + iOS Simulator | `scripts/e2e/machines/ios.sh` | one booted Simulator (`xcrun simctl boot <udid>`) | Simulator PNGs; `--record`: `xcrun simctl io booted recordVideo`, one file per recipe |
| Linux + Android emulator | `scripts/e2e/machines/android.sh` | `scripts/setup-linux-nsh.sh` (the Android runtime at the NSH pin), exactly one online emulator, `ANDROID_HOME` | emulator PNGs; `--record`: `adb shell screenrecord`, one file per recipe (180 s at most each) |

gpui-agent records no video by design ([RECORDING.md](https://github.com/hexuria/gpui-agent/blob/main/docs/RECORDING.md)).
The only recordings are the platforms' own plain recorders above. The pictures-and-a-recording rule in
`orchestrator/ops/DEVIN.md` still applies to UI work.

## Suites

A suite is `agent-recipes/e2e/<name>.json`:

```json
{
 "v": 1,
 "params": {"tin": "12345678800000"},
 "recipes": [
  {"name": "sign-up", "desktop": "sign-up.wants", "linux": "sign-up-linux.wants", "phone": "sign-up-phone.json",
   "android": "sign-up-android.json",
   "resolve": {"tin_field": {"role": ["textbox", "textfield"], "name_regex": "^TIN, 9 digits", "before_first_use": true}}, "required": true},
  {"name": "money-boxes", "desktop": "money-boxes-paced.json", "phone": "money-boxes-paced-phone.json",
   "needs_cli": "0.4.1", "needs_feature": {"phone": "software_keyboard"},
   "fallback": {"phone": "money-boxes-phone.json", "file": "money-boxes.wants"}, "known_gap": {"macos": "gap 2: ..."}},
  {"name": "queue", "file": "queue.wants", "send": true}
 ]
}
```

**Suite keys.**
- `accounts`: one of `bypass`, `mock` or `test`, or a non-empty list of them. A run in any other mode is refused
  before launch; use it when the suite's shared state exists only in those modes. Entries can narrow this further,
  never widen it. There is no suite-level `needs_accounts`; use `accounts` for the suite and `needs_accounts` on an
  entry.
- `linux_window`: `"wide"` is the only accepted value. A Linux run then sizes its window to the app's configured
  desktop default (1440x900 in `nsh/nsh.json`) instead of the narrow 420x844 proof size; absent keeps the narrow size.

**Recipe file fields.**
- `file`: the same recipe everywhere.
- `phone` / `desktop`: one per form factor.
- `macos` / `linux` / `windows` / `ios` / `android`: one for that target, ahead of the form factor's.
- Paths are relative to the suite.
- Params come from the suite's `params`, the entry's `set` and its `resolve`; under `--accounts mock` the runner's
  sign-in fixtures win over same-named suite or entry values. Only those a file uses are passed.

**Resolving generated ids.** A `resolve` spec picks the first node of a snapshot that matches every field given:
`id`, `id_regex` (with `group`), `role` (one or a list), `name`, `name_regex`, `visible`.

A spec may add `"after": "<step id>"` when the node can exist only after the recipe has run for a while. JSON recipes
use their own step ids; a `.wants` recipe's steps are `s1`, `s2`, ... in file order. The runner writes the slice files
into the run's evidence folder (never the repository), runs the steps through that step, takes a fresh snapshot and
resolves, then runs the rest in the same app session. `.wants` slicing assumes one step per non-comment line, the same
shape gpui-agent parses; that is what maps a slice line number back to the original step id. The report and the merged
receipt are still one recipe with the original step ids. A node not found there is `setup` at that step, with the
screenshot and tree kept; the run's summary calls it `setup failure`, and the exit status is nonzero. A parameter used at or before its `after` step is refused by `just e2e check <suite>`.

A spec may say `"before_first_use": true` in place of `after`: the node is then looked up right before the first step
that uses the parameter, whatever that step's id is in the variant being run. Use it when one suite entry maps
several variants of a flow whose steps are numbered differently: the `.wants` sign-up first uses `$tin_field` at
`s4`, the JSON ones at `s6`, after two more steps that choose the start option, so one fixed `after` id is too
early in some of them. A spec that names both is refused.

A spec may instead name `"keybinding_chords": ["cmd-q", "ctrl-q"]`. The runner then reads the live window plane's
`keybindings` catalog and supplies the binding id whose chord matches, so a recipe fires the real menu or frame
binding without hard-coding gpui-agent's numeric keymap/menu id. A chord no live binding has is a setup failure.

The delete-row case: 2551Q's Schedule 1 is the collapsed part 4 (`fp-part-4-toggle`), and its Add row can be culled
until that part is expanded or scrolled to. `delete-row*.json` first opens its own fresh Q1 return, scrolls to and opens
that part without using `$table`, and only then clicks `$table-add`; the entry's spec is:

```json
{"id_regex": "^(fp-table-.+)-add$", "group": 1, "after": "s3"}
```

**Runner-owned relaunch.** A JSON recipe may contain `{"op": "relaunch"}`. This is not sent to gpui-agent: the
runner cuts the recipe there, finishes the part before it, stops the desktop app it launched, waits for both control
ports to close, starts the same scratch device and data directory again, waits for the window plane, and runs the next
part. Because the lock gate also closes `app.info`, mock mode proves the relaunched scratch device only after a later
step has unlocked or signed in. A terminal quit keybinding before the op is expected to close its control socket
without a reply; only that
terminal `connection closed` / `no_reply` is treated as the quit's delivery, and the successful relaunch is the proof.
The op needs a desktop app launched by this runner, may not be first, last or consecutive, and is validated offline by
checking the parts with gpui-agent after the runner-owned op is removed. `lock-quit-reopen-mock` is the canonical use;
run it with `--accounts mock --mock-state <absolute-scratch-dir>` so the loopback account server also has persistent
state.

**Requirements and fallbacks.**
- `needs_cli` / `needs_feature`: the installed gpui-agent-cli version, or one `hello.features` entry (a list means
  every entry is required). Either can be a map per target or form factor.
- `fallback`: the file to run while those are missing, or a map per form factor (`phone`, then `file`). Without one,
  the recipe is reported as `needs`.

**Scrolling to reach a target.**
- The plug scrolls a press's target clear of a cover that floats over it and retries (hexuria/nsh-gpui-agent#28). The
  step's result says `scrolled: n`, and the report records it per recipe.
- A step that scrolled FAILS unless the entry lists its id in `may_scroll`. A recipe written to fail when a layout moves
  its target under something must not pass by scrolling.
- `may_scroll`: step ids, or a map of them per target or form factor (`{"phone": ["s14"]}`, the money-boxes press
  under the form's floating section bar). Set it only where a floating cover is expected. `may_scroll_reason` is the
  suite-file note saying why that cover is expected and which later step proves the intended state.

**Labels.**
- `known_gap`: a failure there is reported as `known gap` with that text. It can be a map per target or form factor.
- `precondition`: said alongside a failure.

**Flow.**
- `required`: a failure stops the suite.
- `send`, `sign_in`: see Safety.
- `needs_accounts`: one of `bypass`, `mock` or `test`, or a non-empty list of them (`mock` here means the loopback
  mock sign-in); on another mode the entry is skipped with that note instead of run against the wrong session.
- `send_variants`: variant files to use only in an `--allow-send` run, in the same target/form-factor shape as the
  entry's variants. Use it when an earlier send rehearsal has already answered one-shot profile cards the no-send
  variant still has to answer. `send_needs_cli` is the CLI requirement of those after-send files alone, so an older
  client can still run the unpaced no-send variant.
- `accounts`: one of `bypass`, `mock` or `test`, or a non-empty list of them. The entry is skipped in every other
  mode; use it for a mock sign-in boundary that a bypass run cannot pass.
- `plane`: `"data"` for data-plane invokes.
- `timeout_s`: the recipe's time limit (900 s by default).
- `pause_s`: on a runner step, the seconds (1 to 120) the runner waits after it. It is for what the app asks the server only so
  often: a recipe's own `wait` is a readiness wait and does not pause.

**Mail.** `mock_mail_demo` on the suite names one of the invented mock accounts; the mock server then gives it made-up mail boxes and
letters with the same ids in every run (`--mail-demo`, which switches Mail on too). The runner step `mock-tin-mail` with `off` takes Mail
away again while the app runs. `mail.json` is the canonical use.

`just e2e check <suite>` checks a suite with no app:
- every file exists and parses;
- every param it uses is supplied, and every placeholder a JSON recipe uses is declared in that recipe's own
  `params` (gpui-agent-cli 0.5.0 refuses it otherwise);
- the offline check judges the secret-entry and production-account rules per entry, not suite-wide: the runner's
  mock fixtures and narrow secret-entry exceptions apply only where a meaningful forcing suite-level mock marker
  (`accounts`, `plant`, `mock_relay`, `runner_mock_relay` or `mock_counts`) covers the suite, or where the entry's own
  `accounts` / `needs_accounts` leaves mock as its only mode. `mock_seed_tins`, `mock_mail_demo`, `mock_approve_added_tins` and
  `runner_mock_relay_failure` do not force mock and never relax a plain entry. An entry restricted to test, or to
  mock plus test, is judged by the production-account gate-email rule; an unmarked entry is judged by the stricter
  test rule. In an explicit `--accounts mock` or `--accounts test` check, a valid suite-level `accounts` that
  excludes the mode is one note line instead of per-entry failures (the mode cannot run the suite, so there is
  nothing to prove; the default bypass check stays the audit), and entries that mode would skip are skipped
  after their files parse; the default bypass check remains a cross-mode audit so mock-only boundaries are still
  validated;
- a param resolved `after` a step is not used at or before that step;
- in a JSON recipe, the cut after that step does not separate a step from a step it `needs`;
- send steps are marked;
- a `wait` used as a settle prints a warning, never a failure: one summary line by default and per-file lines
  with `-v`. The warning covers a settle/pause/fade id, a positional `.wants` duration the op ignores, a wait with
  its own screenshot, a following action/assertion/capture, use as a `needs` ordering barrier, or the same chain
  across the suite's next entry. `timeout_ms` is wait's own readiness limit and is not by itself a settle. Checking
  one suite scans only the files that suite names; `check all` scans every `.json` / `.wants` recipe file under
  `agent-recipes`;
- no secret box is typed into (apart from the one mock-fixture exception above);
- `key_delay_ms` appears only on `type`, and only in entries with `needs_cli` or `send_needs_cli`;
- a step whose op needs a `hello.features` entry is not in the variant a target would run when the pinned plug does
  not list that feature there (the desktop list and the iOS/Android lists differ), unless the entry's own
  `needs_feature` sends that host to a fallback or `needs` first. These static lists are only the no-app check: a run
  checks the live window's `hello.features`, so a host can use features it actually lists and is refused before any
  recipe starts when it does not;
- then `gpui-agent recipe validate` on each file the installed client can read.

## The store screenshot suites

The Microsoft Store walk is `agent-recipes/e2e/store-shots.json`; `just store-shots` runs it on Windows with the mock
account server. The App Store walk is `agent-recipes/e2e/store-shots-apple.json`; `just store-shots-apple` runs it on iOS
with the mock account server, then writes opaque 8-bit RGB listing PNGs to `<evidence>/apple-store` and validates them
(on macOS the same wrapper validates the Mac sizes). iOS captures the portrait screens plus one landscape home shot.
The two suites share invented seeded data but are separate files so one store's capture steps cannot displace the other's.

## The smoke suite (`agent-recipes/e2e/smoke.json`)

On a fresh database, in this order (the three recipes that open sheets run last: on a phone a sheet that cannot be
closed swallows every later press). The `queue` and `queue-send` recipes need a fresh database. Files are relative to
`agent-recipes/e2e/`; "desktop" is macOS and Windows unless a Windows file is named.

| # | Recipe | What it proves | Desktop | Linux (narrow) | iOS / Android |
| --- | --- | --- | --- | --- | --- |
| 1 | `setup-start` | first-run setup opens; "Just me" | `setup-start.wants` | same | same |
| 2 | `sign-up` | the first taxpayer: TIN, name, address, the ZIP and RDO pickers | `sign-up.wants` | `sign-up-linux.wants` | `sign-up-phone.json` / `sign-up-android.json` (no pickers: gap 1) |
| 3 | `tax-year` | the year and 2551Q in Edit forms (New return is refused without them) | `tax-year.wants` | `tax-year-narrow.wants` | `tax-year.wants` / `tax-year-narrow.wants`; Android `tax-year-android.json` |
| 4 | `navigate` | every screen | `../ui/ui-navigate-app.wants` | `navigate-phone.wants` | `navigate-phone.wants` |
| 5 | `open-2551q` | New return > 2551Q | `open-2551q.wants`; Windows `open-2551q-windows.wants` (also the facts 2551Q validates) | `open-2551q-phone.wants` | `open-2551q-phone.wants` |
| 6 | `money-boxes` | Amended Yes, Item 16 typed and read back; Item 15 typed, read back, formatted when left, unchanged when focused again; Amended No | `money-boxes-paced.json`, fallback `money-boxes.wants` | `money-boxes-phone.json` | Android `money-boxes-paced-phone.json`; iOS falls back to `money-boxes-phone.json` because the host does not list `system.keyboard_hide` |
| 7 | `delete-row` | in its own fresh Q1 return, a schedule row added, filled and deleted | `delete-row-desktop.json` | `delete-row.json` | `delete-row.json` |
| 8 | `queue` | a fresh Q2 return validated; Queue visible but not pressed | `queue-desktop.json`; Windows `queue-windows.wants` | `queue-linux.json` | `queue-phone.json`; Android `queue-android.json` |
| 9 | `queue-send` | a fresh Q3 return validated, then the explicit dry-run Queue/Continue rehearsal | `queue-send-desktop.json`; Windows `queue-send-windows.wants` | `queue-send-linux.json` | `queue-send-phone.json`; Android `queue-send-android.json` |
| 10 | `birth-date` | the birth date, typed in the date box / the date sheet, read back, saved | `birth-date.wants` | `birth-date-phone.json` | `birth-date-phone.json` |
| 11 | `sign-out` | sign out of the mock Buwiz account; the account gate inside the lock-screen shell | `sign-out-mock-desktop.wants` | `sign-out-mock-phone.wants` | `sign-out-mock-phone.wants` |

Why the recipes look as they do (each from a machine's run on the real app, `proof/e2e-fixes-*/README.md`):
- After Create the app is on the taxpayer's own page (Forms tab, Add year band open), not Home. Home tiles are
  `home-tp-<9-digit TIN root>` (`$tin_root`) and are not pressable, so the narrow recipes reach the taxpayer through
  the header's Search (`nb-search`; the narrow palette searches tax profiles only, never forms).
- A fresh taxpayer has no tax year: `tax-year` adds one and ticks 2551Q. On Android the year picker is a sheet, so the
  narrow file takes the year the band offers.
- The form is an accordion on every platform: Items 15 and 16 are not in the tree until Part II
  (`fp-part-2-toggle`) is expanded; the JSON money-box recipes scroll `form-scroll` first (the floating pill can cover
  a toggle). The money boxes type the amounts as written (`500.25`): since #403 a money box keeps its text while
  focused and formats only on leaving, so the box reads `$amount` while focused and `$amount_shown` after it. They do
  not promise to leave Items 15 and 16 at zero; the queue recipes never reuse that return.
- Each queue rehearsal opens its own fresh return, where Item 15 (creditable percentage tax withheld) starts empty
  and is required: every queue and queue-send variant opens Part II and sets Item 15 to `0` before Check, or Check
  leaves "1 item needs attention" and the recipe stops at its `fp-pill-count` wait.
- On the macOS strict adapter a bare `type` does not move focus out of the segmented TIN control: the desktop
  recipes click a box before typing into it (sign-up's name, the birth date, delete-row's amount).
- 2551Q's Schedule 1 pre-holds row 1, and Delete row is disabled on an empty row: delete-row fills the new row's
  amount, deletes it and checks the row-2 line is gone (`$table-none` never shows).
- Buwiz account sign-out is Settings › Account (`settings-account-sign-out`) and ends at the account gate inside the lock-screen shell; it is not the local admin `nb-menu-logout` path.
- On Android every press inside a bottom sheet is refused (gap 1), so Android's sign-up leaves the ZIP and RDO empty
  (valid) instead of failing the required recipe; iOS and every desktop keep the pickers. Linux's window is narrow
  enough to need the phone layout, but its desktop host has no system keyboard actions, so the Linux queue recipes share
  the phone layout without mobile system actions.
- The phone queue recipes do not use `system.keyboard_hide` where the host does not offer it (iOS): their scroll
  positions keep the next control visible, and the first press outside a text box ends the text edit the way a person
  does. Android lists that action, so the Android variants keep the two hide steps.

## Results on the real apps (2026-11-27, gpui-agent-cli 0.4.1)

Each machine ran the suite on its own branch (`try/e2e-fixes-apple` 18d4a188, `try/e2e-fixes-windows` c8ce9008,
`try/e2e-fixes-linux-android` 53e241c5, all on main 6bd529d0), before the three were merged into this suite and
before #403. The merged suite has not been run as a whole. Evidence: `proof/e2e-fixes-apple/{ios,macos}/final/`,
`proof/e2e-fixes-windows/`, `proof/e2e-fixes-linux-android/{android,linux}-final/`.

| Recipe | Windows | macOS | iOS Simulator | Android emulator | Linux (420 px) |
| --- | --- | --- | --- | --- | --- |
| setup-start | pass | pass | pass | pass | pass |
| sign-up | pass | pass | pass | pass (no pickers) | pass |
| tax-year | (in open-2551q) | pass | pass | (in open-2551q) | (in open-2551q) |
| navigate | pass | pass | pass | pass | pass |
| open-2551q | pass | pass | pass | pass | pass |
| money-boxes | pass (paced) | known gap: s6 `500.25` read `0.25` | known gap: s7 read `520.01` | fail: s2 `target_gone` txt16 (Part II not expanded) | fail: same |
| queue | fail: s9 `fp-cancel-queue` (does not validate) | fail: s2 `queue-continue` | fail: s2 | fail: s2 | fail: s2 |
| delete-row | setup: no `fp-table-*-add` (known gap marked for Windows) | setup | setup | setup | setup |
| birth-date | pass | pass | known gap: s1 (cascade: not on the taxpayer page) | known gap: s14 sheet Done refused offscreen | fail: s14 the same (now marked gap 1 for Linux) |
| sign-out | known gap: Log out needs an admin PIN | fail: s4 no `locked-screen` | known gap: s2 `nb-menu-profile` (id fixed since) | known gap: s1 occluded by the date sheet | fail: s1 the same (now marked gap 1 for Linux) |


## Before and after a change: the tour

The tour suite (`agent-recipes/e2e/tour.json`) walks every main screen once and takes a picture at
each, so "did any screen move?" is one command on any platform:

```sh
just e2e check tour     # validates the recipes offline; nothing is built or started
just e2e macos tour     # or ios / windows / linux / android: builds, runs, screenshots
```

Pictures land one folder per recipe under the run's evidence directory. Run it at the change's
base and again at its head (same window size, same display scale). The runner reads the suite from
the checkout it runs in, so a base older than the tour needs the tour copied into that baseline
worktree (never committed there), together with the runner version that understands it:

```sh
git worktree add ../buwiz-base <base-commit>
git worktree add ../buwiz-head <head-commit>
cp -R ../buwiz-head/agent-recipes/e2e/. ../buwiz-base/agent-recipes/e2e/
cp -R ../buwiz-head/scripts/e2e/. ../buwiz-base/scripts/e2e/
(cd ../buwiz-base && just e2e macos tour --out ~/BuwizNsh/evidence/tour-before)
(cd ../buwiz-head && just e2e macos tour --out ~/BuwizNsh/evidence/tour-after)
```



A capture whose recipe or receipt declares its window size is checked against that logical content size. PNG pixels
must be the logical size at scale 1, 1.25, 1.5, 1.75, 2, 2.25, 2.5 or 3 (Retina and Windows DPI captures), allowing
the host's whole-pixel rounding of a fractional product by at most half a pixel per dimension; OS window chrome is
never part of the expectation. The receipt viewport result measures the capture scale, so a
wrongly sized viewport cannot masquerade as the declared viewport merely because its pixels match at another scale;
preset, fractional and `$param` viewport sizes are covered. `.wants` has no viewport spelling in gpui-agent 0.5.0, so
its ordinary captures have no declared logical window size and are not size-checked, although a missing or unreadable
capture still warns; a `.wants` capture whose target is `print-window` is still checked against print size. Any capture
whose target is `print-window`, whether an explicit `screenshot` or a flagged `wait_until`, uses the suite's declared
test print-preview size. `--no-launch` never trusts a suite launch environment's print size. Android capture sizes are
not checked: their device pixels include device chrome/scale outside this logical-window contract. Their presence and
PNG readability are still checked. A mismatch, missing capture or unreadable PNG is a runner warning recorded in
`report.json`; it becomes a hard failure only when compare proof mode declares that pair or its recipe folder.

Then compare the two run folders:

```sh
uv run -q --no-project --with 'pillow>=11.1' python scripts/e2e/compare_shots.py <before-run> <after-run> --out compare-out
```

The table has one line per pair the two runs share: the screen, `identical` or `differs`, the
number of differing pixels and the bounding box of the difference; `SIZE-DIFF` means the window or
scale changed between the runs and the pair says nothing. Differing pairs get a side-by-side
picture in the out folder (before left, after right, red divider) plus a `compare.json`.
`--mask-top N` / `--mask-bottom N` drop the topmost or bottommost N pixel rows first (the status bar carries the clock, the bottom strip carries toasts). The tool exits 1 when any pair differs (`--allow-diff` for the old behaviour) and refuses an `--out` inside either input folder. With `--proof PAIR...`, visual differences are allowed as proof of the change, but only the declared run-relative pair files or recipe folders are audited: a pixel-identical before/after pair fails and both files are named, as does a declared capture missing from either run, an unreadable declared capture, a declared pair whose pixel sizes differ, or a runner capture warning on that pair. A pathless missing-capture warning is folder-scoped: it fails when its recipe folder is declared, not when only one pair file inside that folder is declared. A missing or unreadable `report.json` fails proof mode; older committed proof folders may keep it one level up. Exact legacy proof exemptions live in `scripts/e2e/grandfathered-proofs.json`; those print `grandfathered: <reason>` and pass, while everything not listed follows the strict rule. Pictures outside the declaration, including pictures present in only one run, do not fail proof mode.

**Noise, not layout**: toasts fading in or out, the text caret blinking, and paced typing caught
mid-flight differ between two runs of the *same* state — before blaming the change, compare two
runs of one state against each other; whatever moves there is noise. The noise actually measured on two same-state macOS runs: a toast in the bottom strip
(~10k pixels while it fades), the text caret and a virtualised list's edge in a picker sheet
(~0.5-5k), and the scrollbar's few-pixel strip at the right edge (~2k in an 8-pixel-wide band). What is never noise: a control's position,
a grid's columns, pinned titles, the empty space after a scroller's last row.

Two platform facts: on macOS the print preview is a **separate native window** the driver cannot
capture — print shots show the main window with the preview-open toast, so the preview itself is
compared by hand on that platform. On Linux the window opens 420 px wide, so the app shows the
narrow layout: the Linux variants are the narrow (phone-shape) ones where the screen differs,
as in the smoke suite.

The recipes bake in the lessons of the machines that wrote them: scroll in increments (a big
scroll times the host out); the schedule drawer stays mounted when closed, so wait on a field
inside it going away, never on the drawer; the floating pager covers the table's add button after
a row lands, so scroll before adding the next; a virtualised list unmounts its options after
scrolling, so never click an option to close a sheet.

## iOS native print proof

`agent-recipes/e2e/ios-native-print-suite.json` is the iOS print/PDF output lane. It runs only in the
macOS-hosted iOS Simulator (`just e2e ios ios-native-print-suite --accounts mock`): the runner builds the agent
app, boots the Simulator, opens one real form, presses `fp-print`, waits for `print-native-preview`, then opens the
committed real-path print-input fixtures `1701Q-2025Q2`, `1702RT-122025-more` and `0619E-062025` through
`test.open_print_state`.

The cross-platform proof emitter is `cargo run -p bir-app-api --locked --bin native_print_proof --
crates/bir-app-api/tests/v2-print-input <output-dir>`. It writes final native PDFs for the independent real-path
print-input corpus and a manifest of their hashes, sizes and page geometry. On a proof machine each output is compared
with the matching oracle PDF through `cargo run -p bir-pdf-compare -- <oracle.pdf> <native.pdf>` at the unchanged
150 dpi / over16 / mean-diff gate.

The semantic tree cannot enter UIKit's print sheet. The proof boundary is therefore explicit: `print-native-preview`
means UIKit accepted and presented the sheet; `test.assert_native_print_handoff` recomputes the final validated
native PDF from the same immutable `PrintState` and compares it byte-for-byte with the private PDF file whose URL is
the sheet's `printingItem`, and passes only while that preview's own sheet is up; `test.cancel_print_panel` dismisses
the sheet. The print preview's system Share /
Save-to-Files action shares that same PDF item. The fidelity oracle remains the independent real-path v2 PDF corpus;
these recipes prove the platform handoff, not a second rendering oracle.

One sheet is up at a time, and the sheet asks the printer for A4 (`printInteractionController:choosePaper:`); an iPad
shows it as a popover. The `ios-native-print-double-present-*` recipes open a second preview over a shown sheet and a
third and fourth back to back, and check that only the newest preview's sheet is up. The `ios-native-print-taxpayer-switch-*`
recipes switch the taxpayer while a sheet is up (the host's `closeAll`, the same path a lock and a sign-out take) and the
`ios-native-print-route-leave-*` recipes leave the return for Home while the real Print sheet is up; both check that the
sheet is down at once. Run the suite once on an iPhone Simulator and once on an iPad Simulator.

On iOS the `test.*`, `profile.*`, `form.*` and `nav.*` invokes are answered by the data plane only, and waits, presses and
screenshots by the window plane only, so each recipe of this suite uses one plane: the suite alternates window recipes
and `"plane": "data"` recipes. In a test environment the app shows `print-native-preview` while a phone's sheet is up,
and beside it `print-native-preview-<key>`, the key of the preview whose sheet it is; a window recipe waits for the
keyed marker, so it cannot pass on an older preview's sheet.

## Gaps to fix in gpui-agent, the plug and the app

In gpui-agent and the plug (nsh-gpui-agent):
- **Gap 1, sheets** (hexuria/nsh-gpui-agent#13): a sheet's nodes report `visible: false` or a zero-height container
  though painted, so every press inside one is refused as offscreen: the date sheet (Linux, Android, iOS), the row
  drawer (Windows), Android's picker sheets. `set_value` into a sheet's box lands. Modal dialogs hit-test fine.
- **Scrolling** (hexuria/gpui-agent#121): `.wants` has no scroll verb (JSON recipes have `op: scroll`), and the tree
  culls nodes outside the viewport with no "scroll until it exists" step. The runner can now resolve after a recipe
  step; delete-row uses that: it opens a fresh return, scrolls to Schedule 1 and resolves `$table` only after step s3.
- **macOS focus** (hexuria/nsh-gpui-agent#14): bare `type` does not move focus out of the segmented TIN control;
  focus flags read false everywhere; every step reports `delivered_unverified`, landed or not.
- **Money boxes under injected text** (hexuria/nsh-gpui-agent#15): paced `500.25` lands as `0.25` on macOS and as
  scrambled digits on iOS; the same recipe passed on Windows. The iOS fallback `money-boxes-phone.json` is itself a
  known gap on iPhone: the merged iOS run recorded `expected "500.25", got Some(".52005")`
  ([proof/e2e-merged-apple/ios/report.json](../../proof/e2e-merged-apple/ios/report.json#L64-L73)). Re-run on main
  (#403) before acting.
- **The software keyboard in the tree** (hexuria/nsh-gpui-agent#11): Android lists `system.keyboard_hide`, so
  `money-boxes-paced-phone.json` hides the keyboard before scrolling back. iOS does not list that action, so the smoke
  entry falls back to `money-boxes-phone.json` there; neither phone recipe waits for a software-keyboard node.

In the app and this repo:
- **queue** (#451): needs a taxpayer whose profile validates for 2551Q (business start date, income-tax election, Part I
  answers, schedule amounts). Windows sets the facts in `open-2551q-windows.wants` and `queue-windows.wants`; carry
  them to the other desktops once proven there.
- **The Linux window opens 420 px wide** although `nsh.json` asks 1440x900, so the Linux desktop runs the narrow layout.

Seen only under injected input, not chased: on Linux, machine-speed typed digits came out of order in the TIN cells
(`12345678800000` read `124-567-880`). The Linux sign-up fills its boxes with `set_value`; no app finding is made of it.

Also known:
- **A person's pace** needs gpui-agent-cli 0.4.1 (`key_delay_ms`, hexuria/gpui-agent#118). On 0.4.0 the money boxes
  run their unpaced fallback, and the report says so. `just e2e check` with an older client (0.1.0) also refuses
  `sign-up-phone.json`'s `scroll` steps.
- **The agent door refuses while the app is locked**, by design. Recipes that need the data plane run before Log out.
