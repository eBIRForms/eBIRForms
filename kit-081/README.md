# NSH 0.8.1 app proof — macOS and iPhone

Exact trees:

- **0.8.1:** app `6cad688358e9a07027acc9a4b0d3410503dcf14e`, kit `719b9861a1e5ad38f03cb7a819d74ea0ec6a0fad`, plug `9f0805466e38cc19ffe2c7f220734a51c311af74`
- **0.8.0:** app `c705472471de6a6f4aaf2dcc99927ffc49e9cdc2`, kit `a6cb1428b11f9706053a1e6c8df435114e547a43`, plug `6b931d050a8fd1d4cd3266f5b0dc74098a1bc54a`

Safety: scratch databases, loopback mock accounts, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; the mock-account runner did not use the sign-in bypass. No production service was used.

## Verdict table

“Better/worse” means 0.8.1 relative to 0.8.0.

| area | 0.8.0 | 0.8.1 | verdict |
|---|---|---|---|
| macOS compile/link | Rust crates compile and link; no errors | `nsh-check` and `nsh-build` pass; no errors | same |
| CI screen tests | focused comparison below | 257 files run; 256 pass; 1 file fails | same failure set |
| `shell/accountValidationTyping.test.ts` | fails: `no pressable view matches id:fp-frm2551Qv2018:txt15` | same error, also when rerun alone | same |
| macOS launch, sign-in, Home | smoke 14/14 pass | smoke 14/14 pass | same |
| `lock-quit-reopen-mock` | 2/2 pass | 2/2 pass | same |
| `second-account` macOS | 10/10 pass | 10/10 pass | same |
| `sign-out-mock` | 2/2 pass | 2/2 pass | same |
| `legacy-unlock-one-pin` | 2/2 pass | 2/2 pass | same |
| `client-handoff` | 10/10 pass | 10/10 pass | same |
| PIN cells, caret, selection, fast key burst | `ui/pincells.test.tsx` 46/46 pass | 46/46 pass in the full screen run | same |
| TIN digit boxes | `tinPage.test.tsx` 9/9 pass | file passes in the full screen run | same |
| amount typing bursts/commit-on-leave | focused files pass, including one-burst `500.25` | files pass in the full screen run; real-app 80 ms/key money typing passes | same |
| unfocused single-line input alignment | unfocused money box shows `₱ 1,234.56` left together | unfocused money box shows `₱` left and `1,234.56` right-aligned | **better** |
| focus after sheets/alerts, scrolling, live viewport changes | focused frame/desktop files pass; real flows pass | same files pass in the full screen run; real flows pass | same |
| toolbar/title-bar height | normal one-row macOS chrome in matching screenshots | same normal one-row chrome | same |
| menus, Cmd+Q, tray model | `shell/desktop/desktop.test.tsx` 22/22 pass; lock/quit real flow passes | same tests and real flow pass | same |
| iPhone build, launch, sign-in, Home | smoke 14/14 pass | smoke 14/14 pass | same |
| iPhone bottom bar on navigation | stays visible; active tab changes across Forms, Filings, Calendar, Home | same observed behavior | same |
| iPhone `second-account` | 9 pass, 1 fail: final `context-pill` not found | identical 9 pass, 1 fail | same |
| cold build + first window ready, macOS | 157.107 s | 169.109 s | **worse by 12.002 s (7.64%)** |
| smoke recipe wall time, macOS | 128.543 s | 124.125 s | **better by 4.418 s (3.44%)** |
| cold build + first window ready, iPhone | 299.788 s | 286.703 s | **better by 13.085 s (4.36%)** |
| smoke recipe wall time, iPhone | 171.808 s | 171.833 s | same (0.025 s difference) |

## Screen-test difference

The exact CI screen-test command on 0.8.1 ran **257 files**. The only failing file was `shell/accountValidationTyping.test.ts`, failing at the first press of `id:fp-frm2551Qv2018:txt15` with `no pressable view matches` while the semantic probe still listed `input:fp-frm2551Qv2018:txt15` at x=521 width=195.

A solo rerun on 0.8.1 failed identically, so this was not shard parallelism. The exact 0.8.0 tree failed identically in a fresh target folder. **Difference 0.8.0 → 0.8.1: none.**

## Real-app notes

- macOS and iPhone both launched, signed in with loopback mock accounts, and reached Home.
- Real-app money typing at 80 ms/key kept the typed values and formatted them on blur on both kits.
- The visible 0.8.1 improvement is the unfocused money-box alignment: compare `comparisons/macos-money-unfocused-080.png` and `comparisons/macos-money-unfocused-081.png`.
- The title bar remained the normal one-row macOS chrome in matching smoke screenshots. Navigation, form scrolling, sheet flows, sign-out, lock/reopen, legacy unlock and client handoff all completed on both kits.
- iPhone bottom-bar navigation stayed visible and updated the active tab across all four tabs; compare `comparisons/iphone-bottom-filings-080.png` and `comparisons/iphone-bottom-filings-081.png`.
- The iPhone `second-account` failure is a suite coverage gap, not a regression: `second-account.json` has phone variants through sign-out but no phone variant for the final desktop-oriented `context-pill` assertion. The final page is the phone Account page without that desktop pill on both kits; see the comparison screenshots.

## Performance method

The branch proof page names “cold build + first window ready” and smoke recipe wall time. I used the same sequence on both exact trees: compile the headless test artifacts first, then run `just e2e macos smoke --accounts mock --allow-send`. “Cold build + first window ready” is the runner’s `window plane ready` interval for the first real agent host launch. “Smoke recipe wall time” is the sum of the recipe durations, excluding mock/host compilation and launch. iPhone numbers are included as an additional same-method comparison.

These are single runs on one machine, so small differences are indicative rather than statistical.

## Harness note

After the first successful 0.8.1 iPhone run, rerunning the iOS development host on the same simulator sometimes left the simulator on Home with no window-plane listener. Erasing and booting the simulator restored a clean fresh-install run. This was treated as development-runner friction, not app behavior; it was not counted for or against either kit because the same reuse comparison was not run on 0.8.0.

## Files

- `logs/`: exact build, screen-test, comparison and e2e logs.
- `e2e/`: gpui-agent reports, receipts and screenshots.
- `comparisons/`: the key matching before/after screenshots.
