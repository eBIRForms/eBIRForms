# `nsh.json` against upstream NSH 0.8.0

Read against `github.com/longbridge/nsh` tag `v0.8.0` (`9a8afffa70042b74600217e0862ae7e364635e61`): `crates/nsh-cli/src/package.rs` (`AppConfig`, `AndroidConfig`, `parse_config`) and `crates/nsh-core/src/desktop/window.rs`.

## Rule for unknown or invalid keys

Upstream 0.8.0 does not refuse a config because it has a key from a newer or older NSH. `parse_config` reports every unknown key as an ignored key; `read_config` prints those as warnings. A value whose type is wrong is removed and also reported as ignored. `window` is stricter inside its own object: `MainWindowOptions::from_json` rejects an unknown `window.*` key, after which the whole `window` object is ignored with a `window: ...` warning.

## Keys this app sets today

| app key | 0.8.0 result | evidence / action for the pin pull request |
|---|---|---|
| `name` | read | `AppConfig.name`; no change. |
| `id` | read | `AppConfig.id`; no change. |
| `version` | read | `AppConfig.version`; no change. |
| `build` | read | `AppConfig.build`; no change. |
| `rust` | read | `_rust` is explicitly renamed `rust`; the crate builds through the Rust-app path. No change. |
| `icon.{macos,windows,linux,android,web,ios}` | read | `AppConfig.icon`; platform keys are accepted. Keep the six files. |
| `singleInstance` | read | `single_instance`; no change. |
| `macos.infoPlist` | read | `MacosConfig.info_plist`; no change. |
| `macos.entitlements` | read | `MacosConfig.entitlements`; no change. |
| `ios.infoPlist` | read | `IosConfig.info_plist`; no change. |
| `ios.launchScreen` | read | `IosConfig.launch_screen`; no change. |
| `android.targetSdk` | read and checked | `AndroidConfig.target_sdk()`; below the runtime minimum is an error. Value 36 is above the minimum. |
| `android.allowBackup` | read | `AndroidConfig.allow_backup()`; false writes `android:allowBackup="false"` and restrictive extraction rules. No change. |
| `updater.github` | read | updater configuration; no change. |
| `updater.publicKey` | read | updater configuration; no change. |
| `appearance` | read | only `light`, `dark`, `system` are kept; this app uses `system`. |
| `theme` | read by the bundler | `_theme` is explicitly renamed `theme`; keep the path. |
| `window.title` | read | a `WindowAttributes` key; no change. |
| `window.defaultSize` | read | explicit window-model key; no change. |
| `window.minSize` | **read, not ignored** | `WindowAttributes.min_size` is renamed `minSize`; the first probe was wrong. No change. |
| `window.titleBar` | read | a `WindowAttributes` key; no change. |
| `window.restoreBounds` | read | explicit window-model key; no change. |

No key the app sets today is an unknown top-level or section key in 0.8.0. `window.minSize` is valid and read. `window.defaultVisible` (which this app does not set) is parsed by 0.8.0 but documented in the 0.8.0 window model as having no effect in window model v2.

## Keys 0.8.0 has that the app does not set

| key | what 0.8.0 does with it | should the pin pull request set it? |
|---|---|---|
| `nsh` | version requirement checked before commands, for example `">=0.8"` | yes, in the pin pull request, as a guard against an old CLI; decide the exact requirement when `line/0.8.0` is final. |
| `dependencies` | object of nshm dependencies by package name; values are crates.io requirements or objects with `github`/`git`/`path`, `tag`/`rev`, `features`, and `targets` | yes if the global-menu API is consumed as an nshm module. Its exact package/source depends on how the two 0.8.0 fork patches are published. Do not guess it in this prep branch. |
| `dependencies.<name>.targets` | per-dependency target filter, not a top-level app key | only for a module that must link on selected targets. There is **no top-level `targets` key** in upstream 0.8.0 `AppConfig`; do not add one. |
| `entry` | explicit TSX entry path | no; the current default resolution already finds the app entry. |
| `root` | Rust root component configuration | no unless the Rust root move requires it; not part of the pin itself. |
| `capabilities` | platform capability metadata read by the bundler | no new value is needed for the pin alone. |
| `statusBar`, `locales`, `timeZones`, `store`, `web`, `tui`, `watch`, `schemes`, `links`, `dataDir`, `logDir`, `handoff`, `features`, `fileTypes`, `application`, `linux`, `windows` | recognized sections/options | no evidence the pin move requires them. |
| `minRuntime` | minimum runtime for signed packages | not required for the pin; consider separately for published updater compatibility. |

`dependencies` is new on the 0.8.0 line; the pinned 0.6.1 config recognizes `rust` and `root` but not `dependencies`. That makes `dependencies` a pin-day change, not something this no-behavior-change prep branch can add.
