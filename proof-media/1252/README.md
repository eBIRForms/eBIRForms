# #1252 Windows account-confirmations evidence

App head: `7f960680` (`7f9606806645d64e3e134b1b5a76f1d2ea68acff`).

Windows `account-confirmations` e2e with mock accounts: 8/8 recipes passed, 94/94 steps passed.

- [report.md](windows/report.md)
- [run.log](windows/run.log)
- [feed-match-raw-proof-receipt.json](windows/feed-match-raw-proof-receipt.json)
- [recording](windows/account-confirmations-windows.mp4)
- [filled 2551Q](windows/filled-2551q.png)
- [confirmed line and unmatched/shared list](windows/confirmed-line.png)
- [unmatched line](windows/unmatched-line.png)
- [shared line](windows/shared-line.png)
- [original confirmation mail](windows/original-mail.png)

Known cleanup note: after the passing run, scratch cleanup hit `WinError 145` because the print-preview directory was still open/non-empty. No app or recipe step failed.
