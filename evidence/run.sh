#!/usr/bin/env bash
# run.sh assist|core: the assistant's answers of every form, 1701-MS above all. Never merged.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  sheet)
    step fmt cargo fmt --all -- --check
    step lines cargo test --locked -p bir-sheet --lib -- a_section_ends_on_one_line no_line_across_a_page every_frame_closes line_weight double_edge --nocapture
    step sheet cargo test --locked -p bir-sheet --features convert --no-fail-fast
    ;;
  print)
    step print cargo test --locked -p bir-print --no-fail-fast
    step rows cargo test --locked -p bir-app-api --lib -- printed_rows print_sheet print_fonts 1602q
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
