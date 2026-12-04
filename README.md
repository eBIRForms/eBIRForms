# proof-media/1038 — #1038 locked legacy migration, Linux, app 62e82f8b

The #524 locked-fixture recipe end to end on Linux with gpui-agent, mock accounts, dry-run transport.
Suite `legacy-unlock-wrong-pin` (the `legacy-unlock-one-pin` pair plus the wrong-PIN half the runner
guard otherwise refuses: the invented wrong PIN is keyed digit by digit, never a real secret): 2/2 pass.

- `legacy-unlock-pin-page.png` — the PIN-locked legacy page after the fresh mock sign-in.
- `legacy-unlock-wrong-pin-refused.png` / `-2.png` — a wrong PIN keyed in is refused: "That did not open the older data."
- `legacy-unlock-frame-data-in-room.png` — the correct owner PIN then opens (no lock-out: the #1038 fault fixed);
  the frame shows the fixture's data in the room: "Legacy Fixture Taxpayer", its 0619E November 2026 draft, the counts.
- `legacy-unlock-1038-proof.mp4` — the desktop recording of the drive.
- `legacy-unlock-report.md`, `legacy-unlock-receipt.json` — the runner's report and receipt (local paths removed).
