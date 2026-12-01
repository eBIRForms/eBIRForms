#!/usr/bin/env bash
# Validate the per-run file token that proves --accounts test was launched by scripts/e2e/runner.py.
# The recipe executes this after just has loaded .env; a marker named in .env is refused even when it matches.
set -euo pipefail

refuse() {
  echo "nsh-run-agent: $1" >&2
  exit 1
}

for marker_name in E2E_ACCOUNTS_TEST_RUN_DIR E2E_ACCOUNTS_TEST_RUNNER_FILE E2E_ACCOUNTS_TEST_RUNNER_TOKEN; do
  if [ -f .env ] && grep -Eq "^[[:space:]]*(export[[:space:]]+)?${marker_name}[[:space:]]*=" .env; then
    refuse "$marker_name is in .env; only the e2e runner's per-run marker may enable --accounts test"
  fi
done

: "${E2E_ACCOUNTS_TEST_RUN_DIR:?nsh-run-agent: --accounts test must be launched by the e2e runner}" \
  "${E2E_ACCOUNTS_TEST_RUNNER_FILE:?nsh-run-agent: --accounts test must be launched by the e2e runner}" \
  "${E2E_ACCOUNTS_TEST_RUNNER_TOKEN:?nsh-run-agent: --accounts test must be launched by the e2e runner}"
[ -f "$E2E_ACCOUNTS_TEST_RUNNER_FILE" ] || refuse "the test-account runner marker file does not exist"
test_run_dir="$(CDPATH= cd -P "$E2E_ACCOUNTS_TEST_RUN_DIR" 2>/dev/null && pwd -P)" || refuse "the test-account run folder does not exist"
marker_dir="$(CDPATH= cd -P "$(dirname "$E2E_ACCOUNTS_TEST_RUNNER_FILE")" 2>/dev/null && pwd -P)" || refuse "the test-account runner marker folder does not exist"
marker_canonical="$marker_dir/$(basename "$E2E_ACCOUNTS_TEST_RUNNER_FILE")"
case "$marker_canonical" in
  "$test_run_dir"/*) ;;
  *) refuse "the test-account runner marker is outside its run folder" ;;
esac
[ "$(cat "$E2E_ACCOUNTS_TEST_RUNNER_FILE")" = "$E2E_ACCOUNTS_TEST_RUNNER_TOKEN" ] || refuse "the test-account runner marker does not match"
