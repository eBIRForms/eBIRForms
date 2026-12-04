# #524 proof: export, import, and import undo through the file-panel seam

Machine proof on macOS with mock accounts, invented data, `EBIR_TEST_ENV=1`, `BUWIZ_NO_KEYCHAIN=1`, and
`BIR_SFTP_DRY_RUN=1`. The app was #915's head `f28b7ce0` with `origin/fix/884-agent-bootstrap` (`d4b55dc1`, #886)
merged locally only for the run; that merge is not part of this proof branch.

The scratch archive path was supplied with `EBIR_TEST_FILE_SAVE_PATH` for export and `EBIR_TEST_FILE_OPEN_PATH` for
import. This proves the visible Settings controls and everything after the chosen path. It does **not** prove the
native `NSSavePanel` or `NSOpenPanel`: gpui-agent cannot drive those panels yet
([hexuria/nsh-gpui-agent#51](https://github.com/hexuria/nsh-gpui-agent/issues/51)).

## Result

- `profile-export-mock`: 5/5 pass. A taxpayer was made through the visible New taxpayer flow, one 2551Q draft was
  seeded through the agent data plane, Settings exported the profile, and the scratch zip was written.
- `profile-import-undo-mock`: 4/4 pass on a fresh scratch device. Help-desk setup was used because first-run solo
  setup intentionally has no Settings chrome before a taxpayer exists. The import showed `E2E TRANSFER PROOF` and
  `Drafts: 1`; Undo returned Home to the empty welcome state and the imported taxpayer was absent.

## Screens

- `export-saved.png`: the export toast after the visible Export control wrote `e2e-profile-transfer.zip`.
- `fresh-before-import.png`: empty Home before import.
- `imported-taxpayer-draft.png`: after import, the invented taxpayer is present and the Drafts tile reads 1.
- `undo-line.png`: the Undo result line and toast.
- `after-undo.png`: Home is back to the empty welcome state after Undo.

The full runner tables are `export-report.md` and `import-undo-report.md` (JSON beside them). No mock sign-in code,
PIN, key, token, or real taxpayer data is in these files.

## Runner boundary repairs

The recipes required two test-runner corrections, both covered in `scripts/tests/test_e2e.py`:

- the mock owner-PIN fixture may type into `setup-admin-pin` (the device admin/owner PIN box needed for help-desk
  first-run setup);
- `setup-pin-submit` is not a filing Submit step, so it is excluded from the send heuristic by exact stable id.
