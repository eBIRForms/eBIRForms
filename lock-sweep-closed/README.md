# lock-sweep-closed — Linux rows on the final screens head and the candidate batch tree

Machine: this Linux build/test box. Driven through gpui-agent recipes in the CI container
(xvfb, private dbus-daemon as system bus for the logind rows), mock accounts on loopback,
no auth bypass, narrow window unless noted. No key material appears in any picture here
(no recovery-key page is part of these rows).

Heads:
- `2c88f160` = origin/rehearse/1070-on-batch11 final screens head (rows 4, 5, 6)
- `b64af2d3` = origin/rehearse/batch12-pre2 candidate (row 8, the four lock suites)
- `22606dda` = real main (controls)

## Rows

| row | head | verdict | evidence |
|---|---|---|---|
| 1 (key page absent at every Tab count under lock) | c32b7a87 | PASS (no repeat needed on 2c88f160: the commit does not touch what it proves) | earlier sweep |
| 2 (client-sign-in hole closed, save accepted) | c32b7a87 | PASS (same) | earlier sweep |
| 3 (first-run question, help-desk PIN step) | c32b7a87 | PASS two of three (new-taxpayer third covered by two other platforms) | earlier sweep |
| 4 (client in, client scope only; owner back Home; link offered on finished help desk) | 2c88f160 | PASS all 8 recipes: real logind lock at Home raised the PIN page, lock-client-sign-in offered, client page, client TIN+PIN signed in, client scope only, owner return with owner PIN Home as owner | c-r4b-report.md, r4/ |
| 5 (owner back from client sign-in: Home at once, no sign-in wall) | 2c88f160 | PASS: menu lock -> PIN page (link offered) -> client sign-in page -> Back to owner PIN -> right owner PIN -> Home at once, same session; final tree full Home, no sign-in, no auth-tin | c-r5-report.md, r5/ |
| 6 (real lock on the client sign-in page) | 2c88f160 | PASS: real logind lock on the client sign-in page leaves owner-lock-page ALONE (sign-in absent from tree); owner PIN then Home, no sign-in wall | c-r6f-report.md, r6/ |
| 8 (quit at key step, relaunch, owner PIN) | b64af2d3 | PASS: relaunched app shows owner PIN page; right owner PIN -> HOME DIRECTLY (home-welcome, fresh device), NO Sign-in page, key page never returns (later-list item per conductor). Ctrl+Q process end: YES — agent disconnect in ~175 ms, the quit+relaunch+pin+Home sequence completed in 7.7 s total, so the process was gone well within 10 s | c-r8b-report.md, r8/ |

Row 5 lock-method disclosure: the entering lock in row 5 is the in-app menu lock; the logind
control (below) proves the desktop lock at Home separately on the same head.

## Logind-at-Home control (the desktop-lock question)

Same harness, same planted finished help desk, same emission:

| tree | tries | verdict |
|---|---|---|
| main 22606dda | 2/2 | PIN page up in ~2.5 s, sign-in absent |
| 2c88f160 | 2/2 | PIN page up in ~2.5 s, sign-in absent |

Both lock: no regression. The earlier "never locks at Home" observation was harness-side
(the docker launcher was not forwarding the trigger/mock-state environment into the
container, so no emission ever happened); suites/ctl-*-report.md.

## The four lock suites on the candidate b64af2d3 (three rounds each, fresh state per round, through the runner)

| suite | r1 | r2 | r3 | note |
|---|---|---|---|---|
| lock-no-biometric | PASS | PASS | PASS | PIN lock page, no biometric button or offer |
| lock-close-reopen-mock | FAIL | PASS | FAIL | `unknown binding menu.eBIRForms/Hide eBIRForms` — ALSO ON MAIN (controls FAIL/PASS/FAIL identical): pre-existing menu-registration race, not new |
| lock-minimize-mock | skipped | skipped | skipped | `no desktop variant` — the suite has no Linux desktop variant at all |
| lock-quit-reopen-mock | FAIL | PASS | PASS | `unknown binding menu.eBIRForms/Quit eBIRForms` — ALSO ON MAIN (controls FAIL/PASS/FAIL): same pre-existing race; when the binding resolves the quit lock path passes fully |

Failure classification per orders: both binding failures reproduce on real main 22606dda
with the same signature and the same flakiness (menu bindings sometimes unregistered when
the keypress lands ~200 ms after sign-in completes). NOT new in the candidate.
