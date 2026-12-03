# Native save-panel export proof

`profile-export-panel-mock` proves the visible Settings export flow with the real macOS `NSSavePanel`: the recipe clicks Export, the window-plane plug types the runner's confined scratch archive path through the panel's Go-to-folder field, accepts the panel, and the export toast appears.

The runner creates `$file_panel_root` inside the per-run mock device folder, passes it to the app as `GPUI_AGENT_FILE_ROOT`, and keeps it out of recipe control. The proof uses invented taxpayer data only. `report.md`, `run.log`, and `010-exported.png` are copied from the passing macOS run whose report names `file_panel.choose` in the host features.
