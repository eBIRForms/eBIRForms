# Windows proof, round-2 review fixes — PR #716 (print preview)

App 96f57eaf, gpui-agent-cli 0.5.0, host desktop windows. Commit under test: 96f57eaf55565dc0ddb632efad578d2c700ea84f (proof-review/1160-fixes).

## Driver suites (as committed, wide window 850x625 set through the driver's viewport op, theme verified "system" through the driver before the runs)

| suite | result |
|---|---|
| p716-suite | 5 pass |
| p718-suite | 2 pass |
| p716-other-suite | 2 pass |

p716-suite notes: the first three attempts stopped at key-100 with `keybinding_unavailable: app not focused` — the app's window never held the OS foreground (a foreign window did: first Docker Desktop, then Chrome). The app was brought to the front by window management (no input into the app) and the suite then passed as committed, 5 of 5. This is a machine-state condition, not a code regression: the same flake appeared once in round 1 and passed on a plain re-run there.

## Totals of steps 1-3

1. cargo test --locked --manifest-path nsh/Cargo.toml --no-fail-fast: 214 passed, 0 failed, 2 ignored over all binaries. sheetdoc::tests::a_caption_or_field_with_no_place_on_a_page_is_reported_unread, print::tests::only_a_form_the_canvases_draw_is_parsed_for_them and print::tests::a_document_the_canvases_cannot_draw_whole_comes_without_sheets all ran and passed.
2. nsh check -v: no type errors. nsh build: clean. No warning beyond the known ones of main (the unused patch notes, the bir-core doc-comment and field-never-read pair, the imap-proto future-incompat note, the three profile-spec mismatches).
3. Headless, one run per file, passed of total: focusBridge.test.ts 6/6, session.test.ts 32/32 (incl. "Form guide: the preview a sample's Print opened is the page's only while the page shows that sample"), SheetCanvas.test.ts 7/7, print.test.tsx 7/7, PreviewWindow.test.tsx 17/17, FormPagePreviewClick.test.tsx 8/8.
