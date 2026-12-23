#!/usr/bin/env bash
# run.sh texts|oldprint|sheets|pins: one part of the tests of #1354; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  texts)
    step build cargo test --locked -p bir-app-api --lib --no-run
    BIR_TEST_ISOLATED_CHILD=1 step texts timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 whole_texts_on_paper
    ;;
  oldprint)
    P="cargo test --locked -p bir-print --features print-oracle --lib --"
    step build cargo test --locked -p bir-print --features print-oracle --lib --no-run
    BIR_PRINT_BLESS_OVERFLOW=1 step bless-long $P long_text_prints_as_pinned_on_every_sheet
    BIR_PRINT_BLESS_FITTING=1 step bless-fitting $P fitting_text_prints_as_before_on_every_sheet fitting_band_prints_as_at_dcc6386a_on_every_sheet every_band_box_prints_as_at_dcc6386a
    git add -A crates; git diff --cached --binary > "$OUT/oldprint.patch"; git diff --cached --stat
    step again $P long_text_prints_as_pinned_on_every_sheet fitting_text_prints_as_before_on_every_sheet fitting_band_prints_as_at_dcc6386a_on_every_sheet every_band_box_prints_as_at_dcc6386a
    ;;
  sheets)
    EVIDENCE_OUT="$OUT" step sheet cargo test --locked -p bir-sheet --no-fail-fast
    step generate cargo test --locked -p bir-sheet --features convert --test p1_generate
    ;;
  pins)
    PINS_OUT="$OUT" step pins cargo test --locked -p bir-app-api --features print-oracle --test blank_pins -- --nocapture
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
