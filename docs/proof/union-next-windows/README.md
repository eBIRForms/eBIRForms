# Windows Native Print Proof (union-next @ a0167810)

- Source commit: 01678104059cef5e5a00932e10f24c9b579c34b (html-removal/union-next)
- Package: 
sh package --target windows + scripts/package_nsh_windows.ps1 -> BIRForms-Windows-x64-1.0.1-Setup.exe (installed silently to %LOCALAPPDATA%\Programs\eBIRForms\)
- Virtual printers only: Microsoft Print to PDF, Microsoft XPS Document Writer
- Safety env: BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 with scratch DB and demo taxpayer (Dela Cruz Jane, 123-456-789-00000)

## Results

- **2550M (June 2026)**: native PageOps preview rendered filled values (13A 250,000.00, 13B 30,000.00, 14 50,000.00, 15 25,000.00, 16A 325,000.00, 26 30,000.00); native Windows Print dialog opened owned by the preview and showed Print cancelled. on Cancel; Save as PDF wrote 2550m-native.pdf (**2 pages**, exact A4 595.28 x 841.89 pt, deterministic SHA-256 across runs).
- **1701Q (Q2 2026)**: native PageOps preview rendered filled values (47 420,000.00, 52 250,000.00, 26 Tax Due 13,600, 30 Total Amount Payable 22,541); native Windows Print dialog opened owned by the preview and showed Print cancelled. on Cancel; Save as PDF wrote 1701q-native.pdf (**2 pages**, exact A4 595.28 x 841.89 pt, deterministic SHA-256 across runs).
- **Recording**: windows-native-print.mp4 (45s, 1.1 MB) covering both forms end-to-end.
