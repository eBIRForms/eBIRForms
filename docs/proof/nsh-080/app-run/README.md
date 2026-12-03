# macOS smoke artifacts, NSH 0.8.0 dry run

One real macOS run of the throwaway `kit/nsh-080-dry-run` build, with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`, a scratch database, no production sign-in, no production relay, no real BIR, and no Queue/Send/Submit.

- `macos-smoke.mp4` — the first end-to-end window recording at `76d0e3798efcdedffc331a941fd0e281ca43f5d8`.
- `locked-duplicate-ebirforms-menu.png` — the locked-window defect before adaptation: two adjacent eBIRForms menus.
- `tin-reordered-after-fast-entry.png` — fast TIN entry reordered in the digit-cell input.
- `print-preview-2551q.png` — the separate 2551Q print-preview window with demo data.
- `owner-lock-debug-page.png` — the debug owner-lock page; the real Lock app action returns to sign-in.
- `fc5a6acaa-locked-menu-open-and-tin-entry.png` — after `fc5a6acaa`, one locked eBIRForms menu with the standard hide roles; the TIN reordering still reproduces.
