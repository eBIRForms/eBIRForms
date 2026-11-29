driver: gpui-agent-cli 0.5.0

# PR #722 Linux proof: 2551Q tax relief

Run at app commit `da9117dd` on the Linux desktop target with the development/test environment and a scratch database. Nothing was queued, sent or submitted.

`report.md` is the suite table: setup, the Special Rate window proof, the data-plane return to Filings, and the International Tax Treaty window proof all pass. `report.json` is the machine-readable copy of the same run.

Window-plane screenshots:

- `list-open.png` — Item 12A's closed list open with exactly the two official choices.
- `after-pick.png` — after picking Special Rate.
- `after-reopen.png` — after saving and reopening, Special Rate is still shown.
- `treaty-reopen.png` — after saving and reopening, International Tax Treaty is still shown.

Print evidence:

- `print-special-rate.png` / `print-special-rate.html` — the filled print document writes `SPECIAL RATE`, not `1`.
- `print-international-tax-treaty.png` / `print-international-tax-treaty.html` — the filled print document writes `INTERNATIONAL TAX TREATY`, not `2`; the 25-character label overflows the 16-slot comb as its own printed line.
- `linux-proof.mp4` — a 9.3-second ffmpeg-encoded evidence sequence from the Linux proof screenshots, under the requested two minutes.

The print PNGs are renders of the same frozen print HTML the print preview displays. The separate preview window is outside gpui-agent-cli 0.5.0's screenshot target model on Linux, so these direct print-document renders are included as the label evidence.
