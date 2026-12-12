# Proof media for PR #1236

run date (Manila): 2026-12-12

`media/1236/form2307-fill-save-reopen.mp4` and `.gif`: the recorded `just e2e linux form-2307` run —
Form 2307 opens, every field group fills, saves, and reads back after reopening.

- Head: `62e2519135c95da88990da6b46c533da02aa20dc` (`app_commit: 62e25191`)
- System: Linux `6.8.0-1060-aws` `x86_64` (Ubuntu 24.04 NSH container, X11/Cairo capture of the live `eBIRForms` window)
- Suite: `form-2307` (`agent-recipes/e2e/form-2307.json`), 3/3 pass (`form-2307-open` 141 ms, `form-2307-fill` 27905 ms, `form-2307-reopen` 7913 ms)

run date (Manila): 2026-12-12
