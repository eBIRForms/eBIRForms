# 1079-final: Windows regression net for #1079's future tree

Tree `db073c74` (rehearse/1079-on-batch10) plus the Windows relaunch-tail recipes of `28ddc18d0` (proof-media branch of the tail is rehearse/legacy-relaunch-tail). Mock accounts on loopback, no sign-in bypass, the four safety variables.

- workspace tests once: 5189 passed / 0 failed / 29 ignored (exit 0)
- legacy-unlock-one-pin, legacy-v020-lock: three rounds each, green with the corrected Windows relaunch tails
- lock-no-biometric, second-account, sign-out-mock, lock-quit-reopen-mock: three rounds each, green
- the by-hand row: locked help-desk fixture opened with 1357, Home; X -> "Close eBIRForms?" -> Hide to tray (process stays); the tray icon restores the window to the Unlock eBIRForms owner-PIN page; quit and relaunch: owner PIN page first, never the Sign in page, 1357 -> Home as Help desk admin; Settings > Security opens; a taxpayer is added end to end. runs/byhand-row plus the three tray-*.png here.

runs/<suite>-<round> holds report.md / report.json / run.log of each green round.
