#!/usr/bin/env bash
set -u
cd ${FORMS_REPO:-/path/to/buwiz-forms}
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 RUSTC_WRAPPER=
unset BIR_SFTP_LIVE BIR_DATABASE_PATH
run(){ n="$1"; shift; echo "=== $n START"; "$@" >"/tmp/679-$n.log" 2>&1; rc=$?; echo "=== $n RC $rc"; tail -12 "/tmp/679-$n.log"; [ $rc -eq 0 ] || exit $rc; }
run clippy cargo clippy --locked --workspace -- -D warnings
run forms-audit cargo test --locked -p bir-app-api --lib -- --ignored audit_all_screen_forms
run packet-set cargo run --locked -p bir-rules-codegen -- check-evidence-packet-set --packet-root evidence/validation-rules/packets/v1
run v2-audit cargo run --locked -p bir-rules-codegen -- audit
run codegen-check cargo run --locked -p bir-rules-codegen -- check
run rollpin cargo run --locked -p bir-rules-codegen -- roll-pin --all --dry-run
run validate-v1 cargo run --locked -p bir-rules-codegen -- validate-v1
echo ALL_FINAL_STATIC_GATES_RC0
