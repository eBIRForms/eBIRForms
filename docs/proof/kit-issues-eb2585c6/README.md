# Kit device proof — issues #582 / #395 / #396

Device proof attempts only. No app or kit source was changed.

## Versions and safety

- App commit: `eb2585c61ebe0656c53d4c77a1219ff682e94484` (`origin/main` when fetched on 2026-12-01)
- NSH pin: `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; installed CLI reported `nsh 0.6.1 (c47f05e)`
- gpui-agent CLI: `gpui-agent-cli 0.5.0`
- Rust: `cargo 1.99.0`
- Host: macOS 26.6.2 on arm64
- iOS simulators: iOS 27.0
  - iPhone 17, UDID `E0224A22-F874-4B8C-83FB-EB084492C493`
  - iPad Pro 11-inch (M5), UDID `610D105F-67B4-4C16-BEF8-C422EA7AFB07`
- Build outputs were isolated in job-owned target directories named `target-kitproof` and `target-kitproof-ios`.
- Scratch databases only; demo/invented taxpayer values only. The tested TIN was the issue's invented `000123453`.
- Every app run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` was never set.
- No sign-in was needed. Queue, Send and Submit were never pressed. Nothing contacted the production relay, account server, or BIR.
- The local loopback gpui-agent token is redacted from this evidence.

## Result summary

| issue | platform | attempts | result | verdict |
|---|---|---:|---|---|
| #395 | macOS desktop | 5 | 5/5: after clicking digit 3 or 4, the active highlight stayed on the final cell; the typed replacement digit did not land | STILL HAPPENS |
| #395 | iPad simulator | 5 | 5/5: after tapping digit 3, the active highlight stayed on the final cell; the typed replacement digit did not land | STILL HAPPENS |
| #396 | iPhone simulator | 5 | 5/5: `000123453` + Left, Left, Backspace produced `00012345` | STILL HAPPENS |
| #396 | iPad simulator | 5 | 5/5: `000123453` + Left, Left, Backspace produced `00012345` | STILL HAPPENS |
| #582 | macOS desktop | 5 | exact Cut-after-selection steps could not be driven because no selection could be created; key-drop corruption was observed in passing | CANNOT DRIVE |

## Cross-cutting observation

At this app commit and kit pin, digit-cell editing was broken more broadly on the tested platforms: clicks/taps did not move the active cell, arrow keys did not move it, selection gestures were inert, and deletion affected the end digit. Typing into empty cells generally landed. This proof does not investigate or fix the cause.

For #582, five attempts were made. Exact Cut steps were not completed because Shift+arrow, Cmd+A, Cmd+X, double-click, and drag selection paths did not create a usable selection. While pacing input at about 120–150 ms per key, attempt 2 typed `000123450` instead of `000123453`; one Shift+Left×3+Cmd-X sequence produced `000123400`. That is corruption consistent with missing/reordered input, but it is not a valid reproduction of the exact “after Cut” sequence.

## Evidence layout

- `395/macos/attempts.log` plus per-attempt screenshots
- `395/ipad/attempts.log` plus per-attempt screenshots and `visual-proof-tap-digit3-ring-stays-at-end.png`
- `396/iphone/attempts.log`, per-attempt screenshots, and `iphone-396.mp4`
- `396/ipad/attempts.log`, per-attempt screenshots, and `visual-proof-left2-backspace-deletes-end.png`
- `582/macos/attempts.log` plus per-attempt screenshots
- `macos-proof.mp4` — macOS recording covering the #395 and #582 attempts
- `ipad-395-396.mp4` — iPad recording covering the #395 and #396 attempts
- `iphone-396.mp4` — iPhone recording covering the #396 attempts
- `gpa.py` and `proof395.py` — driver excerpts with the local token redacted
- `*-run.log` and `SETUP.md` — setup and host logs
