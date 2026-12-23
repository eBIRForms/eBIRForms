#!/usr/bin/env bash
# run.sh assist|core: the assistant's answers of every form, 1701-MS above all. Never merged.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  mail)
    step fmt cargo fmt --all -- --check
    step mail cargo test --locked -p bir-app-api --features agent --lib -- mail_module dashboard_module account_confirmations_module send_state client_scope
    step clippy cargo clippy --locked -p bir-app-api --features agent --all-targets -- -D warnings
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
