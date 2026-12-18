# macOS and iOS print: e2e handover

Notes for whoever picks up the native print work (`html-removal/macos-print-fixes`) and the Apple e2e runs. Each point was found running the suites on a Mac (Apple silicon) in December 2026.

## Current results (branch `html-removal/macos-print-fixes`)

| Commit | Suite | Result |
|---|---|---|
| d43d320c | `print-apple` | 6 of 6 macOS recipes pass (`print-ios-sheet` is skipped on desktop) |
| 8e348d3e | `print-apple-native` | 21 of 21 pass: open, print, panel, pages, save, and a byte-exact PDF check for 1701Q, 1702-RT and 0619-E |
| d1f5d890 | `print-mac-guards` (`--accounts mock`) | 7 of 8 pass; `print-mac-panel-absent-after-lock` was refused while locked (see below) |
| 8d5db42c | `print-mac-guards` | Not run yet. This commit asserts from the window plane while locked, unlocks with the mock owner PIN, then runs the data-plane assert. |

Clippy for the `nsh` lib (`--target aarch64-apple-darwin`) is clean from 8e348d3e, with and without `--features agent,test-support`.

Run it as `just e2e macos <suite> --out <dir>`, with `--db <file>` for bypass suites or `--accounts mock --device-root <dir>` for mock suites, and with `NSH_TOOLS` and `CARGO_TARGET_DIR` set to folders of the checkout's own. Keep app windows on an empty AeroSpace workspace.

## Things that cost time

### `bir-test.schema.json` must be regenerated
The runner validates each recipe against `agent-recipes/bir-test.schema.json`, which must equal `bir.schema.json` plus `device.fresh`. When a branch adds invokes (the five print invokes) but not the regenerated test schema, every recipe that uses them is refused before it runs. The report then shows "no receipt" in a few milliseconds and hides the runner's stderr. Regenerate the test schema and commit it with the invokes.

### gpui-agent CLI 0.5.0, not an older global one
`scripts/impeccable.pin` pins gpui-agent-cli 0.5.0. Older global installs (`~/.cargo/bin/gpui-agent`) lack `scroll` and `scroll_until`, and the `pages-*` recipes fail on them. Install the pin into a folder of its own by sourcing `scripts/lib/prebuilt.sh` with `CARGO_INSTALL_ROOT` set (the install is hash-checked), and put that `bin` first on `PATH`.

### `--device-root` for mock and bypass runs
From d1f5d890, `scripts/e2e/runner.py` takes `--device-root DIR` (or `E2E_AGENTS_DIR`; the flag wins). It sets the root for the bypass scratch database, the per-run device folder of `--accounts mock|test`, and the default `--out`. Without it these default under `~/BuwizNsh`. `--accounts mock` refuses `--db` and refuses `BIR_AUTH_BYPASS=1`, and sets it to `0` itself. Leave it unset for mock runs and keep `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1` and `BUWIZ_NO_KEYCHAIN=1`.

### Data-plane invokes are refused while the app is locked
After Cmd+L the account gate answers every data-plane `test.*` invoke with "Sign in to Buwiz before using Buwiz Forms." A recipe that checks state after a lock must assert from the window plane, or unlock first (8d5db42c does both). Cmd+L only locks when there is an account room with an owner PIN (`lockOwnerNow` in `nsh/shell/app.ts`), so a bypass-mode suite cannot test the lock at all. That is why `print-mac-guards` now needs `--accounts mock` and starts with `sign-in-mock-fresh`.

### macOS fixes already on the branch
- 315dde86: `nsh/src/print.rs` compiles on macOS. The `snapshot_with_request` tuple, the `SaveDialog` field, and the save path's return.
- 9cba18fa: the Save-as-PDF job folder comes from `artifact_dir(&print_work_dir(), &artifact_stem(&form))`, so its name starts with `job-`, as `mark_print_job_folder` (`crates/bir-core/src/platform/mod.rs`) requires.
- d43d320c and 8e348d3e (spin-win-2): the paper-size order, UTType save filters, no more `panelShown` polling, and Print disabled while the panel is up.

## Store packaging: `DEVELOPER_MODE` reaches the Mac App Store Info.plist
`just app` sources `.env` with `set -a`. When `.env` sets `DEVELOPER_MODE=true`, `_package-mac-appstore` writes `LSEnvironment:DEVELOPER_MODE=true` into the store app's Info.plist. That turns on debug-level logging (`developer_mode_enabled` in `crates/bir-core/src/logging.rs`) in a store binary. Unsetting it is not enough: the justfile has `set dotenv-load := true`, so `just` reloads `.env` for every recipe. It does not override a variable that is already set, though, so export `DEVELOPER_MODE=false` (and `DEV_MODE=false`) before `just app` or `just _package-mac-appstore`. Rerunning the packaging step after a finished build takes about a minute, because the binary comes from the cache. Before uploading, check that `PlistBuddy -c 'Print :LSEnvironment' <app>/Contents/Info.plist` reports that the entry does not exist. (union-next carries a justfile fix; v1.0.2 does not.)

Two other store-build details:
- `APP_STORE_P8_PATH` may be relative to the checkout (`.keys/...`), so a fresh worktree needs that file too, as well as `.env`.
- The recipe refuses to build unless the `nsh` tool and `../nsh` are at `kit_ref` from `nsh/kit-pins.toml`, and the cargo is the toolchain's own (`rustup which cargo`), not the cargo fork.

## Partial clones with missing objects
A `blob:none` partial clone with a stale commit-graph or a broken ref (one that names a missing commit) makes `git checkout` and `git status` fail, or fetch blobs one at a time. What works:

- Run git as `GIT_NO_LAZY_FETCH=1 git -c core.commitGraph=false ... </dev/null`, so nothing blocks on a lazy fetch or a prompt.
- Fetch the blobs a switch needs in one batch:
  ```sh
  git rev-list --objects --missing=print NEW ^OLD | grep '^?' | cut -c2- \
    | git -c fetch.negotiationAlgorithm=noop fetch origin --no-tags --no-write-fetch-head \
        --recurse-submodules=no --filter=blob:none --stdin
  ```
- Switch a detached worktree without `checkout`:
  ```sh
  git update-index -q --refresh; git read-tree -m -u HEAD NEW; git update-ref --no-deref HEAD NEW
  ```
  (If the index is stale, run `git read-tree HEAD` first.)
- Create a worktree with `git worktree add --detach --no-checkout DIR COMMIT`, then `git read-tree -u --reset HEAD` inside it.
- Commit without touching the shared index: use a temporary `GIT_INDEX_FILE`, `read-tree` the parent, `hash-object -w` and `update-index --cacheinfo` the changed files, `write-tree --missing-ok`, `commit-tree`, then push `SHA:refs/heads/<branch>` with `--no-verify`.
- In zsh, write `${var}` before a colon (`"${sha}:refs/heads/x"`), because `$var:r` is read as a modifier.
