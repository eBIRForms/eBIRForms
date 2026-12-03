# Issue #988 — app-switcher privacy cover over overlays

iPhone 18 Pro Max simulator, iOS 27.0. Exact-main control at
`30e95c1a6d5d7a414c99b0204374b5d438cef1f6`; fixed build from this branch. Invented data only,
loopback mock account server, scratch device/database, `BUWIZ_NO_KEYCHAIN=1`,
`EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`.

| switcher state | exact main | fixed build |
|---|---:|---:|
| RDO picker sheet over the new-taxpayer form | content 3/3 | logo 3/3 |
| native print preview over filled 2551Q | content 3/3 | logo 3/3 |
| confirm dialog | not reached | not reached |

The images are half-size copies of the first valid capture in each set. Full-size captures,
precondition trees and run notes are in the proof-media branch for the pull request.

- `rdo-before.png`: the switcher card readably shows the RDO picker sheet.
- `rdo-after.png`: the same state shows the logo alone.
- `print-before.png`: the switcher card readably shows print-preview controls.
- `print-after.png`: the same state shows the logo alone.

The confirm dialog remains unproven because the queue confirm needs a validation-clean return
plus an activated mock TIN, while the row-removal confirm depends on the documented phone
row-drawer gap. No verdict is claimed for it; dialogs and sheets share the same in-app overlay
backstop, and the native cover is a window above alerts.

Harness proof: `nsh/ui/layers.test.tsx` covers an inactive sheet and an inactive dialog in the
phone shell. The gpui-agent setup suites are `agent-recipes/e2e/switcher-cover-rdo.json` and
`agent-recipes/e2e/switcher-cover-print.json`; they stop at the open-overlay precondition. The
switcher half is external because the pinned iOS host does not expose
`system.background`/`system.foreground` (hexuria/nsh-gpui-agent#52).
