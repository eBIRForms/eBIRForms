#!/usr/bin/env bash
# run.sh core|app|sheet: one part of the checks of the joined mail head; what it found goes to /tmp/tests-1354.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
case $1 in
  core)
    step fmt cargo fmt --all -- --check
    step submit cargo test --locked -p bir-submit --no-fail-fast
    step core cargo test --locked -p bir-core --no-fail-fast
    step clippy cargo clippy --locked --workspace -- -D warnings
    step clippy-direct cargo clippy --locked -p bir-core --features direct-bir -- -D warnings
    ;;
  app)
    step mail cargo test --locked -p bir-app-api --lib -- mail_module account_confirmations_module dashboard_module send_state client_scope bir_module confirmation_owner
    step app timeout 5400 cargo test --locked -p bir-app-api --lib
    ;;
  sheet)
    step sheet cargo test --locked -p bir-sheet --features convert --no-fail-fast --test flow
    ;;
esac
grep -ahE "^test .* FAILED|panicked at|^test result|^error" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
