# Google Play phone screenshots proof

Captured on Android emulator `emulator-5554` at exactly **1206 × 2412 portrait** using only the gpui-agent test driver.

## Provenance

- eBIRForms `main` build SHA: `be097c2218de55c633c0d4df378b4a4b86a447c7`
- Recipe suite: job-local `store-shots-play` (copies in `recipes/`)
- Suite result: `8 pass`
- Runner mode: production test-account sign-in as `jane@buwiz.com`; the verification code was supplied through the secret-backed `VERIFICATION_CODE` environment variable and is not recorded here
- Safety: `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; no live-send variables were set. In this ordered test-account mode the runner intentionally uses `BIR_AUTH_BYPASS=0`; sign-in is limited to the fixed test account.
- Synthetic taxpayer/form data only: `Sampaguita Trading (Sample)` and invented form values
- Capture run log/report: `run.log`, `report.md`
- Job-local runner hook: `runner-first-run.patch` adds only the `E2E_TEST_FIRST_RUN_SHOT` capture before test-account credentials are entered

## Screenshot files

| File | Size | SHA-256 |
|---|---:|---|
| `01-first-run.png` | 156804 bytes, 1206×2412 | `8f68c4d9a74f56b9153234808d410ffe5d947b3c0c46b174aca612f92bee40b9` |
| `02-home.png` | 169961 bytes, 1206×2412 | `4757b4598cb43d84deabe22a0a20b7266f41aba4c54450832eab4d9f98ab3499` |
| `03-form-library.png` | 194408 bytes, 1206×2412 | `0e5bf4b0c2b3ceee31f795ed4a4d6ded61ff9b2a00fa77ede72a5720fd365328` |
| `04-filled-2551q.png` | 190173 bytes, 1206×2412 | `426e6d879b3d6e94993d016505298acdded2b0f7f2ad0a5404fb8d2dc41723f6` |
| `06-profile-tin-verification.png` | 111937 bytes, 1206×2412 | `c04fb32f3164eb07e901c3d4480637037e1bb00707f7c06b115a7dfc270ad1d6` |

## Shot notes

- `01-first-run.png`: first-run account gate before credentials were entered; shows the Buwiz Forms name and Tax Forms icon.
- `02-home.png`: Home after seeded work.
- `03-form-library.png`: Form library for the synthetic sample taxpayer.
- `04-filled-2551q.png`: filled Form 2551Q totals with synthetic tax values.
- `05` is intentionally absent: Android uses the system print-preview surface outside the app, not an app-owned in-app print preview screen (`nsh/src/print.rs` marks `native_preview()` true on Android).
- `06-profile-tin-verification.png`: retaken at a clean field boundary; the full “Verify this TIN” section is visible with the TIN ID and Selfie boxes and no papers/photos added.

## Visual review

Every final PNG was visually inspected. None shows `eBIRForms`, `TEST TIN 000-000-000`, `TEST TIN 111-111-114`, a `Test TIN` badge, a real person’s name, or a real TIN.

## Version note

The job/branch name says `1.0.2`, but current `main` still declares `version` `1.0.1` and `build` `27` in `nsh/nsh.json`; these screenshots are of the current main SHA above, not a later version bump.

## Capture command shape

```sh
E2E_TEST_FIRST_RUN_SHOT=<evidence>/01-first-run.png \
NSH_WRAPPER=<job>/nsh2404-play.sh \
CARGO_TARGET_DIR=<job>/target-play-v1 \
RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= \
NSH_REAL_CARGO=<job>/cargo-nokache.sh \
BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 \
just e2e android store-shots-play --accounts test --record \
  --out <evidence> --reply-timeout-ms 20000
```

`VERIFICATION_CODE` was bound only in the process environment. The Android emulator already had physical size 1206×2412; no post-capture resizing or editing was done.
