#!/usr/bin/env bash
# Make the #524 locked v0.2.0 fixture from the released macOS app, in a scratch
# folder only. The person at the keyboard enters only the invented fixture data
# shown below; the script never signs in to production and never copies real data.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${1:-$ROOT/.tmp/v020-fixture}"
OUT="${2:-$ROOT/docs/proof/524/v0.2.0-release-produced.db}"
ART="$WORK/eBIRForms-0.2.0-macos-aarch64.tar.gz"
APP="$WORK/app/eBIRForms.app"
DB="$WORK/scratch/bir_data.db"
SHA="b5fad7b77d08af9558f6f6c6528e167aacbcea5467be0715f4cbb2b0e35933b8"
URL="https://github.com/eBIRForms/eBIRForms/releases/download/v0.2.0/eBIRForms-0.2.0-macos-aarch64.tar.gz"
PIN="2468"

[ -n "$WORK" ] && [ -n "$OUT" ] || { echo "empty folder name refused" >&2; exit 2; }
mkdir -p "$WORK/app" "$WORK/scratch"
if [ ! -f "$ART" ]; then curl -fL "$URL" -o "$ART"; fi
echo "$SHA  $ART" | shasum -a256 -c -
if [ ! -d "$APP" ]; then tar -xzf "$ART" -C "$WORK/app"; fi

cat <<EOF
Scratch fixture generation for the released v0.2.0 macOS app.

In the app window that opens:
  1. sign in only to the loopback mock account server (use its development email);
  2. create taxpayer 123456788 / Owner Trading with invented fixture data only;
  3. choose 0619E for 2026, open December 2026, set Any Taxes Withheld to Yes, save Draft;
  4. Settings > Account > Security > My PIN: enter invented PIN $PIN and press Set PIN;
  5. quit the app.

Do not use a real taxpayer, real email inbox, production sign-in, production relay,
or any real BIR data. Press Return here only after the release app has quit.
EOF

MOCK="$ROOT/target/debug/mock_account"
[ -x "$MOCK" ] || { echo "build the loopback mock first: cargo build -p bir-core --bin mock_account" >&2; exit 2; }
"$MOCK" --auto-approve >"$WORK/mock-account.log" 2>&1 & MOCK_PID=$!
trap 'kill "$MOCK_PID" 2>/dev/null || true' EXIT
sleep 1
(
  cd "$WORK/scratch"
  BIR_DATABASE_PATH="$DB" EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1 \
  BUWIZ_ACCOUNT_URL=http://127.0.0.1:3008 BUWIZ_SERVER_URL=http://127.0.0.1:3008 \
  "$APP/Contents/MacOS/eBIRForms" >"$WORK/release-app.log" 2>&1
)
read -r -p "Release app quit; make the fixture now? [y/N] " answer
[ "$answer" = y ] || { echo "fixture not copied" >&2; exit 1; }
python3 - "$DB" <<'PY'
import sqlite3, sys
p=sys.argv[1]
con=sqlite3.connect(p)
row=con.execute("select pin_hash from taxpayers where tin_root='123456788'").fetchone()
assert row and row[0], "the invented old PIN is not stored"
assert con.execute("select count(*) from form_drafts").fetchone()[0] == 1
assert con.execute("pragma user_version").fetchone()[0] == 24
PY
cp "$DB" "$OUT"
shasum -a256 "$OUT"
