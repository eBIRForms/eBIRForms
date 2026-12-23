#!/usr/bin/env bash
# run.sh texts|app|clippy|oldprint|sheets|pins: one part of the tests of #1354; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  texts)
    step build cargo test --locked -p bir-app-api --lib --no-run
    BIR_TEST_ISOLATED_CHILD=1 step texts timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 whole_texts_on_paper
    BIR_TEST_ISOLATED_CHILD=1 step ticks timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 ticks_on_paper print_boxes_match print_box_rects_match
    ;;
  app)
    step app timeout 3000 cargo test --locked -p bir-app-api --lib -- --skip ticks_on_paper
    ;;
  clippy)
    step fmt cargo fmt --all --check
    step clippy cargo clippy --locked --workspace -- -D warnings
    step sheets cargo clippy --locked -p bir-sheet --all-targets --features convert -- -D warnings
    ;;
  oldprint)
    step again cargo test --locked -p bir-print --features print-oracle --lib -- long_text_prints_as_pinned_on_every_sheet fitting_text_prints_as_before_on_every_sheet fitting_band_prints_as_at_dcc6386a_on_every_sheet every_band_box_prints_as_at_dcc6386a
    step core cargo test --locked -p bir-core --lib -- form_2200 excise_places form_1702q form_1701 form_0605 print_map
    ;;
  sheets)
    EVIDENCE_OUT="$OUT" step prints cargo test --locked -p bir-sheet --lib evidence_prints::
    EVIDENCE_OUT=/tmp/prints-again step sheet cargo test --locked -p bir-sheet --no-fail-fast
    step generate cargo test --locked -p bir-sheet --features convert --test p1_generate
    ;;
  pins)
    PINS_OUT="$OUT" step pins cargo test --locked -p bir-app-api --features print-oracle --test blank_pins -- --nocapture
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
