#!/usr/bin/env bash
# run.sh pins|ticks|prints|boxes|clippy: one part of the checks of the joined head; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  pins)
    PINS_OUT="$OUT" step pins cargo test --locked -p bir-app-api --features print-oracle --test blank_pins -- --nocapture
    ;;
  ticks)
    step build cargo test --locked -p bir-app-api --lib --no-run
    BIR_TEST_ISOLATED_CHILD=1 step ticks timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 ticks_on_paper whole_texts_on_paper
    step lists cargo test --locked -p bir-app-api --lib -- every_listed_dropdown_choice no_select_offers_template_text
    step clippy cargo clippy --locked -p bir-sheet --all-targets --features convert -- -D warnings
    ;;
  prints)
    EVIDENCE_OUT="$OUT" step prints cargo test --locked -p bir-sheet --lib evidence_prints::
    ;;
  clippy)
    step workspace cargo clippy --locked --workspace -- -D warnings
    step direct cargo clippy --locked -p bir-core --features direct-bir -- -D warnings
    step sheets cargo clippy --locked -p bir-sheet --all-targets --features convert -- -D warnings
    step fmt cargo fmt --all --check
    step mx cargo test --locked -p bir-core --lib -- 1702mx
    ;;
  boxes)
    step boxes cargo test --locked -p bir-sheet --features convert --no-fail-fast --test value_cells_on_drawn_boxes --test p1_generate --test golden_fill --test print_missing_values
    step marks cargo test --locked -p bir-sheet --features convert --lib -- x_mark_tests
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
