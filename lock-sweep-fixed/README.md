# lock-sweep on the fixed tree c139f3b9 (rehearse/1070-on-batch11), P1-P4 evidence

Harness: same as lock-sweep-main (private dbus as system bus, logind Lock signal, xvfb, mock accounts, NO auth bypass) — here LOCKONCE=1: exactly ONE lock signal per run.

## Verdicts
- P1 keys: the locked tree holds ONLY pin-page nodes (no setup-key, no setup-key-done — verified in every tab probe tree dump). Focus is invisible in the tree but real: 1 Tab+Enter benign; 2 Tabs+Enter = "Not you? Sign out" (a legitimate pin-page control) -> account gate; **3 Tabs+Enter (and 3 Tabs+Space) activates lock-client-sign-in -> the recovery-key page stands BARE (setup-key-card/setup-key-done back in the tree) — the P4 hole is keyboard-reachable**; Shift+Tab+Enter benign.
- P2 pointer: key-page controls are not in the tree so nothing is clickable by id; raw-coordinate press is not driveable in this harness (press needs a pressable target node). The pin page covers the full column visually.
- P3 sign-out: signing out under the lock lands on the account gate (tree: locked-screen gate-root open-page gate-start); key page gone.
- P4 (the hole, as predicted): click lock-client-sign-in under the lock -> bare key page -> "I wrote it down" -> FULL FRAME with no owner PIN. Save of a fully valid taxpayer REFUSED: "Sign in to Buwiz before using eBIRForms." — the room stays locked underneath. Settings opens read-only.
- Key-bearing shots redacted (black band): the branch is public.

Runs: p1keys (focus tabs), p4gate/p4d (exploit + valid save refusal), p1fx (enter/space effects), k3enter/k3space/kbacktab (isolated keyboard probes), p2b (press attempt).
