# Native print-sheet porting groups

The 42 unported forms are split into exactly nine groups, at most five forms each. Complexity totals use the scores in `INVENTORY.md`; totals are balanced from 13 to 16. Forms with the closest layout families are kept together where the size limit permits: 1702MX/1702RT, the 1601 family, the 1604 family, the 1701 family, transfer-tax forms, 1600PT/1600VT, and the 2200 series.

**Sequencing decisions already made by the owner**

- **D1:** draft PRs #718 (native Canvas sheets) and #784 (form guide) are reviewed, merged and landed first as the shared base. Every group below depends on both.
- **D3:** the old HTML/WebView preview path is deleted in one clean-up PR only after every form passes proof, never form by form.
- **D4:** the work runs on the current fleet machines.
- **D5:** the groups start only after open PRs are cleared, the shared base has landed, and the owner says go.
- No official BIR PDFs are used or downloaded. The reference is today's HTML print preview in the app, including its corrections.

## Group summary

| Group | Forms | Complexity |
|---|---|---:|
| G1 | 1702MX, 1702RT, 2552, 0605, 2553 | 16 |
| G2 | 1701, 1702EX, 1702Q, 1707A | 15 |
| G3 | 1700, 1701A, 1701MS, 1701Q, 1706 | 16 |
| G4 | 1800, 1801, 2000, 2000OT | 14 |
| G5 | 1602Q, 1604C, 1604E, 1604F, 1606 | 14 |
| G6 | 1601C, 1601EQ, 1601FQ, 1600WP, 1603Q | 13 |
| G7 | 1600PT, 1600VT, 0619E, 0619F, 1707 | 13 |
| G8 | 2200A, 2200AN, 2200C, 2200M, 2200S | 13 |
| G9 | 2200P, 2200T, 2550M, 2550Q | 16 |

---

## G1: Corporate income peak plus two small sheets

Complexity total: **16**. Forms: **1702MX, 1702RT, 2552, 0605, 2553**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1702MX, 1702RT, 2552, 0605, 2553

## What

Port the print preview for 1702MX, 1702RT, 2552, 0605, 2553 from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1702MX, 1702RT, 2552, 0605, 2553. Their complexity scores are 1702MX 5, 1702RT 5, 2552 4, 0605 1, 2553 1 (total 16).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G2: Individual and corporate income core

Complexity total: **15**. Forms: **1701, 1702EX, 1702Q, 1707A**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1701, 1702EX, 1702Q, 1707A

## What

Port the print preview for 1701, 1702EX, 1702Q, 1707A from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1701, 1702EX, 1702Q, 1707A. Their complexity scores are 1701 5, 1702EX 4, 1702Q 3, 1707A 3 (total 15).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G3: Individual income and capital gains

Complexity total: **16**. Forms: **1700, 1701A, 1701MS, 1701Q, 1706**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1700, 1701A, 1701MS, 1701Q, 1706

## What

Port the print preview for 1700, 1701A, 1701MS, 1701Q, 1706 from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1700, 1701A, 1701MS, 1701Q, 1706. Their complexity scores are 1700 4, 1701A 3, 1701MS 3, 1701Q 3, 1706 3 (total 16).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G4: Transfer, estate and donor taxes

Complexity total: **14**. Forms: **1800, 1801, 2000, 2000OT**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1800, 1801, 2000, 2000OT

## What

Port the print preview for 1800, 1801, 2000, 2000OT from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1800, 1801, 2000, 2000OT. Their complexity scores are 1800 4, 1801 4, 2000 3, 2000OT 3 (total 14).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G5: Withholding annuals and 1602Q

Complexity total: **14**. Forms: **1602Q, 1604C, 1604E, 1604F, 1606**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1602Q, 1604C, 1604E, 1604F, 1606

## What

Port the print preview for 1602Q, 1604C, 1604E, 1604F, 1606 from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1602Q, 1604C, 1604E, 1604F, 1606. Their complexity scores are 1602Q 4, 1604C 2, 1604E 3, 1604F 3, 1606 2 (total 14).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G6: 1601 withholding family

Complexity total: **13**. Forms: **1601C, 1601EQ, 1601FQ, 1600WP, 1603Q**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1601C, 1601EQ, 1601FQ, 1600WP, 1603Q

## What

Port the print preview for 1601C, 1601EQ, 1601FQ, 1600WP, 1603Q from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1601C, 1601EQ, 1601FQ, 1600WP, 1603Q. Their complexity scores are 1601C 3, 1601EQ 3, 1601FQ 3, 1600WP 2, 1603Q 2 (total 13).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G7: 1600PT/VT and small payment forms

Complexity total: **13**. Forms: **1600PT, 1600VT, 0619E, 0619F, 1707**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 1600PT, 1600VT, 0619E, 0619F, 1707

## What

Port the print preview for 1600PT, 1600VT, 0619E, 0619F, 1707 from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 1600PT, 1600VT, 0619E, 0619F, 1707. Their complexity scores are 1600PT 3, 1600VT 3, 0619E 2, 0619F 2, 1707 3 (total 13).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G8: Excise and miscellaneous 2200 forms

Complexity total: **13**. Forms: **2200A, 2200AN, 2200C, 2200M, 2200S**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 2200A, 2200AN, 2200C, 2200M, 2200S

## What

Port the print preview for 2200A, 2200AN, 2200C, 2200M, 2200S from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 2200A, 2200AN, 2200C, 2200M, 2200S. Their complexity scores are 2200A 3, 2200AN 3, 2200C 2, 2200M 3, 2200S 2 (total 13).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

## G9: VAT/percentage and remaining excise

Complexity total: **16**. Forms: **2200P, 2200T, 2550M, 2550Q**.

### Ready-to-file issue body

```markdown
Title: print: native NSH preview sheets for 2200P, 2200T, 2550M, 2550Q

## What

Port the print preview for 2200P, 2200T, 2550M, 2550Q from the HTML/WebView preview to the shared native NSH Canvas sheet renderer landed from #718, with the interactive form guide landed from #784.

The exact forms are: 2200P, 2200T, 2550M, 2550Q. Their complexity scores are 2200P 4, 2200T 4, 2550M 4, 2550Q 4 (total 16).

## Why

The print preview must be native NSH on every platform: no HTML layout engine or WebView in the preview path, while remaining visually identical to what the app prints today. Today's HTML preview is the reference because it already carries corrections the old official PDFs lack.

## Dependencies

- #718 must be reviewed, fixed, merged and released as the shared native sheet base.
- #784 must be reviewed, fixed, merged and released on top of it as the shared form-guide base.
- Open PRs must be cleared and the owner must explicitly start this group.
- Do not split shared parser/canvas code into this issue; use the common module from the base.

## Done when

- Every page of every listed form is rendered by NSH Canvas in the preview, with no preview WebView.
- Every page has side-by-side BEFORE/AFTER proof: BEFORE is today's HTML print preview; AFTER is the NSH Canvas preview. Where the tooling allows, include a pixel diff or overlay and state the tolerance.
- Fonts and sizes match the 2551Q model: Arimo/Tinos registration, exact point geometry, comb slots, baselines, letter spacing, transforms, captions under field values, rules/images/checkbox marks in the frozen order.
- The preview is reactive: edit representative fields on the form page, including comb fields, multi-line fields, money joins, dates, checkboxes/radios and schedule rows, and the open preview updates without reopening it.
- Dynamic rows keep their existing validation and print expansion. Add, edit, delete, validate and print at least the minimum, one-middle and maximum supported row cases for each dynamic path in scope.
- The #784 form guide works on desktop: hovering the preview shows the correct bounding box or boxes; clicking scrolls the form page to the row and focuses/highlights the correct control. Cover union, multi and single target modes where the form uses them.
- `data-overflow-of`, continuation bands, negative comb values, zero/blank rendering and any sheet-specific overlays behave exactly as they do in today's HTML preview.
- No regression to Save as PDF or printing. If those still use the platform web engine after the shared base, prove their output path remains unchanged; do not delete that path in this issue.

## Proof commands

Run in the pinned Ubuntu 24.04 container or the platform required by the shot being captured, with the standard safety environment (`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`):

```sh
cargo test --manifest-path nsh/Cargo.toml -p nsh-app-ebirforms sheetdoc
just nsh-check
just nsh-build
just nsh-test
just nsh-shots <group-or-form-shot-name>   # real-window-capable fleet machine only
```

Also include the focused shot/test file added for this group, the exact before/after image paths, the machine/platform for each image, and the exact commands that produced them.

## Notes

The old HTML/WebView preview deletion is explicitly out of scope. It happens once in the later clean-up PR after all nine groups pass.
```

