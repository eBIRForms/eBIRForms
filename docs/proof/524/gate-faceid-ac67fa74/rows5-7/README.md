# Rows 5-7: Face ID privacy-cover timing at ac67fa74

Same tree and safety posture as rows 1-4. The cover sampler read the gpui-agent semantic tree about every 0.2 s; `cover-sample.log` in each row is the raw log. The relevant samples are dense around the post-match transition. The runner's agent-path relaunch is a real stop/start of the same scratch device.

| row | result | measurement |
|---|---|---|
| 5 control: taxpayer room, Face ID, no older file | PASS | Owner lock first in 0.161 s. Matching face: Home was already open in the tree behind the cover. The cover was first seen at the post-match sample and cleared by itself after 1.245 s (about six 0.2 s samples). After it cleared, tapping the avatar opened the account menu (`tap-avatar` pass, 0.719 s). So Home was not usable at once, but was usable after the transient cover. |
| 6 locked older file | PASS after waiting for the transient | Owner lock first in 0.152 s; legacy/offer absent before proof. Matching face: `legacy-unlock` appeared after 0.372 s while the cover was up. The cover cleared by itself after 1.266 s, within 10 s (therefore within 30/60 s). The old PIN field was then tappable, `1357` typed, and Home opened in 0.219 s. |
| 7 taxpayer room + unlocked older file | PASS | Owner lock first in 0.171 s; offer/legacy absent before proof. Matching face: the offer appeared after 0.267 s while the cover was up. The cover cleared by itself after 1.254 s. “Not now” was then tappable (0.469 s) and Home opened in 0.236 s with the account taxpayer. |

Verdict: this is the simulator lifecycle/inactivation interval after a simulated matching face, not a stuck app cover. The same cover appears for about 1.25 s in the control with no older data and clears on the same active-lifecycle transition in all three rows.

No intervention was needed: the cover never stuck long enough to test clearing it by background/return. A tap during the covered interval does not reach the page (the earlier rows failed `occluded_by: app-switcher-cover`). `app.info` at this head has no lifecycle field and there is no lifecycle log line; the lifecycle inference is direct from the cover predicate after the proof callback has completed.

Harness-only files are under `harness/`; they are unpushed in the product worktree and do not change product code.
