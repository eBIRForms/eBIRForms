#!/bin/bash
cd ~/ci386/buwiz-forms
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 PATH="$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:/opt/homebrew/bin:/usr/bin:/bin" CARGO_TARGET_DIR=$PWD/target-483 RUSTC_WRAPPER="" CARGO_INCREMENTAL=0
fails=0
step() { echo "== $1"; shift; "$@" > /tmp/g5.log 2>&1; rc=$?; echo "rc $rc"; grep "test result" /tmp/g5.log | tail -1; [ $rc -ne 0 ] && fails=$((fails+1)); }
echo "HEAD: $(git rev-parse HEAD)"
step fmt cargo fmt --check
step clippy-print cargo clippy --locked -p bir-print --all-targets -- -D warnings
step bir-print cargo test --locked -p bir-print --all-targets
step workspace cargo test --locked --workspace
step sample_payloads cargo test --locked -p bir-core --test sample_payloads_test
step app-api cargo test --locked -p bir-app-api --lib
step audit cargo test --locked -p bir-app-api --lib -- --ignored audit_all_screen_forms
step write_print_cells cargo test --locked -p bir-app-api --lib -- --ignored write_print_cells
echo "== 49-band count"; cargo test --locked -p bir-print --lib every_overflow_line_lies_in_its_drawn_cell 2>/dev/null | grep "test result" | tail -1
step longtext cargo test --locked -p bir-print --lib long_text_prints_as_pinned_on_every_sheet
echo "== gitstatus"; git status --short | grep -v "^??" | head -4
echo "GATES DONE fails=$fails"
