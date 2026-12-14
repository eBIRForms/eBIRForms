# Buwiz Forms Microsoft Store screenshots (Windows)

Six Microsoft Store screenshots at **1600 x 900**, captured on Windows through the gpui-agent test driver. No hand-driven OS input, fixed coordinates, real printer, real Save dialog, production account, real taxpayer name, or real TIN was used.

## Build

- eBIRForms `main`: `be097c2218de55c633c0d4df378b4a4b86a447c7` (`brand: the app is called Buwiz Forms on every platform (#1273)`)
- NSH kit sibling checkout: `901ad805c25074359b7b6566e8bb9232aa72794f`
- gpui-agent CLI: `0.5.0`
- The window title, menu/app name and icon observed in the captures read **Buwiz Forms**, not eBIRForms.
- `nsh/nsh.json` at this main head still carries version `1.0.1` / build `27`; the screens themselves do not display a version number.

## Recipe

The capture suite is `recipes/msstore-shots-clean.json`; its job-specific recipes and the stock recipes it references are in `recipes/`. The original successful run passed **13/13** recipes (`run-report.md`). The replacement `02-home.png` passed **7/7** selected recipes (`run-report-02-retake.md`).

From an eBIRForms checkout at the build commit, with the pinned NSH checkout as its sibling and these recipe files under `agent-recipes/e2e/`:

```sh
python scripts/store_window_restore.py wrap windows -- just e2e windows msstore-shots-clean --accounts mock --out <evidence>
python collect_msstore.py <evidence> <output>
```

`--accounts mock` uses the runner's loopback mock account server and scratch device/database. The runner pins `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, `BUWIZ_NO_KEYCHAIN=1` and `BIR_AUTH_BYPASS=0`; the bypass is off only because the mock sign-in is itself the controlled account path. `BIR_SFTP_LIVE` was never set.

## 02-home retake account

For the replacement `02-home.png`, the loopback mock account was `account-a@example.com`. Its only server-side taxpayer claim was the synthetic approved TIN `123-456-788-00000` / `Sampaguita Trading (Sample)`; it had no `000-000-000` or `111-111-114` test-TIN rows. Because that account already owned the sample TIN, first-run setup reached Home with the taxpayer present. The retake used `recipes/msstore-shots-retake-home.json`, the same suite with only the taxpayer-creation portion replaced by `recipes/msstore-retake-open-taxpayer.wants`, and ran the selected recipes through `store-02-main` with `--mock-state`; the capture still came from `store-02-main` step `s2`.

## Files

| file | size | SHA-256 |
|---|---:|---|
| `01-first-run.png` | 1600x900 | `af3dcb769c93f122368e999aff2d804d378adff1043a4977f46fa836cce11ee8` |
| `02-home.png` | 1600x900 | `5449863f5db6b4a1b3355b67cec81c357cc17e56e259479efd7dba0927b519ec` |
| `03-form-library.png` | 1600x900 | `d716ddb3ee647da105b16dc40ec46c58b324c83e0ce10746a307b6af2b624370` |
| `04-filled-form-2551q.png` | 1600x900 | `a94ae62b06951bc71396417cff6f8f7f6197e82a2f7b7a3f838c43f174416e5b` |
| `05-print-preview.png` | 1600x900 | `f50de74382938b49b7242296785e1ae136eaeeb3cd49311650d7051ddfc53a78` |
| `06-tin-verification.png` | 1600x900 | `dfb7cd9e01640a06f489258bfa31cc11450ab5fbbc514aa30ac490eb52f1f070` |

`manifest.json` repeats the same hashes with the source recipe step for each capture.
