# Notes behind the #1079 evidence comment (not part of the public text)

- The relaunch in these recipes is the runner's own stop+start rather than a typed Cmd-Q: on this
  harness the application-menu keybinding cannot be dispatched after a legacy claim (`unknown
  binding`, reproduced on unmodified main where the control suite passes it from a plain sign-in).
  At idle Home the end state is identical.
- The recording is the driven run's own per-step window captures in order: in this harness the
  macOS agent windows never appear on the desktop at all (verified: empty desktop mid-run, the app
  not even a visible process), so a screen recording of the app cannot exist here.
- The runner's post-relaunch device proof reports a spurious failure on pages before the owner PIN
  exists ("the info answer is missing device_dir…") — harness noise, not app behavior; every driven
  step itself is green in the receipts.
- Row-1 before did not press "Forgot PIN?" in the stuck state; the public text ends at the lock
  page for that reason.
