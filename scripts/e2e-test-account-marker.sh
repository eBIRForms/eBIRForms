#!/usr/bin/env bash
# Validate the per-run file token that proves --accounts test was launched by scripts/e2e/runner.py.
# The recipe executes this after just has loaded .env; a marker named in .env is refused even when it matches.
set -euo pipefail

reported=0
refuse() {
  reported=1
  echo "nsh-run-agent: $1" >&2
  exit 1
}
trap 'status=$?; if [ "$status" -ne 0 ] && [ "$reported" -eq 0 ]; then echo "nsh-run-agent: the test-account runner marker check failed before it could name the refusal" >&2; fi' EXIT

bash_path() {
  if command -v cygpath >/dev/null 2>&1 && [ -n "$1" ]; then
    cygpath -u "$1"
  else
    printf '%s\n' "$1"
  fi
}

for marker_name in E2E_ACCOUNTS_TEST_RUN_DIR E2E_ACCOUNTS_TEST_RUNNER_FILE E2E_ACCOUNTS_TEST_RUNNER_TOKEN; do
  if [ -f .env ] && grep -Eq "^[[:space:]]*(export[[:space:]]+)?${marker_name}[[:space:]]*=" .env; then
    refuse "$marker_name is in .env; only the e2e runner's per-run marker may enable --accounts test"
  fi
done

: "${E2E_ACCOUNTS_TEST_RUN_DIR:?nsh-run-agent: --accounts test must be launched by the e2e runner}" \
  "${E2E_ACCOUNTS_TEST_RUNNER_FILE:?nsh-run-agent: --accounts test must be launched by the e2e runner}" \
  "${E2E_ACCOUNTS_TEST_RUNNER_TOKEN:?nsh-run-agent: --accounts test must be launched by the e2e runner}"

E2E_ACCOUNTS_TEST_RUN_DIR="$(bash_path "$E2E_ACCOUNTS_TEST_RUN_DIR")" || refuse "the test-account run folder path could not be normalized"
E2E_ACCOUNTS_TEST_RUNNER_FILE="$(bash_path "$E2E_ACCOUNTS_TEST_RUNNER_FILE")" || refuse "the test-account runner marker path could not be normalized"

[ -f "$E2E_ACCOUNTS_TEST_RUNNER_FILE" ] || refuse "the test-account runner marker file does not exist"
[ -r "$E2E_ACCOUNTS_TEST_RUNNER_FILE" ] || refuse "the test-account runner marker file is not readable"
test_run_dir="$(CDPATH= cd -P "$E2E_ACCOUNTS_TEST_RUN_DIR" 2>/dev/null && pwd -P)" || refuse "the test-account run folder does not exist"
marker_dir="$(CDPATH= cd -P "$(dirname "$E2E_ACCOUNTS_TEST_RUNNER_FILE")" 2>/dev/null && pwd -P)" || refuse "the test-account runner marker folder does not exist"
marker_canonical="$marker_dir/$(basename "$E2E_ACCOUNTS_TEST_RUNNER_FILE")"
case "$marker_canonical" in
  "$test_run_dir"/*) ;;
  *) refuse "the test-account runner marker is outside its run folder" ;;
esac
marker_token="$(cat "$E2E_ACCOUNTS_TEST_RUNNER_FILE" 2>/dev/null)" || refuse "the test-account runner marker could not be read"
marker_token="${marker_token%$'\r'}"
[ "$marker_token" = "$E2E_ACCOUNTS_TEST_RUNNER_TOKEN" ] || refuse "the test-account runner marker does not match"
