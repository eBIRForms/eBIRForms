# 1.0.3 tasks

One file for every task. Read docs/handover/README-1.0.3.md once for context.

**Rules for every machine:**
- When you finish any piece of work, push it right away to its branch.
- Then update this file on branch html-removal/handover:
  1. `git pull`.
  2. Tick your box and add the SHA, the date in UTC and one line of result.
  3. Commit as hexuria noreply with the message `tasks: <task id> done`.
  4. Push.
- If the push is rejected: run `git pull --rebase` (that rebases only your own unpushed commit) and push again. Never force-push.
- Starting a task: change its box to `[~]` and push, so everyone sees who is on it.
- Blocked: write `BLOCKED:` and the reason under the task, then push.

Status marks: [ ] not started · [~] in progress · [x] done · [!] blocked

## Team (update 2026-12-18 02:37 UTC)
- The Devin machines spin-win-1..4 are out of usage. Open tasks move to the Mac sessions (buwiz-com, appstore, playstore), and the conductor verifies them.
- 2026-12-18: the local session workhorse owns html-removal/union-next (build, test, fix, version merge): tasks H1 to H4.

## Team (before)
- Workers: spin-win-2, spin-win-4.
- Verifiers: spin-win-1 checks spin-win-2; spin-win-3 checks spin-win-4.
- A task is done only when its verifier has written PASS under it.

## A. 1.0.3 code (cloud)

### spin-win-2 (verified by spin-win-1)
- [x] W2-1 macos-print-gate review fixes: probe bound and MediaBox/page count; a missing printed_sheet_corner fails closed; placement fields required with a max-min spread check. Branch html-removal/macos-print-gate. (`62e6eb12d91ae5b5d7b2f954d6e9a455e20969c5`, 2026-12-17 UTC — pushed & verified PASS)
  - Verifier (spin-win-1): PASS on 62e6eb12d9 (2026-12-17 UTC) -- probe 1-page A4 MediaBox + |x|<=2.0 / |top_gap|<=15.0 pt bounds, printed_sheet_corner None fails closed, extract_machine_placement requires placement fields + max-min<=0.05 pt spread.
- [x] W2-2 html-removal/ci-win-disk: the Windows NSH build's target dir on D:; justfile NSH_RUN[@] guard; store packages without DEVELOPER_MODE or .env secrets, plus a test. (`61587cf1eeb600cfde8ebf685c048d8f1a3a5018`, 2026-12-17 UTC — pushed & verified PASS)
  - Verifier (spin-win-1): PASS on 61587cf1ee (2026-12-17 UTC) -- e31672304c D:\cargo-targets junction on GitHub-hosted Windows before cache, 03308f049a bash 3.2 set -u guard for NSH_RUN[@]/run_args[@], 61587cf1ee store recipes/PS1/store_gmail.py strip & fail closed on DEVELOPER_MODE/.env leaks.
- [x] W2-3 print-fidelity kind 3: one size per amount row. Continue from html-removal/print-fidelity-k3-wip f2fa0928 and rewrite fill_print_map_contract::right_aligned_amounts_measure_before_encoded_value_padding to the drawn-box fit. (`da5f4135f1afffbd30be62a268458664ac85c9e1`, 2026-12-17 UTC — pushed & verified PASS)
  - Worker (spin-win-2): pushed `da5f4135f1afffbd30be62a268458664ac85c9e1` to `html-removal/print-fidelity` (2026-12-17 UTC) -- rewrote `fill_print_map_contract::right_aligned_amounts_fit_their_drawn_padded_box` (8.62 pt <= drawn box width); full `cargo test --locked -p bir-sheet` (0 failed) + `clippy -- -D warnings` (0 warnings) pass.
  - Verifier (spin-win-1): PASS on da5f4135f1 (2026-12-17 UTC) -- drawn-box amount fit, per-row AmountRow min-size normalization in fill.rs, amount_row_tests across all print_map_samples, fill_print_map_contract pinned to 8.62 pt, golden_fill NATIVE_DEPARTURES pins exact text+size for 2200M/2200P.
- [x] W2-4 Values in Arimo on all 44 forms (owner decision 2026-12-17), with a test and before/after pictures. (`590b922014935e46e9088f29f422fce8aa1b522c`, 2026-12-17 UTC — pushed & verified PASS)
  - Worker (spin-win-2): pushed `590b922014935e46e9088f29f422fce8aa1b522c` to `html-removal/print-fidelity` (2026-12-17 UTC) -- all typed values in `fill`/`band_continuation`/`rule6` use Arimo while static captions keep their face; `values_in_arimo` (44/44 forms), `amount_row_tests` (0 problems), `fill_print_map_contract` (17/17), `golden_fill` (44/44), `bir-sheet --lib` (73/73), `clippy` (0 warnings) PASS; before/after pictures in `docs/handover/pictures/w2-4-arimo-{2200p-p2,1601c-p1}.png`.
  - Verifier (spin-win-1): PASS on 590b922014 (2026-12-17 UTC) -- zero remaining style.face on typed value paths (fill/band_continuation/rule6), values_in_arimo checks all 44 forms + strips + Tinos captions preserved, amount_row/contract/golden_fill updated, and inspected w2-4-arimo-1601c-p1.png + w2-4-arimo-2200p-p2.png (clean Arimo comb centering & uniform 6.98 pt row fit).
- [x] W2-5 The two test hardenings from the kind-2 review (writing_line_values continuation assert; NATIVE_DEPARTURES pins font_size_pt/slots and asserts every entry matched). (`8c8bb2385c5470262e53117273b0fdfa37bf5306`, 2026-12-17 UTC — pushed & verified PASS)
  - Worker (spin-win-2): pushed `8c8bb2385c5470262e53117273b0fdfa37bf5306` to `html-removal/print-fidelity` (2026-12-17 UTC) -- `writing_line_values` asserts 2200M `p2c197` 'SAND AND GRAVEL' reaches 'Entries continued from the form'; `golden_fill` asserts `slots.is_none()` and every `NATIVE_DEPARTURES` entry matched (`writing_line_values` 1/1, `golden_fill` 44/44, clippy 0 warnings).
  - Verifier (spin-win-1): PASS on 8c8bb2385c (2026-12-17 UTC) -- writing_line_values verifies 2200M p2c197 'SAND AND GRAVEL' in 'Entries continued from the form' with non-vacuous guard; golden_fill asserts slots.is_none() and no stale NATIVE_DEPARTURES entries.
- [x] W2-6 print-fidelity kind 4: form text touching or crossing lines (131 hits in 15 forms; see the native check). (`ad52148dbe9595d88bc5f19d589454e1e343731d`, 2026-12-17 UTC — pushed & verified PASS)
  - Worker (spin-win-2): pushed `ad52148dbe9595d88bc5f19d589454e1e343731d` to `html-removal/print-fidelity` (2026-12-17 UTC) -- `clear_captions_from_lines` in `ops.rs` trims peso strike bars (`(P3M)`), clears horizontal descender/ascender hits, and shifts/splits vertical divider hits across all 44 forms without changing `sheets/*.json`; `caption_line_clearance` 48 -> 0 hits across all 44 forms, `contract` 59/59, `pdf` 21/21, `raster` 13/13, `rendered_parity` 1/1, `clippy` 0 warnings PASS; before/after pictures in `docs/handover/pictures/w2-6-k4-{2000ot-item13,2200a-export,1600wp-registered,1701q-p3m}.png`.
  - Verifier (spin-win-1): PASS on ad52148dbe (2026-12-17 UTC) -- clear_captions_from_lines in ops.rs is scoped strictly to static captions before value cells, guarantees termination on multi-column splits, preserves sheets/*.json, caption_line_clearance verifies 0 hits across all 44 forms, and inspected all 4 before/after pictures (1600WP, 1701Q P3M, 2000-OT item 13, 2200A Export/Exempt).
- [x] W2-7 Merge each item that has a PASS into html-removal/union-next (merge commit), verify, push. (`ba07a89806bd42c9fade4b7e44710a60e2995938`, 2026-12-17 UTC — all W2-1..W2-6 merged & pushed)
  - Verifier (spin-win-1): PASS on all three union-next merges -- f55f44ba6b (macos-print-gate 62e6eb12), dfe0e69dce (ci-win-disk 61587cf1), and ba07a89806 (print-fidelity ad52148dbe, 19 files, 0 overlap/dropped/extra) (2026-12-17 UTC).
  - Worker (spin-win-2): merged W2-1 (`macos-print-gate` `62e6eb12`) -> `f55f44ba6bf34b47087106c3af0daab9fe7ad79e`, W2-2 (`ci-win-disk` `61587cf1`) -> `dfe0e69dce2bc2d9f4abe540fa642acfbb82b999`, and W2-3..W2-6 (`print-fidelity` `ad52148dbe`) -> `ba07a89806bd42c9fade4b7e44710a60e2995938` into `html-removal/union-next` (2026-12-17 UTC; `rustfmt --check`, `bir-sheet` clippy 0 warnings, `caption_line_clearance` 1/1, `values_in_arimo` 1/1, `writing_line_values` 1/1, `fill_print_map_contract` 17/17, `contract` 59/59 PASS).

- [~] W2-8 (moved to buwiz-com; finished as part of R8) Owner picture pack for the print fixes (kinds 1-4 and Arimo values), from union-next ba07a898 vs 9ae5f8b8. For each kind: 2-3 spots, each a 600 dpi side-by-side before \| after close-up with the spot boxed, plus one 150 dpi full page with the spots boxed. Push to branch proof-media/print-fidelity-native with an index.md that lists form, page and what changed in plain words.

### spin-win-4 (verified by spin-win-3)
- [x] W4-1 Windows regression on union-next: windows-native-print-gate, the Windows print e2e recipes, and the installer named Buwiz Forms. (`9ae5f8b8b`, 2026-12-17 UTC — gate 124/124 PASS, `tour` 12/12 PASS, `canvas-2550m-suite` 3/3 PASS, `canvas-1701q-suite` recipe `may_scroll` guard only, installer `Buwiz Forms-setup.exe` / `Buwiz Forms 1.0.2` PASS)
  - Verifier (spin-win-3): PASS on 9ae5f8b8b (2026-12-17 02:23 UTC) -- gate 124/124, tour 12/12, canvas-2550m-suite 3/3, Buwiz Forms 1.0.2 installer confirmed; `canvas-1701q-suite.json` lacks a `may_scroll` entry (recipe-only guard, not a print regression).
- [x] W4-2 Merge html-removal/macos-print-fixes 8d5db42c into union-next once spin-win-1's delta review is PASS. (`2ffb1f2215a39d7287d837858cf3cf95d0b2541d`, 2026-12-17 UTC — merged & verified PASS)
  - Worker (spin-win-4): merged `html-removal/macos-print-fixes` (`8d5db42c`) into `html-removal/union-next` -> `2ffb1f2215a39d7287d837858cf3cf95d0b2541d` (2026-12-17 01:10 UTC) -- resolved `nsh/src/print.rs` conflict (dropped obsolete macOS `platform_print` replaced by direct `mac::print_pdf`); `nsh` lib 293/293, `nsh` clippy 0 warnings, `test_e2e.py` 414/414 PASS. Awaiting spin-win-3 PASS.
  - Verifier (spin-win-3): PASS on 2ffb1f2215 (2026-12-17 02:23 UTC) -- verified `nsh/src/print.rs` conflict resolution preserves both sides; `cargo fmt --all --check`, `nsh` + `bir-sheet` clippy (0 warnings), `debug_masking_policy` (1/1), `nsh` lib `--locked` (293/293, 5 ignored), `bir-app-api` lib (1,490/1,490, 6 ignored), `bir-sheet` lib (72/72), and `python -m unittest discover -s scripts/tests` (1,484 OK, 183 skipped) all PASS.
- [x] W4-3 After every union-next push: rerun the Windows gate and print e2e and record the result here. (`ba07a89806`, 2026-12-17 UTC — verified PASS across `2ffb1f221`, `dfe0e69dce`, `ba07a89806`)
  - Worker (spin-win-4): `2ffb1f221` (2026-12-17 01:50 UTC) -- `windows-native-print-gate` 124/124 (305/305 pages, 124/124 PDF-equal, 109/109 wrong-page, 88/88 wrong-form) PASS, `tour` 12/12 PASS, `canvas-2550m-suite` 3/3 PASS.
  - Worker (spin-win-4): `dfe0e69dce` (2026-12-17 02:27 UTC) -- `windows-native-print-gate` 124/124 (305/305 pages, 124/124 PDF-equal, 109/109 wrong-page, 88/88 wrong-form) PASS, `tour` 12/12 PASS, `canvas-2550m-suite` 3/3 PASS.
  - Worker (spin-win-4): `ba07a89806` (2026-12-17 03:05 UTC) -- `windows-native-print-gate` 124/124 (305/305 pages, 124/124 PDF-equal, 109/109 wrong-page, 88/88 wrong-form) PASS, `tour` 12/12 PASS, `canvas-2550m-suite` 3/3 PASS. Awaiting spin-win-3 PASS.
  - Verifier (spin-win-3): PASS on ba07a89806 (2026-12-17 03:09 UTC) -- consistent 124/124 Windows gate + `tour` 12/12 + `canvas-2550m-suite` 3/3 across `2ffb1f221`, `dfe0e69dce`, and `ba07a89806`; independently verified `ba07a89806` with `cargo fmt --all --check`, `nsh` + `bir-sheet` clippy (0 warnings), `debug_masking_policy` (1/1), `nsh` lib `--locked` (293/293, 5 ignored), and `bir-sheet` (`caption_line_clearance` 1/1, `contract` 59/59, `fill_print_map_contract` 17/17, `golden_fill` 2/2, `values_in_arimo` 1/1, `writing_line_values` 1/1) all PASS.
- [x] W4-4 html-removal/retire-oracle-1 (for after 1.0.3: push, don't merge). (`9a9ba510465d285096cdfd8d9f9a2099c5c28200`, 2026-12-17 UTC — pushed & verified PASS)
  - Worker (spin-win-4): pushed `9a9ba510465d285096cdfd8d9f9a2099c5c28200` to `html-removal/retire-oracle-1` (2026-12-17 01:06 UTC) -- deleted `html-candidate-certification.yml`, `ci.yml` freeze-verify, `nsh.yml` blank-oracle pin check, `print-oracle` feature/binary/WKWebView capture, `nsh/src/sheetdoc.rs`, `nsh/canvas-form-tests/`, and legacy candidate cert scripts/tests; `nsh` lib 221/221 + `nsh` clippy 0 warnings + `scripts/tests` 1,375/1,375 (118 skipped) PASS. Awaiting spin-win-3 PASS.
  - Verifier (spin-win-3): PASS on 9a9ba51046 (2026-12-17 01:55 UTC) -- reviewed all modified files (`ci.yml`, `nsh.yml`, `nsh/Cargo.toml`, `nsh/build.rs`, `nsh/src/{lib,print}.rs`, `scripts/ci_plan.py`, `test_ci_plan.py`), zero dangling refs; `cargo fmt --all --check`, `nsh` clippy `--locked` (0 warnings), `nsh` lib `--locked` (221/221, 4 ignored), `debug_masking_policy` (1/1), `cargo test --workspace --locked --no-run`, and `python -m unittest discover -s scripts/tests` (1,375 OK, 178 skipped) all PASS.

- [x] W4-5 (moved to buwiz-com) Run scripts/print_sweep/native_check.py on union-next ba07a898 over all 44 forms, blank and filled samples, every page. Record the counts per check and per form next to the counts in docs/handover/print-fidelity-native-check.md. List every remaining real hit, with a picture of each. (`afae750408` on html-removal/native-check-union-next, pictures `ca432ad403` on proof-media/print-fidelity-native, 2026-12-18 UTC — 44 forms, 91 blank + 214 filled pages; Tinos values 188→0, form text on a line 157→23, text over text 46→4; remaining real hits A–I listed with pictures, largest: 182 amounts left-aligned in right-aligned tables on 10 forms)
- [ ] W4-6 (moved to workhorse as H3) Once C1 is green: merge html-removal/version-1.0.3 e4725c85 into union-next (merge commit), resolve conflicts keeping 1.0.3, verify, push.

### workhorse (local Mac session; verified by GitHub runs and the conductor)
- [x] H1 Build and test union-next 9e893557 on macOS: first `cargo test --locked -p bir-core --lib logging::tests` (confirms the conductor's 9e893557 and reviews its 5-line change), then fmt, clippy, `cargo test --workspace --locked`, the nsh lib tests and `scripts/tests`. Report each failure with the test name and error. (`9e893557b0`, 2026-12-18 UTC — macOS, rustup cargo 1.99.0: logging::tests 45/45 PASS and the exemption reviewed (agreed); `cargo fmt --all --check` clean; `scripts/tests` 1490 run, 2 failures, both fixed in H2 `f591861f41`. The workspace tests, clippy and the nsh lib tests were stopped at the conductor's word (Mac overloaded): GitHub's macOS job covers them on 9e893557, run 50211174113.)
- [~] H2 Fix real failures from H1 or from GitHub's runs: one small commit per fix on html-removal/union-next, pushed at once.
  - `f591861f41` (2026-12-18 UTC): test_e2e.SafetyTests asserts the launch line the nsh-run-agent recipe has since 03308f049 (`exec ${NSH_RUN[@]+"${NSH_RUN[@]}"} nsh run --target`); SafetyTests 30/30 PASS. Pushed to union-next.
- [ ] H3 (was W4-6) After C1 is green: merge html-removal/version-1.0.3 e4725c85 into union-next (merge commit), every version reads 1.0.3 (re-run scripts/set_release_version.py if mixed), verify, push.
- [ ] H4 On the conductor's word: macOS print evidence on the final head (print-apple, print-apple-native, print-mac-guards): screenshots and a recording on branch proof-media/union-next-macos.

### Print consistency round 2 (from the W4-5 recheck; added 2026-12-18 03:07 UTC)
The recheck of union-next ba07a898 (docs/handover/print-fidelity-native-check.md on html-removal/native-check-union-next, section "Recheck on union-next ba07a898"; pictures on proof-media/print-fidelity-native, folder remaining-ba07a898/) lists real hits A to I. The conductor looked at 16 of the pictures and agrees. They are fixed before 1.0.3 merges.
Rules for every item: branch from html-removal/union-next; one commit per item; a test that fails before and passes after; native-check counts before and after; a 600 dpi before | after close-up of each fixed spot (boxed) on proof-media/print-fidelity-native, folder round2/. Nothing else on the page may move: run the whole bir-sheet suite and the native check on all 44 forms, blank and filled. Push each finished item at once and tick it here. The other session verifies (code, tests, pictures) and writes PASS or a fix list under the item. workhorse merges an item into union-next only after its PASS.
- [ ] R1 (buwiz-com; verified by workhorse) A: in one table, amounts sit on the same side of their boxes (182 cells, 10 forms: 1604C, 2200A, 2200C, 2200S, 2200T, 2550Q blank; 1801, 2200M, 2200P, 2550M filled). Branch html-removal/print-fidelity-r2.
- [ ] R2 (buwiz-com; verified by workhorse) I: 1801 continuation page amounts print with thousands separators like the amounts beside them.
- [ ] R3 (buwiz-com; verified by workhorse) G and H: one size and one baseline inside the listed rows (1600WP 15A-15D and the period dates, 2200M page 2, 1701MS, 1706, 2200P Schedule 1, 1600PT rate); the 2200P "Others" code suffix prints at the size and baseline of its prefix. For the 12-digit TIN in the narrow 1600PT/1600VT column: fix it if the column allows, otherwise say why and leave it for the owner's yes.
- [~] R4 (workhorse; verified by buwiz-com) B: the 2200AN "Others (specify)" tax code box prints the code once; an empty row prints only the form's own "XG". Branch html-removal/print-fidelity-r2b.
- [~] R5 (workhorse; verified by buwiz-com) C: 1702MX Schedule 6: the row number stands clear of the typed description, and "Legal Basis" shares the description's baseline.
- [~] R6 (workhorse; verified by buwiz-com) E: the peso sign's strike crosses the stem of its P and touches no other character (1701A pages 1-2, 1701Q pages 1-2, six places; check every other form that prints the sign).
- [~] R7 (workhorse; verified by buwiz-com) F and D: 1801 page 1 X marks sit inside their boxes, centred; 2200T page 1 contact number and e-mail characters sit in the middle of their boxes.
- [~] R10 (workhorse fixes; buwiz-com finds and verifies; added 2026-12-18 03:10 UTC) The caption pass of kind 4 (ops.rs, ad52148db) keeps captions clear of thick rules too (1.3 to 4.5 pt), not only thin lines. Known: 2550M page 1 "Part III Details of Payment" heading now runs into the thick rule above it and the "Drawee Bank/ Agency" lines are pushed together; 2200A page 2 "Export/Exempt" starts exactly on its column line. buwiz-com adds a thick-rule test to native_check.py, runs it on all 44 forms and lists every hit with pictures; workhorse fixes the pass (same code as R6) so that no caption moves into another line or caption.
- [ ] R8 (buwiz-com) After R1 to R7 and R10 are merged: rerun the native check on the new union-next head and add the counts to the doc; then the owner picture pack W2-8 covers kinds 1-4, Arimo and R1 to R7 in one pack.
- [~] R9 (workhorse) Merge html-removal/native-check-union-next (doc and checker) into union-next together with the first R item.

### Verifiers
- [x] V1 spin-win-1: macos-print-fixes delta d43d320c..8d5db42c, then each W2 item as it lands. (`ba07a89806`, 2026-12-17 UTC -- all W2-1..W2-7 and macos-print-fixes verified PASS)
  - macos-print-fixes d43d320c..8d5db42c: PASS (2026-12-17 UTC) -- print.rs clippy let-chain, print-mac-guards mock account + locked window-plane checks + $owner_pin unlock, runner.py --device-root/E2E_AGENTS_DIR confinement & default preservation.
  - W2-1 (62e6eb12d9): PASS; W2-2 (61587cf1ee): PASS; W2-3 (da5f4135f1): PASS; W2-4 (590b922014): PASS; W2-5 (8c8bb2385c): PASS; W2-6 (ad52148dbe): PASS; W2-7 merges (f55f44ba6b, dfe0e69dce, ba07a89806): PASS (2026-12-17 UTC). All V1 items complete.
- [x] V3 spin-win-3: the print-fidelity 6cbb374c merge into union-next (finish and report), then each W4 item as it lands. (`ba07a89806`, 2026-12-17 UTC -- print-fidelity merge + all W4-1..W4-4 verified PASS)
  - [x] print-fidelity 6cbb374c merged into html-removal/union-next -> `76eaeeaf` (2026-12-17 00:46 UTC): clean merge; fmt, bir-sheet/nsh clippy, debug_masking_policy (1/1), bir-sheet --features convert (all 24 targets passed except rendered_parity missing pdftoppm), nsh lib (290/290) PASS.
  - W4-1 (`9ae5f8b8b`): PASS; W4-2 (`2ffb1f2215`): PASS; W4-3 (`ba07a89806`): PASS; W4-4 (`9a9ba51046`): PASS (2026-12-17 03:09 UTC). All V3 items complete.

### Conductor (needs GitHub runs)
- [~] C1 union-next green on Linux, Windows and macOS (test/all/union-next).
  - 2026-12-18 02:40 UTC: the run on ba07a898 failed one test, bir-core logging::tests::tracing_macros_never_interpolate_a_raw_tin, on nsh/src/bin/macos-print-gate.rs lines 432 and 471 (stderr names the sample). Fix `9e893557` on union-next adds the gate tool to the policy's exempt list. Re-running on 9e893557: runs 50211174113, 50211174180.
  - 2026-12-18 04:33 UTC: runs on 9e893557 ended. NSH app 50211174180: GREEN on Linux, Windows and macOS (all shards; the Windows build passes with the ci-win-disk fix). CI 50211174113: workspace tests red on all three systems with the same four tests and nothing else: 2 in scripts/tests test_e2e.SafetyTests (fixed by workhorse in `f591861f41`), bir-sheet ops::raster_invariance_tests::reordered_rules_print_the_same_ink_as_sheet_order (1701 peso strike; fixed with R6), bir-sheet tests/rule6_specify_bands every_committed_rule6_field_matches_the_oracle_page (1603Q line break in Arimo; pinned as a native departure by workhorse). Next run: when those two land on union-next.
- [x] C2 Re-run the macOS print gate after W2-1 (test/macos-gate/union-next).
  - 2026-12-18 02:56 UTC: run 50208434484 on ba07a898 is green: 124/124 samples (44 blank, 80 filled), 305/305 pages, 124/124 PDFs byte-equal, wrong-page controls 109/109 rejected, wrong-form controls 88/88 rejected; machine placement x=0.125 pt, top_gap=-11.250 pt. Run it once more on the final head (after H3).
- [ ] C3 version-1.0.3 e4725c85 merges after C1; then the union PR into feat/html-removal; then ONE squash to main.

## B. Paused (owner only: needs the owner's accounts or Mac)
- [!] Mac App Store 1.0.2: build, TestFlight upload, walkthrough video, notes, reply (appstore; local notes).
- [!] Google Play / Microsoft Store 1.0.2 submissions.
- [!] Mac/iOS/Android device test runs (Mac sessions; handover docs on html-removal/handover-apple and html-removal/handover-android).
- [!] Mail move to wasi-mailer (buwiz-com, queued).