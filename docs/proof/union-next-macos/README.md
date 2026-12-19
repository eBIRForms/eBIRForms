# macOS print evidence for html-removal/union-next at 6c0fc9ef12

macOS 26.5.2, Apple silicon. The app is a build of the 1.0.3 code with the test driver on (just nsh-run-agent macos, agent and test-support features), not the store binary.

These runs print BIR forms from their committed sheet data through the native macOS preview and print panel, with no HTML or web engine.

## Print panel, save to PDF and cancel (print-apple)

Result: 6 pass, 1 skipped. Recording: `print-apple.mp4`. Report: `print-apple-report.md`.

- setup-2551q: pass
- fill-2551q: pass
- print-mac-save: pass
- print-mac-panel: pass
- print-mac-cancel: pass
- print-mac-cancelled: pass
- print-ios-sheet: skipped (no desktop variant)

![03-print-mac-save-005-page](print-apple-03-print-mac-save-005-page.png)
![03-print-mac-save-008-shot-saved](print-apple-03-print-mac-save-008-shot-saved.png)
![04-print-mac-panel-004-shot-before-panel](print-apple-04-print-mac-panel-004-shot-before-panel.png)
![04-print-mac-panel-007-shot-panel](print-apple-04-print-mac-panel-007-shot-panel.png)
![06-print-mac-cancelled-002-shot-cancelled](print-apple-06-print-mac-cancelled-002-shot-cancelled.png)

## Native preview, page counts and saved PDF across forms (print-apple-native)

Result: 21 pass. Recording: `print-apple-native.mp4`. Report: `print-apple-native-report.md`.

- setup-2551q: pass
- fill-2551q: pass
- real-open-2551q: pass
- open-1701q_2025q2: pass
- print-1701q_2025q2: pass
- panel-1701q_2025q2: pass
- pages-1701q_2025q2: pass
- save-1701q_2025q2: pass
- assert-1701q_2025q2: pass
- open-1702rt_122025_more: pass
- print-1702rt_122025_more: pass
- panel-1702rt_122025_more: pass
- pages-1702rt_122025_more: pass
- save-1702rt_122025_more: pass
- assert-1702rt_122025_more: pass
- open-0619e_062025: pass
- print-0619e_062025: pass
- panel-0619e_062025: pass
- pages-0619e_062025: pass
- save-0619e_062025: pass
- assert-0619e_062025: pass

![03-real-open-2551q-006-shot-real](print-apple-native-03-real-open-2551q-006-shot-real.png)
![07-pages-1701q_2025q2-003-shot-p1](print-apple-native-07-pages-1701q_2025q2-003-shot-p1.png)
![07-pages-1701q_2025q2-006-shot-p2](print-apple-native-07-pages-1701q_2025q2-006-shot-p2.png)
![13-pages-1702rt_122025_more-003-shot-p1](print-apple-native-13-pages-1702rt_122025_more-003-shot-p1.png)
![13-pages-1702rt_122025_more-006-shot-p2](print-apple-native-13-pages-1702rt_122025_more-006-shot-p2.png)
![13-pages-1702rt_122025_more-009-shot-p3](print-apple-native-13-pages-1702rt_122025_more-009-shot-p3.png)
![13-pages-1702rt_122025_more-012-shot-p4](print-apple-native-13-pages-1702rt_122025_more-012-shot-p4.png)
![19-pages-0619e_062025-003-shot-p1](print-apple-native-19-pages-0619e_062025-003-shot-p1.png)

## Guards: one panel at a time, a cancelled or locked panel leaves nothing behind (print-mac-guards)

Result: 8 pass. Recording: `print-mac-guards.mp4`. Report: `print-mac-guards-report.md`.

- sign-in-mock-fresh: pass
- setup-2551q: pass
- fill-2551q: pass
- print-mac-double-present: pass
- print-mac-cancel: pass
- print-mac-panel-absent-after-cancel: pass
- print-mac-lock-dismiss: pass
- print-mac-panel-absent-after-lock: pass

![04-print-mac-double-present-010-shot-double-present](print-mac-guards-04-print-mac-double-present-010-shot-double-present.png)
![07-print-mac-lock-dismiss-005-locked](print-mac-guards-07-print-mac-lock-dismiss-005-locked.png)

The system print panel's printer and computer names are covered with a black box in the screenshots and recordings.
