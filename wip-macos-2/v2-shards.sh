#!/bin/bash
# usage: v2-shards.sh <cidir>
D=$1
cd ~/$D/buwiz-forms || exit 1
export PATH="$(dirname "$(rustup which cargo)"):$HOME/BuwizNsh/tools/bin:$HOME/ciwork/just145/bin:/usr/bin:/bin:/opt/homebrew/bin:$PATH"
export CARGO_INCREMENTAL=0 RUSTC_WRAPPER= SHARDS=3 CARGO_TARGET_DIR="$HOME/BuwizNsh/target-nsh"
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1
LOG=~/$D/log; mkdir -p $LOG/tsx-files
step(){ echo "== STEP: $1" | tee -a $LOG/summary; }
step nsh-check; just nsh-check -v >$LOG/nshcheck.log 2>&1; echo "exit=$?" | tee -a $LOG/summary
step nsh-build; just nsh-build >$LOG/nshbuild.log 2>&1; echo "exit=$?" | tee -a $LOG/summary
step nsh-crate-tests; cargo test --manifest-path nsh/Cargo.toml --no-fail-fast >$LOG/nshcrate.log 2>&1; echo "exit=$?" | tee -a $LOG/summary
step agent-block; { cargo test --manifest-path nsh/Cargo.toml --features agent --no-run && cargo test --manifest-path nsh/Cargo.toml --features agent --test agent --test agent_send && cargo tree --manifest-path nsh/.nsh/rust/Cargo.toml -p nsh-app-nsh-app-ebirforms-macos-host --features app_nsh_app_ebirforms/agent -i nsh-testing --depth 1 && rustup target add aarch64-apple-ios-sim && cargo check --manifest-path nsh/Cargo.toml --features agent --target aarch64-apple-ios-sim; } >$LOG/agent.log 2>&1; echo "exit=$?" | tee -a $LOG/summary
step ios-device-check; cargo check --locked --manifest-path nsh/Cargo.toml --target aarch64-apple-ios >$LOG/iosdev.log 2>&1; echo "exit=$?" | tee -a $LOG/summary
shardrun(){
  local SHARD=$1
  cd ~/$D/buwiz-forms/nsh
  export SHARD
  failed=(); ran=0
  while IFS= read -r file; do
    ran=$((ran + 1))
    safe=$(echo "$file" | tr '/.' '__')
    flog=$LOG/tsx-files/shard$SHARD-$safe.log
    free_mb=$(df -m / | tail -1 | awk '{print $4}'); [ "$free_mb" -lt 1500 ] && { echo "ABORT: disk under 1.5Gi ($free_mb MiB) — environmental" | tee -a $LOG/summary; exit 42; }
    { echo "file: $file"; echo "which cargo: $(which cargo)"; echo "cargo version: $(cargo --version)"; echo; just test "$file"; } >"$flog" 2>&1 || { failed+=("$file"); echo "FAILED FILE: $file" >>"$flog"; }
  done < <(find . -mindepth 1 \( -path ./verify -o -name node_modules -o -name target -o -name '.*' \) -prune -o \( -name '*.test.ts' -o -name '*.test.tsx' \) -print | LC_ALL=C sort | awk -v n="$SHARDS" -v i="$SHARD" '(NR - 1) % n == i')
  echo "shard $SHARD ran $ran files, failed: ${failed[*]:-none}" | tee -a $LOG/summary
  cd ~/$D/buwiz-forms
}
step tsx-shard0; shardrun 0
step tsx-shard1; shardrun 1
step tsx-shard2; shardrun 2
echo "== SHARDS DONE" | tee -a $LOG/summary
