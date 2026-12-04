# #524 box 9: iPhone owner-lock-first rows at `95b63598`

Exact app tree: `95b6359801be0a72d1c0dbe1475682dbdb9248bb`. iPhone 17 Pro Max simulator, gpui-agent, loopback mock account, no sign-in bypass, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`.

The proof-only suite/recipe and watcher are copied here. They were untracked harness files in the scratch checkout; no product code was edited. Each run signed in account A, set owner PIN `1357`, chose solo, saved taxpayer `00012345300000`, planted the older-data fixture before the controlled relaunch, and proved the same scratch device after relaunch.

| row | fixture | result | proof |
|---|---|---|---|
| relaunch owner lock first | unlocked | PASS | `unlocked/owner-lock-first.png`; `migration-offer`, `legacy-unlock`, and `frame` absent |
| relaunch owner lock first | locked (`--locked`) | PASS | `locked/owner-lock-first.png`; old-file PIN page (`legacy-unlock`), offer, and frame absent |
| background then return while owner locked | unlocked | PASS | `unlocked/owner-lock-after-return.png`; hidden nodes remain absent |
| background then return while owner locked | locked | PASS | `locked/owner-lock-after-return.png`; hidden nodes remain absent |

Both suites ended `4 pass`; see per-folder reports, receipts, run logs, and `recording.mp4`.

iOS runner semantics: `system.foreground` uses the controlled agent-path relaunch rather than a bare `simctl launch`, because a bare launch can lose the test seams. Thus the background/return row proves the owner-lock state through the runner's real background transition plus controlled same-device foreground relaunch, not a pure in-memory resume. The first relaunch row is exactly the requested relaunch proof.
