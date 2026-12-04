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
