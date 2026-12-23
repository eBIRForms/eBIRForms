#!/usr/bin/env bash
# run.sh assist|core: the assistant's answers of every form, 1701-MS above all. Never merged.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  assist)
    step copied cargo test --locked -p bir-app-api --features agent --lib -- copied_answers 1701ms
    step agent cargo test --locked -p bir-app-api --features agent --lib -- agent:: bir_module annual_individual gated_rows asked_boxes
    ;;
  core)
    step fmt cargo fmt --all -- --check
    step core cargo test --locked -p bir-core --lib -- forms::agent form_1701ms
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
