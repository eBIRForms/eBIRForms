#!/usr/bin/env bash
set -u
ROOT='C:/Users/Administrator/BuwizNsh/evidence/kit081/driven'
cd /c/Users/Administrator/kit081run/buwiz-forms || exit 99
export NSH_TOOLS='C:\Users\Administrator\BuwizNsh\tools-kit081'
export CARGO_TARGET_DIR='C:\Users\Administrator\BuwizNsh\target-kit081app'
export RUSTUP_TOOLCHAIN=1.99.0 LIBCLANG_PATH='C:\Program Files\LLVM\bin' RUST_MIN_STACK=268435456
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BIR_AUTH_BYPASS=0
export PATH='/c/Users/Administrator/BuwizNsh/tools-kit081/bin':"$PATH"
for suite in second-account sign-out-mock legacy-unlock-one-pin client-handoff tin-burst; do
  dir="$ROOT/$suite"
  mkdir -p "$dir/out" "$dir/mock-state"
  python scripts/e2e --accounts mock --mock-state "$dir/mock-state" --out "$dir/out" windows "agent-recipes/e2e/$suite.json" > "$dir/driver.log" 2>&1
  rc=$?
  echo "rc=$rc" > "$dir/rc.txt"
  echo "$suite rc=$rc"
done
