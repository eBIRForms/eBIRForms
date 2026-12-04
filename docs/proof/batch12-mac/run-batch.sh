#!/usr/bin/env bash
set -u

REPO=$HOME/repos/ebirforms-batch12
ROOT=$HOME/proofs/batch12-mac
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export NSH_TOOLS=$HOME/BuwizNsh/tools-88
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
unset BIR_AUTH_BYPASS

mkdir -p "$ROOT/checks" "$ROOT/unit" "$ROOT/logs"
cd "$REPO" || exit 2

run_check() {
  local pr=$1 suite=$2
  local log="$ROOT/checks/${pr}-${suite}.log"
  echo "=== $(date -u +%FT%TZ) check $pr $suite ===" | tee -a "$ROOT/logs/batch.log"
  just e2e check "$suite" >"$log" 2>&1
  echo $? >"$log.exit"
}

run_unit() {
  local pr=$1
  local log="$ROOT/unit/${pr}-unittest.log"
  echo "=== $(date -u +%FT%TZ) unit $pr ===" | tee -a "$ROOT/logs/batch.log"
  python3 -m unittest discover -s scripts/tests >"$log" 2>&1
  echo $? >"$log.exit"
}

run_e2e() {
  local pr=$1 suite=$2 target=$3 rep=$4 sendflag=$5
  local out="$ROOT/$pr/$suite/$target/run$rep"
  local console="$ROOT/$pr/$suite/$target/run$rep.console.log"
  mkdir -p "$(dirname "$out")"
  echo "=== $(date -u +%FT%TZ) e2e $pr $suite $target run$rep ===" | tee -a "$ROOT/logs/batch.log"
  if [ "$sendflag" = yes ]; then
    just e2e "$target" "$suite" --accounts mock --allow-send --out "$out" >"$console" 2>&1
  else
    just e2e "$target" "$suite" --accounts mock --out "$out" >"$console" 2>&1
  fi
  local rc=$?
  echo "$rc" >"${out}.exitcode"
  echo "=== $(date -u +%FT%TZ) done rc=$rc $pr $suite $target run$rep ===" | tee -a "$ROOT/logs/batch.log"
}

# PR #1122 at eab4fd8f3359acd063fcf4a78cfc0240d652b547.
git checkout --detach eab4fd8f3359acd063fcf4a78cfc0240d652b547 >>"$ROOT/logs/batch.log" 2>&1 || exit 3
run_check pr1122 client-handoff
run_check pr1122 owner-return-handoff
run_unit pr1122
for suite in client-handoff owner-return-handoff; do
  for target in macos ios; do
    for rep in 1 2 3; do
      run_e2e pr1122 "$suite" "$target" "$rep" no
    done
  done
done

# PR #1077 at c80cebbc60cf286388b7274e2959af2fd0f9bc7d.
git checkout --detach c80cebbc60cf286388b7274e2959af2fd0f9bc7d >>"$ROOT/logs/batch.log" 2>&1 || exit 4
run_check pr1077 527-server-ended-gate
run_check pr1077 527-server-ended-positive
run_unit pr1077
for suite in 527-server-ended-gate 527-server-ended-positive; do
  for target in macos ios; do
    for rep in 1 2 3; do
      run_e2e pr1077 "$suite" "$target" "$rep" yes
    done
  done
done

# Restore the main checkout state used for the one build.
git checkout --detach 403de4378e4ecc757e6bae6d2018fb27d9cb1925 >>"$ROOT/logs/batch.log" 2>&1

echo "=== $(date -u +%FT%TZ) batch done ===" | tee -a "$ROOT/logs/batch.log"
