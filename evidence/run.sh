#!/usr/bin/env bash
# run.sh mock: the mock account server with made-up mail. Never merged.
set -uo pipefail
OUT=/tmp/tests-1354; mkdir -p "$OUT"; bad=0
step() { local name=$1; shift; echo "::group::$name"; local at=$SECONDS; "$@" > >(tee "$OUT/$name.log") 2>&1 || { bad=1; echo "RED $name"; }; echo "::endgroup::"; echo "$name: $((SECONDS - at)) s" | tee -a "$OUT/times.txt"; }
starts() {
  ./target/debug/mock_account --auto-approve --port 3008 --state /tmp/mock-state --mail-demo dev@buwiz.local &
  local p=$!; sleep 4
  curl -s -o /dev/null -w 'answers with %{http_code}\n' http://127.0.0.1:3008/api/v1/bir/confirmations || { kill $p; return 1; }
  kill $p; wait $p 2>/dev/null; return 0
}
step fmt cargo fmt --all -- --check
step mock cargo test --locked -p bir-core --features mock-account --no-fail-fast mock_account
step sync cargo test --locked -p bir-core --features mock-account --no-fail-fast mail
step build cargo build --locked -p bir-core --features mock-account --bin mock_account
step starts starts
grep -ahE "^test .* FAILED|panicked at|^test result|^error|answers with" "$OUT"/*.log > "$OUT/summary.txt"; cat "$OUT/summary.txt" "$OUT/times.txt" >> "$GITHUB_STEP_SUMMARY"
exit $bad
