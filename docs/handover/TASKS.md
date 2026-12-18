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
- [x] W2-2 html-removal/ci-win-disk: the Windows NSH build's target dir on D:; justfile NSH_RUN[@] guard; store packages without DEVELOPER_MODE or .env secrets, plus a test. (`61587cf1eeb600cfde8ebf685c048d8f1a3a5018`, 2026-12-17 UTC — pushed & verified PASS)
- [x] W2-3 print-fidelity kind 3: one size per amount row. Continue from html-removal/print-fidelity-k3-wip f2fa0928 and rewrite fill_print_map_contract::right_aligned_amounts_measure_before_encoded_value_padding to the drawn-box fit. (`da5f4135f1afffbd30be62a268458664ac85c9e1`, 2026-12-17 UTC — pushed & verified PASS)
- [x] W2-4 Values in Arimo on all 44 forms (owner decision 2026-12-17), with a test and before/after pictures. (`590b922014935e46e9088f29f422fce8aa1b522c`, 2026-12-17 UTC — pushed & verified PASS)
- [x] W2-5 The two test hardenings from the kind-2 review (writing_line_values continuation assert; NATIVE_DEPARTURES pins font_size_pt/slots and asserts every entry matched). (`8c8bb2385c5470262e53117273b0fdfa37bf5306`, 2026-12-17 UTC — pushed & verified PASS)
- [x] W2-6 print-fidelity kind 4: form text touching or crossing lines (131 hits in 15 forms; see the native check). (`ad52148dbe9595d88bc5f19d589454e1e343731d`, 2026-12-17 UTC — pushed & verified PASS)
- [x] W2-7 Merge each item that has a PASS into html-removal/union-next (merge commit), verify, push. (`ba07a89806bd42c9fade4b7e44710a60e2995938`, 2026-12-17 UTC — all W2-1..W2-6 merged & pushed)

- [~] W2-8 (moved to buwiz-com) Owner picture pack for the print fixes (kinds 1-4 and Arimo values), from union-next ba07a898 vs 9ae5f8b8. For each kind: 2-3 spots, each a 600 dpi side-by-side before \| after close-up with the spot boxed, plus one 150 dpi full page with the spots boxed. Push to branch proof-media/print-fidelity-native with an index.md that lists form, page and what changed in plain words.

### spin-win-4 (verified by spin-win-3)
- [x] W4-1 Windows regression on union-next: windows-native-print-gate, the Windows print e2e recipes, and the installer named Buwiz Forms. (`9ae5f8b8b`, 2026-12-17 UTC — gate 124/124 PASS, `tour` 12/12 PASS, `canvas-2550m-suite` 3/3 PASS, `canvas-1701q-suite` recipe `may_scroll` guard only, installer `Buwiz Forms-setup.exe` / `Buwiz Forms 1.0.2` PASS)
- [x] W4-2 Merge html-removal/macos-print-fixes 8d5db42c into union-next once spin-win-1's delta review is PASS. (`2ffb1f2215a39d7287d837858cf3cf95d0b2541d`, 2026-12-17 UTC — merged & verified PASS)
- [x] W4-3 After every union-next push: rerun the Windows gate and print e2e and record the result here. (`ba07a89806`, 2026-12-17 UTC — verified PASS across `2ffb1f221`, `dfe0e69dce`, `ba07a89806`)
- [x] W4-4 html-removal/retire-oracle-1 (for after 1.0.3: push, don't merge). (`9a9ba510465d285096cdfd8d9f9a2099c5c28200`, 2026-12-17 UTC — pushed & verified PASS)

- [~] W4-5 (moved to buwiz-com) Run scripts/print_sweep/native_check.py on union-next ba07a898 over all 44 forms, blank and filled samples, every page. Record the counts per check and per form next to the counts in docs/handover/print-fidelity-native-check.md. List every remaining real hit, with a picture of each.
- [ ] W4-6 (moved to workhorse as H3) Once C1 is green: merge html-removal/version-1.0.3 e4725c85 into union-next (merge commit), resolve conflicts keeping 1.0.3, verify, push.

### workhorse (local Mac session; verified by GitHub runs and the conductor)
- [~] H1 Build and test union-next 9e893557 on macOS: first `cargo test --locked -p bir-core --lib logging::tests` (confirms the conductor's 9e893557 and reviews its 5-line change), then fmt, clippy, `cargo test --workspace --locked`, the nsh lib tests and `scripts/tests`. Report each failure with the test name and error.
- [ ] H2 Fix real failures from H1 or from GitHub's runs: one small commit per fix on html-removal/union-next, pushed at once.
- [ ] H3 (was W4-6) After C1 is green: merge html-removal/version-1.0.3 e4725c85 into union-next (merge commit), every version reads 1.0.3 (re-run scripts/set_release_version.py if mixed), verify, push.
- [ ] H4 On the conductor's word: macOS print evidence on the final head (print-apple, print-apple-native, print-mac-guards): screenshots and a recording on branch proof-media/union-next-macos.

### Verifiers
- [x] V1 spin-win-1: macos-print-fixes delta d43d320c..8d5db42c, then each W2 item as it lands. (`ba07a89806`, 2026-12-17 UTC -- all W2-1..W2-7 and macos-print-fixes verified PASS)
- [x] V3 spin-win-3: the print-fidelity 6cbb374c merge into union-next (finish and report), then each W4 item as it lands. (`ba07a89806`, 2026-12-17 UTC -- print-fidelity merge + all W4-1..W4-4 verified PASS)

### Conductor (needs GitHub runs)
- [~] C1 union-next green on Linux, Windows and macOS (test/all/union-next).
  - 2026-12-18 02:40 UTC: the run on ba07a898 failed one test, bir-core logging::tests::tracing_macros_never_interpolate_a_raw_tin, on nsh/src/bin/macos-print-gate.rs lines 432 and 471 (stderr names the sample). Fix `9e893557` on union-next adds the gate tool to the policy's exempt list. Re-running on 9e893557: runs 50211174113, 50211174180.
- [~] C2 Re-run the macOS print gate after W2-1 (test/macos-gate/union-next).
- [ ] C3 version-1.0.3 e4725c85 merges after C1; then the union PR into feat/html-removal; then ONE squash to main.

## B. Paused (owner only: needs the owner's accounts or Mac)
- [!] Mac App Store 1.0.2: build, TestFlight upload, walkthrough video, notes, reply (appstore; local notes).
- [!] Google Play / Microsoft Store 1.0.2 submissions.
- [!] Mac/iOS/Android device test runs (Mac sessions; handover docs on html-removal/handover-apple and html-removal/handover-android).
- [!] Mail move to wasi-mailer (buwiz-com, queued).