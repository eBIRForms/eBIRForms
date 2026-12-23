#!/usr/bin/env bash
# run.sh core|left|before|ticks|all: one part of the checks of the printed 1701; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
api() { cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 "$@"; }
case $1 in
  core)
    step core cargo test --locked -p bir-core --lib -- 1701
    step clippy cargo clippy --locked --workspace -- -D warnings
    ;;
  left)
    BIR_TEST_ISOLATED_CHILD=1 step left timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture emptied_boxes_on_paper
    ;;
  before)
    git apply -R evidence/repair.patch
    BIR_TEST_ISOLATED_CHILD=1 step before timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture emptied_boxes_on_paper
    ;;
  ticks)
    BIR_TEST_ISOLATED_CHILD=1 step ticks timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 ticks_on_paper whole_texts_on_paper
    step tests-clippy cargo clippy --locked -p bir-app-api --lib --tests -- -D warnings
    ;;
  all)
    step core-all cargo test --locked -p bir-core --lib
    step api-all timeout 4800 cargo test --locked -p bir-app-api --lib -- --skip emptied_boxes_on_paper --skip ticks_on_paper
    step sheets cargo test --locked -p bir-sheet --features convert --no-fail-fast --test golden_fill --test print_missing_values --test fill_print_map_contract --test official_samples_print_parity
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
