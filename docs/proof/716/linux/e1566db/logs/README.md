# Logs of the L3 question — does Save as PDF end the app on Linux at the candidate only, or on main too?

Answer: **main too.** The host leaves at the `id:print-save-pdf` press on both, with the same signature: the press is never answered and the driver reports only "the host left". Nothing of the host's own stderr reaches the harness output, and the app's own log (copied live out of the container) ends mid-run with no panic, no signal, no Gtk/GLib line — migration and cron lines only.

- `candidate-print-run.txt` — everything the runner printed for shots/print.test.tsx at e1566db7c (the whole output; there is no more).
- `candidate-print-probe-markers.txt` — the same test with console markers: the last press answered is `id:print-zoom-fit`; the press on `id:print-save-pdf` never answers, in both looks.
- `main-print-probe.txt` — main b02e339ac, main's own shots/print.test.tsx with only the preview-window key line replaced by the candidate's two lines: the window key now resolves, but the run ends earlier — the edit never bumps the preview revision in 8 s (`preview 2551Q: revision 1` stays), so this file never reaches Save as PDF on main.
- `main-print-probe-direct-save.txt` — the same probe with the edit and zoom block skipped: pressing `id:print-save-pdf` right after the first preview screenshot. The press never answers; "the host left". Same as the candidate.
- `candidate-app-log-*.txt` — the app's own ebirforms.2026-12-11.log of both looks, copied live out of the container's scratch folder. They end with ordinary cron lines; nothing after.
