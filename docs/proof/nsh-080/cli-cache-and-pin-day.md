# NSH CLI cache and the mechanical pin-day list

This is a dry list only. Nothing in this file is the 0.8.0 move itself.

## CLI cache keys

The installed CLI is the whole `~/BuwizNsh/tools` tree, not only the `nsh` executable. These cache keys already contain the kit commit through `nsh/kit-pins.toml`; on pin day the value changes automatically and no runner can restore the old binary under the new key:

| workflow | exact key expression |
|---|---|
| `.github/workflows/nsh.yml` macOS, Linux and Windows NSH jobs | `nsh-cli-${{ runner.os }}-${{ runner.arch }}-${{ steps.kit-pins.outputs.kit_ref }}` |
| `.github/workflows/ci.yml` `nsh-check` | `nsh-cli-${{ runner.os }}-${{ runner.arch }}-${{ steps.pin.outputs.kit_ref }}` |
| `.github/workflows/release-linux.yml` | `nsh-cli-${{ runner.os }}-${{ runner.arch }}-${{ steps.kit-pins.outputs.kit_ref }}` |
| `.github/workflows/release-macos.yml` build job | `nsh-cli-${{ runner.os }}-${{ runner.arch }}-${{ steps.nsh-pin.outputs.kit_ref }}` |
| `.github/workflows/release-windows.yml` | `nsh-cli-${{ runner.os }}-${{ runner.arch }}-${{ steps.pin.outputs.kit_ref }}` |

The update-manifest publication steps in `.github/workflows/release.yml` and `.github/workflows/release-macos.yml` install `.ci-nsh/crates/nsh-cli` directly and have no CLI cache key. Cargo/rust dependency caches are separate from the installed CLI and must not be used as proof of the CLI line.

Guard: `just nsh-check` now first runs `python scripts/check_nsh_cli_pin.py`. The check prints `nsh --version` and fails unless the commit in parentheses is a prefix of `kit_ref` in `nsh/kit-pins.toml`. It therefore catches a stale or wrong CLI even when a cache restore or a developer machine put the wrong binary on `PATH`.

## Values the pin pull request changes on the day

Only the canonical file's three values change:

```toml
kit_repository = "hexuria/nsh"      # stays
kit_branch = "line/0.8.0"           # was buwiz-next
kit_version = "0.8.0"               # was 0.6.1
kit_ref = "<final line/0.8.0 sha>"  # was c47f05efb2aa2f3f8e6028400a51a060d24e16a6
plug_repository = "hexuria/nsh-gpui-agent"  # stays unless the plug move says otherwise
plug_ref = "365adda2ecfefc9e1c4b8f78be0770274d9798e6"  # unchanged by this move
gpui_agent_version = "0.5.0"        # unchanged by this move
```

The user's “three values” are `kit_branch`, `kit_version`, and `kit_ref`. `plug_ref` and `gpui_agent_version` are deliberately not part of the kit move.

## `[patch."https://github.com/hexuria/nsh"]` entries that stay

The section in `nsh/Cargo.toml` stays while the gpui-agent plug still pins the fork branch, because without it Cargo would build a second copy of the kit from Git. Keep exactly these fourteen entries, updated only if upstream 0.8.0 renames or adds crates in the same namespace:

- `nsh-core`
- `nsh-dev`
- `nsh-testing`
- `nsh-base`
- `nsh-cli`
- `nsh-ios-host`
- `nsh-linux-host`
- `nsh-macos-host`
- `nsh-windows-host`
- `nsh-platform-android`
- `nsh-platform-ios`
- `nsh-platform-linux`
- `nsh-platform-macos`
- `nsh-platform-windows`

The path targets (`../../nsh/crates/...`) remain correct because the sibling checkout still follows the canonical pin. If `line/0.8.0` adds a crate the plug also depends on, add that crate to this list in the pin pull request; do not remove the existing entries merely because the line changes.

## Linux global menu call sites moving to a module import

The 0.8.0 move replaces the direct `nsh/desktop` global-menu API with the module import after the fork patches are final. The call sites to change are:

- `nsh/shell/chrome.ts:26` — `platform.os === "linux" && Menu.inGlobalMenu()` feeds `chromeLayout(...)`;
- `nsh/shell/chrome_layout.ts:23` — documentation/type comment names `nsh/desktop Menu.inGlobalMenu()`;
- `nsh/shell/desktop/actions.ts:45` — comment names `nsh/desktop Tray.available()`;
- `nsh/shell/desktop/actions.ts:48` — executable `return Tray.available()`;
- `nsh/shell/desktop/README.md:12` and `:28` — documentation names `Tray.available()`;
- `nsh/shell/desktop/README.md:22` — documentation names `Menu.inGlobalMenu()`;
- `nsh/AGENTS.md:198` — agent-facing design note names `Menu.inGlobalMenu()`.

The executable code sites are two (`chrome.ts` and `actions.ts`); the rest are comments/docs that must move in the same pull request so tests and handover notes describe the module API rather than the retired direct API. The exact import name and dependency entry are intentionally blank here because the two `line/0.8.0` patches are not final.

## Other pin-day edits implied by this prep

- update every prose reference that still says `0.6.1`, `buwiz-next`, or the old commit to read `nsh/kit-pins.toml` or the new values;
- update `nsh.json` with the final `nsh` version requirement and, if the menu module is an nshm, the exact `dependencies` object;
- refresh lockfiles/build outputs through the normal pin pull request proof, not by hand in this prep branch.
