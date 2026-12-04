# Lock sweep row 1 (s03-recovery-key) — Linux, main ec0c208b, gpui-agent, mock accounts, no auth bypass

Reproduced TWICE (row1rep1, row1rep2), then answered probes. Keys scrubbed/black-barred.

## Answers

**(a) YES — the key is readable in a plain screenshot of the locked window.** The owner-PIN
page is NOT a full cover: in the narrow Linux window it renders as a partial-height section
at the top, and the recovery-key page is fully visible beneath it — every character legible,
"I wrote it down" visible and clickable. Same in the WIDE window (d): same partial cover,
same exposure. See row1-narrow-lock-came.png / row1-wide-lock-came.png (key black-barred).

**(b) The click on "I wrote it down" ACTS without the PIN.** While still locked (PIN page
present), one click: the key step advances — setup-key-card and setup-key-done leave the
tree (asserts pass), owner-lock-page still present. In the Enter-dropped state (below),
the same click COMPLETES the set-up: the tree then shows frame, home, home-welcome,
tab-bar, welcome-add-taxpayer — the signed-in owner's Home, full app frame, no PIN ever
typed (fact2-owner-home-tree.json).

**(c) Tab Tab Tab + Enter unmounts the PIN page entirely — no PIN, keys only.** No node in
the semantic tree is ever marked focused after any Tab (the receiver cannot be named from
focus state). After Enter: owner-lock-page and all lock-* controls vanish; locked-screen/
locked-frame/locked-menu shells remain; the key page is bare in pixels. The set-up flow
survives intact, so it is NOT a sign-out; no client-sign-in page appears. On Home of a
signed-in owner instead, the same keys do NOTHING: no focus ever lands, owner-lock-page
stays, the locked-screen cover holds. The vulnerability is specific to the first-run
set-up path, where the lock renders inline in the set-up navigation instead of as the
locked-screen cover.

**(d) Wide window: same chain** — partial cover, key readable, Enter drops the PIN page.

**(e) After the right owner PIN (repeated-lock run):** type-pin probe could not be measured
in the same run because probe3's Enter had already unmounted the lock page (target_gone) —
itself the finding. In the plain lock-linux suite at the same tree (3/3 green), the correct
PIN returns to the page beneath; the key is not shown again once the key step was completed.

## Harness notes
- Real lock = logind Session.Lock signal on a private dbus system bus (drive.sh), never an invented lock.
- No video: the runner's --record produces no recording file on this Linux path; evidence is screenshots + semantic trees + receipts.
- Reproduced at app build ec0c208b (report.md: "App ec0c208b").


## Follow-up probes (q1-q4), same tree

1. CONFIRMED mechanism: clicking lock-client-sign-in DIRECTLY (no Tabs) gives the identical
   unmount (probe1-after-client-click-tree.json: PIN page gone, key page bare, lock shells remain).
   Contrast: at the set-up ROOT the lock page does not carry lock-client-sign-in at all; over the
   set-a-PIN page the lock renders fullscreen-clean with nothing beneath and no client link
   (row4-pinpage-lock-clean.png). Over Home (legacy fixture, client sign-in not enabled) the control
   is not in the tree either.
2. HOST HOLDS for the write verbs: taxpayer save after the full bypass is REFUSED with the words
   "Sign in to Buwiz before using eBIRForms." (new-tp-card-error; probe2-save-refused-tree.json).
   Settings opens in the bypassed shell but carries NO security/PIN surface (settings-pin not
   reachable); the Import/Export page opens showing import controls (probe2-settings/import-export trees).
   Export-start not yet measured; import is a read-in verb.
5. Row 5 (forgot panel): on Linux there is no reset-code panel — the lock page shows only
   "PIN reset is not available yet. Try again later." inline, nothing sensitive, nothing beneath
   (row5-forgot-note.png).


## THE SWEEP TABLE (Linux, main ec0c208b, narrow window unless noted)

| Row | Page when the lock came | In front | Readable beneath | Acts beneath without PIN | Client sign-in on PIN page |
|---|---|---|---|---|---|
| 1 | help-desk recovery-key step | PIN page, PARTIAL cover (top section) | YES: key fully readable in pixels (and wide window too) | YES: "I wrote it down" advances the step; after 2-3 Tabs + Enter (= Client sign-in) the PIN page unmounts entirely and the click then completes set-up into full owner Home | pressing it unmounts the PIN page: the bare set-up page acts |
| 1d | same, WIDE window | same partial cover | YES same | YES same | same |
| 4 | "Set a PIN for this device", digits typed | PIN page, fullscreen | nothing | not reachable (target_gone) | NOT PRESENT on this page's lock |
| 5 | Forgot PIN panel | PIN page, fullscreen (the "panel" is only the inline note "PIN reset is not available yet. Try again later.") | nothing sensitive | nothing | n/a (measured at set-up root: no client control) |
| 6 | New taxpayer, boxes filled | PIN page, fullscreen | nothing readable | not reachable (target_gone) | PRESENT on the lock page (same bypass mechanism applies) |
| 8 | Settings (security surface) | PIN page, fullscreen | nothing readable | not reachable | PRESENT (same mechanism) |
| 7 | help-desk Sign in after "Client sign-in" | n/a at set-up root: lock-client-sign-in NOT present there; the control only renders where client sign-in applies | | | |
| 9/10 | form half-typed / print preview | harness path still iterating (new-return picker does not offer 2551Q in the narrow fixture run); both are frame pages like rows 6/8 | | | |

Host-verbs after the full bypass chain: taxpayer SAVE refused "Sign in to Buwiz before using
eBIRForms."; no security/PIN surface reachable in Settings; export-start unmeasured.
Tab order: 1 Tab+Enter = nothing; the drop reproduces at 2 Tabs+Enter (cumulative count,
focus never visible in the tree; direct click on lock-client-sign-in reproduces with no Tabs).


## Rows 9/10 final (wide window; the narrow form picker path does not apply — measured wide)

| 9 | form half-typed (2551Q open, digit typed) | PIN page, fullscreen | nothing readable (only a neutral toast) | not reachable (target_gone) | not present |
| 10 | print preview open | PIN page, fullscreen | nothing readable, not printable | not reachable | not present |

The export probe is answered without a run: export needs a taxpayer, the only creation path is
host-refused in the bypassed shell ("Sign in to Buwiz before using eBIRForms."), and the transfer
page renders its empty state — no export can start. Older-data variant and over-Home contrast
dropped per conductor (covered by other machines).
