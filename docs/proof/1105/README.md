# #1105 Windows undo proof

Windows at d18172d0 with the online-backup restore:
- `before-undo-os-error-32.png` / `before-undo-receipt.json`: main — the undo fails, toast "Could not put the copy back (os error 32)".
- `after-undo-restored.png` / `after-undo-receipt.json`: fixed — the undo result line shows and the suite passes 4/4.
- Rust red-first: `undo_last_import_with_the_database_held_open` FAILS with the file-copy restore, passes with the backup restore.
