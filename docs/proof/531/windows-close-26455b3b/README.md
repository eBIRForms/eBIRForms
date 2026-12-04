# Windows close/minimize proof at 26455b3b

Result: 15/15 gpui-agent recipes passed. Titlebar X close: 3/3 passes. Alt+F4 close: 3/3 passes. After every close and relaunch the owner lock page appeared first, the correct owner PIN opened the app, and the typed amount in 2551Q item 16 was still present. Minimize/restore alone: 3/3, with the frame restored and `owner-lock-page` absent.

Input mechanisms: X used the same window-close mechanism as NSH's internal gpui-agent close press (`WM_NCHITTEST` had to be `HTCLOSE`, then `SC_CLOSE` at that close-button point); the public gpui-agent 0.5.0 catalog does not expose it. Alt+F4 was a real Alt+F4 keyboard stroke after UI Automation focus. The close dialog's Quit button was invoked through UI Automation. Minimize/restore used the Win32 window-state commands after UIA `WindowPattern` restore proved unreliable; no OS session lock, no Win+L, no firewall change.

`before-typed-amount.png` shows the typed unsaved value before the first close. `x1-lock-page.png` is the first reopen lock page. `x1-amount-after-unlock.png` is the first unlocked return; the exact amount assertion is in `report.md` and the recording. `minimize-frame-after.png` is the restored frame after minimize/restore.
