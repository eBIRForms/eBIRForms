#!/usr/bin/env bash
# run.sh core|api: the calendar, Home and New return of every form. Never merged.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  core)
    step fmt cargo fmt --all -- --check
    step core cargo test --locked -p bir-core
    step clippy cargo clippy --locked -p bir-core --all-targets -- -D warnings
    ;;
  api)
    step api cargo test --locked -p bir-app-api --features agent --lib
    step clippy cargo clippy --locked -p bir-app-api --features agent --all-targets -- -D warnings
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
