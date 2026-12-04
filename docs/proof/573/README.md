# Floating month-picker tooltip evidence

Issue: #573 follow-up investigation at main `5ed1361bed8b9bdef425fb8eb805e13922568273` on Windows.

Verdict: at 1600x900 the clipped text is visible in the app itself, not only in the capture. The text is the calendar trigger tooltip `Pick the month for Year Ended (MM/YYYY)`, left floating after the virtualized form scrolls. The same recipe at 1366x768 did not reproduce the floating tooltip.

Cause: `nsh/ui/monthPicker.tsx` placed the tooltip on the icon-only calendar trigger inside the scrolling form. The fix keeps the accessibility name but removes the visual tooltip for that trigger; `nsh/ui/buttons.tsx` now permits an icon button with an accessibility label and no visual tooltip.

Regression test: `nsh/screens/form/FormPageMonthPickerScroll.test.tsx`.
Red run (`tsx-before.log`) fails because the tooltip text remains in the flattened UI after scrolling. Green warm run (`tsx-after.log`) passes. An intervening cold-start run hit the known `the app rendered nothing in 5 s` harness failure.

Recipe evidence, mock account and invented taxpayer only:

| viewport | before | after |
| --- | --- | --- |
| 1600x900 | `before-1600.png` / top crop `before-1600-top.png`: tooltip floats over the top chrome | `after-1600.png` / top crop `after-1600-top.png`: no tooltip |
| 1366x768 | `before-1366.png` / top crop `before-1366-top.png`: not reproduced | `after-1366.png` / top crop `after-1366-top.png`: no tooltip |

Recipe receipts: `before-1366-receipt.json`, `after-1600-receipt.json`, `after-1366-receipt.json`; suite summaries are `after-1600-report.md` and `after-1366-report.md` (both 10/10 pass).
