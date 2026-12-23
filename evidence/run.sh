#!/usr/bin/env bash
# run.sh texts|app|sheets|core: one part of the tests of #1354; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  texts)
    step build cargo test --locked -p bir-app-api --lib --no-run
    BIR_TEST_ISOLATED_CHILD=1 step texts timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 whole_texts_on_paper
    step near timeout 1500 cargo test --locked -p bir-app-api --lib --no-fail-fast -- print_key_sources as_needed income_q asked_boxes dst_pt_vat fits_whole long_ whole
    step fixtures cargo test --locked -p bir-app-api --lib -- --ignored write_print_input_fixtures
    git add -A crates scripts; git diff --cached --binary > "$OUT/fixtures.patch"; git diff --cached --stat
    ;;
  prints)
    EVIDENCE_OUT="$OUT" step prints cargo test --locked -p bir-sheet --lib evidence_prints::
    step generate cargo test --locked -p bir-sheet --features convert --test p1_generate
    ;;
  app)
    step fixtures cargo test --locked -p bir-app-api --lib -- --ignored write_print_input_fixtures
    step app cargo test --locked -p bir-app-api --no-fail-fast
    ;;
  sheets)
    step goldens env BIR_SHEET_GOLDEN_UPDATE=1 cargo test --locked -p bir-sheet --test golden_fill -- html_oracle_goldens_are_current
    git add -A crates; git diff --cached --binary > "$OUT/goldens.patch"; git diff --cached --stat
    EVIDENCE_OUT="$OUT" step prints cargo test --locked -p bir-sheet --lib evidence_prints::
    EVIDENCE_OUT=/tmp/prints-again step sheet cargo test --locked -p bir-sheet --no-fail-fast
    step generate cargo test --locked -p bir-sheet --features convert --test p1_generate
    ;;
  core)
    step core cargo test --locked -p bir-core --no-fail-fast
    step print cargo test --locked -p bir-print --features print-oracle --no-fail-fast
    step clippy cargo clippy --locked --workspace -- -D warnings
    step clippy-tests cargo clippy --locked -p bir-sheet --all-targets -- -D warnings
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
