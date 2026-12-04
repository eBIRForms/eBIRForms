# #1070 BEFORE gate evidence — main `ec0c208bba0e6f6af24747d55759fa03a93504cd`

Scope: real visible eBIRForms NSH app driven by gpui-agent on macOS and the erased/booted iPhone 17 Pro simulator, loopback mock accounts without sign-in bypass override, dry-run/no-send safety, scratch devices, invented data only. No source edits, commits, pushes or sends.

Exact offer copy:

> Tax profiles from an older version of eBIRForms were found on this device.

> Choose No only if this isn't yours. The older data stays untouched and won't be offered to this account again; there is no undo.

## Result matrix

| platform | row | result | folder |
|---|---|---|---|
| iphone | e | captured; first-run question appeared | `ios-row2` |
| iphone | c | captured; offer stayed in front | `ios-row3` |
| iphone | d | captured; offer stayed unchanged/N/A key on iPhone | `ios-row4` |
| iphone | a | captured; immediate Home already listed all three (stale own-only list not observed) | `ios-rowA-firstclaim` |
| iphone | b | captured; second Add reached offer but errored before completion | `ios-rowB-secondadd` |
| macos | e | captured; first-run question appeared | `macos-row2` |
| macos | c | captured; offer stayed in front | `macos-row3` |
| macos | d | captured; offer stayed unchanged/N/A key on iPhone | `macos-row4` |
| macos | a | captured; immediate Home already listed all three (stale own-only list not observed) | `macos-rowA-firstclaim` |
| macos | b | captured; second Add reached offer but errored before completion | `macos-rowB-secondadd` |

## Row A — realistic upgrade construction

The corrected realistic construction was used: donor room with Juana and no preconfigured owner PIN, unlocked legacy file planted before first sign-in, mock sign-in, PIN 1357 set when asked, offer reached while the room was unlocked in that first process. Add completed on both platforms. However the expected stale immediate Home did **not** occur: immediate Home already listed Juana plus both legacy roots (`111111114`, `123456788`), and relaunch Home also listed all three.

- macos: immediate `{'own': True, 'legacy_111111114': True, 'legacy_123456788': True}`, relaunch `{'own': True, 'legacy_111111114': True, 'legacy_123456788': True}`. Key screenshots: `macos-rowA-firstclaim/02-offer.png`, `macos-rowA-firstclaim/06-home-immediate.png`, `macos-rowA-firstclaim/08-home-after-relaunch.png`.
- iphone: immediate `{'own': True, 'legacy_111111114': True, 'legacy_123456788': True}`, relaunch `{'own': True, 'legacy_111111114': True, 'legacy_123456788': True}`. Key screenshots: `ios-rowA-firstclaim/02-offer.png`, `ios-rowA-firstclaim/06-home-immediate.png`, `ios-rowA-firstclaim/08-home-after-relaunch.png`.

## Row B — second Add

After row-A final Home, the exact original unlocked legacy bytes were copied back to device-root `bir_data.db`; the app was quit/relaunched. On both platforms the second offer appeared before owner-PIN entry. Clicking Add again left the offer with the exact visible error:

> Sign in to Buwiz before using eBIRForms.

The expected zero-count sentence `Nothing was restored, kept, or skipped.` did not appear, and no post-second-Add Home was reached. Therefore no duplicate-taxpayer verification was possible after the second click.

- macos: second offer reached; after second Add `migration-offer-error`. Key screenshots: `macos-rowB-secondadd/11-second-offer.png`, `macos-rowB-secondadd/12-after-second-add.png`.
- iphone: second offer reached; after second Add `migration-offer-error`. Key screenshots: `ios-rowB-secondadd/11-second-offer.png`, `ios-rowB-secondadd/12-after-second-add.png`.

## Rows C/D/E

- Row c: macOS display sleep/wake and iPhone background/foreground captures both show the same older-data offer still in front.
- Row d: macOS Cmd+L delivery left the same offer unchanged. iPhone had no nearest lock-key equivalent; unchanged captures document N/A rather than forcing a key.
- Row e: empty room + preplanted unlocked legacy file, sign-in and owner PIN only, no setup/sign-up clicking: the first-run question appeared instead of Home. macOS text: `Who will use eBIRForms on this computer?`; iPhone text: `Who will use eBIRForms on this device?`; both show `This decides who the admin is. Nobody can lock the others out.`

Folders: row c `macos-row3`, `ios-row3`; row d `macos-row4`, `ios-row4`; row e `macos-row2`, `ios-row2`.

## Caveats and superseded evidence

- `macos-rowA-locked-refusal` and `macos-row1-ownerpin`/`ios-row1-ownerpin` are raw security-door evidence only: an owner PIN already existed before the offer, the offer suppressed PIN entry, and Add refused. They are not the requested realistic-upgrade row-A construction.
- The iPhone row-c foregrounding initially stalled once, but the final metadata says the same process/control plane answered after foregrounding; the resulting capture shows the offer still in front.
- Public-facing report paths are relative. Raw local harnesses remain not scrubbed as source; generated report/matrix contain relative artifact paths.