# macOS owner evidence for #871 / PR #876

| run | app commit | recipe | result | failing step | meaning |
|---|---|---|---|---|---|
| before | `1110c36a` | `sign-in-mock` | fail at s5 | `wait_until gate-code-boxes` timed out | first sign-in was refused as a client before the code boxes |
| after | `90861a4d` | `sign-in-mock-fresh` | reached `set-pin-page`; fail at s8 | `type set-pin-first` focus verification | the client refusal is fixed; remaining stop is driver/platform issue #872 |
| after | `90861a4d` | smoke recipes 2–13 | not run | sign-in prerequisite stopped at s8 | full smoke could not continue because of #872 |

`before-refused.gif` shows the refusal. `after-set-pin.gif` shows the fixed sign-in reaching the first-run device-PIN page. The after run cannot reach `setup-solo` until #872 is fixed: gpui-agent reports `a press at (600, 509) did not give node 384 the focus: nothing has it`.

The MP4s are the complete machine recordings. The PNGs are the runner's exact failure captures. The receipts and reports are copied unchanged from:

- `/Users/devin/BuwizNsh/evidence/e2e/macos-20261202-142043/`
- `/Users/devin/BuwizNsh/evidence/e2e/macos-20261202-151959/`
