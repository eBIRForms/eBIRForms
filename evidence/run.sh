#!/usr/bin/env bash
# run.sh core|left|ticks|app: one part of the checks of the joined head; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
# The tests of my three files draw no remark of clippy; other files of the crate have old ones.
own_files() {
  local log=$OUT/remarks.txt own='^ *--> crates/bir-app-api/src/screen_form_module/tests/(ticks_on|emptied_boxes_on|whole_texts_on)_paper'
  cargo clippy --locked -p bir-app-api --lib --tests > "$log" 2>&1; local code=$?
  cat "$log"
  [ $code = 0 ] && ! grep -qE "$own" "$log"
}
case $1 in
  core)
    step fmt cargo fmt --all -- --check
    step core cargo test --locked -p bir-core --lib -- 1701 1702mx
    step clippy cargo clippy --locked --workspace -- -D warnings
    step clippy-direct cargo clippy --locked -p bir-core --features direct-bir -- -D warnings
    ;;
  left)
    BIR_TEST_ISOLATED_CHILD=1 step left timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture emptied_boxes_on_paper
    ;;
  ticks)
    BIR_TEST_ISOLATED_CHILD=1 step ticks timeout 2400 cargo test --locked -p bir-app-api --lib -- --nocapture --test-threads=2 ticks_on_paper whole_texts_on_paper
    step tests-clippy own_files
    ;;
  sheets)
    step sheets cargo test --locked -p bir-sheet --features convert --no-fail-fast --test golden_fill --test print_missing_values --test fill_print_map_contract --test official_samples_print_parity
    step core-all cargo test --locked -p bir-core --no-fail-fast
    ;;
  app)
    step named cargo test --locked -p bir-app-api --lib -- p4_14_no_new_return_lists_a_note_shown_always check_refuses_a_negative_where_the_official_page_takes_no_minus
    step app timeout 4800 cargo test --locked -p bir-app-api --lib -- --skip emptied_boxes_on_paper --skip ticks_on_paper --skip whole_texts_on_paper
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
