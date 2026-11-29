driver: gpui-agent-cli 0.5.0

# PR #722 Linux proof: 2551Q tax relief

The gpui-agent run was at app commit `da9117dd` on the Linux desktop target with the development/test environment and a scratch database. Nothing was queued, sent or submitted.

`report.md` is the suite table: setup, the Special Rate window proof, the data-plane return to Filings, and the International Tax Treaty window proof all pass. `report.json` is the machine-readable copy of the same run.

Window-plane screenshots:

- `list-open.png` — Item 12A's closed list open with exactly the two official choices.
- `after-pick.png` — after picking Special Rate.
- `after-reopen.png` — after saving and reopening, Special Rate is still shown.
- `treaty-reopen.png` — after saving and reopening, International Tax Treaty is still shown.

Print-preview screenshots:

- `print-special-rate.png` — the real Linux print preview writes `SPECIAL RATE`, not `1`.
- `print-international-tax-treaty.png` — the real Linux print preview writes `INTERNATIONAL TAX TREATY`, not `2`; the 25-character label overflows the 16-slot comb as its own printed line.
- `linux-proof.mp4` — a 9.3-second ffmpeg-encoded evidence sequence from the proof screenshots, under the requested two minutes.

gpui-agent-cli 0.5.0 cannot target the app's separate preview window on Linux, so the two print-preview images were captured through the app's own real-window test capture after the same saved draft states were prepared. They supplement the gpui-agent proof rather than replacing it.
