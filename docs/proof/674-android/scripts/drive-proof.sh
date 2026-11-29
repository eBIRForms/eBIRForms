#!/usr/bin/env bash
# gpui-agent-cli driver for the PR #674 Android proof. Run one phase at a time; see README.md.
set -u
. "$(cd "$(dirname "$0")" && pwd)/proof-common.sh"
phase="${1:-}"; shift || true
log="$PROOF_ROOT/logs/drive-${phase:-none}.log"
: > "$log"
say(){ printf '%s\n' "$*" | tee -a "$log"; }
fail(){ say "FAIL:$*"; exit 1; }
run(){ say "+ $*"; "$@" >>"$log" 2>&1; }
mode(){
  case "$1" in light) "$ADB" -s "$SERIAL" shell cmd uimode night no >/dev/null 2>&1;; dark) "$ADB" -s "$SERIAL" shell cmd uimode night yes >/dev/null 2>&1;; esac
  sleep 2
}

tap_native_text(){
  local text="$1"
  "$ADB" -s "$SERIAL" shell uiautomator dump /sdcard/pr674-ui.xml >/dev/null 2>&1 || return 1
  "$ADB" -s "$SERIAL" pull /sdcard/pr674-ui.xml "$PROOF_ROOT/run/native-ui.xml" >/dev/null 2>&1 || return 1
  local xy
  xy=$(python3 - "$PROOF_ROOT/run/native-ui.xml" "$text" <<'PY'
import sys,xml.etree.ElementTree as ET,re
root=ET.parse(sys.argv[1]).getroot(); want=sys.argv[2]
for n in root.iter('node'):
    if n.get('text')==want or n.get('content-desc')==want:
        nums=list(map(int,re.findall(r'\d+',n.get('bounds',''))))
        if len(nums)==4:
            print((nums[0]+nums[2])//2,(nums[1]+nums[3])//2); break
PY
)
  [ -n "$xy" ] || return 1
  say "native tap $text at $xy"
  "$ADB" -s "$SERIAL" shell input tap $xy >/dev/null 2>&1
}

signin_paste(){
  local email="${1:-juana+674@example.com}"
  tunnels
  ga wait --timeout-ms 30000 >>"$log" 2>&1 || fail agent-not-ready
  if ! ga wait-until --id gate-email-page --timeout-ms 1000 >/dev/null 2>&1; then
    ga press gate-start-continue >>"$log" 2>&1 || fail cannot-open-email-page
  fi
  ga wait-until --id gate-email-page --timeout-ms 8000 >>"$log" 2>&1 || fail no-email-page
  printf %s "$email" | ga set-value --stdin gate-email >>"$log" 2>&1 || fail email-not-set
  ga press gate-continue >>"$log" 2>&1 || fail cannot-continue
  ga wait-until --id gate-code-page --timeout-ms 18000 >>"$log" 2>&1 || fail no-code-page
  sleep 1
  local code node
  code=$(grep "sign-in code for $email:" "$PROOF_ROOT/logs/mock-account.log" 2>/dev/null | tail -1 | sed -E 's/.*: ([0-9]+)$/\1/')
  [ -n "$code" ] || code=$(grep "sign-in code for $email:" "${MOCK_LOG:-$PROOF_ROOT/logs/mock-account.log}" 2>/dev/null | tail -1 | sed -E 's/.*: ([0-9]+)$/\1/')
  [ -n "$code" ] || fail no-code-in-mock-log
  node=$(textbox_under gate-code-boxes)
  [ -n "$node" ] || fail no-otp-textbox
  record_start 01-otp-paste
  # The proof clipboard helper is a tiny local test activity. CLIPSET_APK names its APK; it writes the code then finishes.
  [ -n "${CLIPSET_APK:-}" ] || fail CLIPSET_APK-not-set
  "$ADB" -s "$SERIAL" install -r "$CLIPSET_APK" >>"$log" 2>&1 || true
  "$ADB" -s "$SERIAL" shell am start -n dev.buwiz.clipset/.MainActivity --es text "$code" >>"$log" 2>&1 || fail clipboard-write-failed
  sleep 1
  ga press "$node" >>"$log" 2>&1 || true
  ga long-press "$node" --duration-ms 1300 >>"$log" 2>&1 || fail long-press-failed
  sleep 1
  shot 01-otp-longpress-paste-menu
  snap 01-otp-longpress-paste-menu
  if ! timeout 5 tap_native_text Paste; then say 'Paste item not in uiautomator; tapping the emulator menu coordinates shown in the screenshot'; "$ADB" -s "$SERIAL" shell input tap 135 1000 >/dev/null 2>&1 || fail paste-tap-failed; fi
  sleep 2
  shot 01-otp-pasted
  snap 01-otp-pasted
  ga wait-until --id setup-card --timeout-ms 25000 >>"$log" 2>&1 || fail pasted-code-not-accepted
  record_stop 01-otp-paste
  say "otp-paste	pass"
}

start_solo(){
  tunnels; ga wait --timeout-ms 30000 >>"$log" 2>&1 || fail agent-not-ready
  ga wait-until --id setup-card --timeout-ms 15000 >>"$log" 2>&1 || fail no-setup-choice
  ga press setup-solo >>"$log" 2>&1 || fail cannot-choose-solo
  ga wait-until --id new-tp-card --timeout-ms 10000 >>"$log" 2>&1 || fail no-new-taxpayer
  say start-solo-pass
}

profile_sheet(){
  local which="$1" look="$2" query="$3" opt="$4"
  mode "$look"
  tunnels
  ga wait-until --id new-tp-card --timeout-ms 10000 >>"$log" 2>&1 || fail no-new-taxpayer
  ga press "new-tp-${which}-trigger" >>"$log" 2>&1 || fail cannot-open-sheet
  ga wait-until --id "new-tp-${which}-search" --timeout-ms 10000 >>"$log" 2>&1 || fail search-not-visible-semantically
  ga wait-until --id system-keyboard --timeout-ms 8000 >>"$log" 2>&1 || fail keyboard-not-up
  sleep 2
  shot "02-profile-${which}-sheet-${look}-keyboard"
  snap "02-profile-${which}-sheet-${look}-keyboard"
  printf %s "$query" | ga type --stdin "new-tp-${which}-search" >>"$log" 2>&1 || fail search-type-failed
  ga wait-until --id "new-tp-${which}-opt-$opt" --timeout-ms 10000 >>"$log" 2>&1 || fail option-missing
  sleep 1
  shot "02-profile-${which}-sheet-${look}-results"
  ga press "new-tp-${which}-opt-$opt" >>"$log" 2>&1 || fail option-press-failed
  sleep 2
  say "profile-${which}-${look}	pass"
}

fill_save_profile(){
  tunnels
  ga wait-until --id new-tp-card --timeout-ms 10000 >>"$log" 2>&1 || fail no-new-taxpayer
  ga press new-tp-start-trigger >>"$log" 2>&1 || true
  ga wait-until --id new-tp-start-opt-setup:non_vat_professional --timeout-ms 5000 >/dev/null 2>&1 && ga press new-tp-start-opt-setup:non_vat_professional >>"$log" 2>&1 || true
  printf %s 000111240 | ga set-value --stdin new-tp-tin >>"$log" 2>&1 || fail tin-failed
  printf %s 'E2E SMOKE TAXPAYER' | ga set-value --stdin new-tp-name >>"$log" 2>&1 || fail name-failed
  printf %s '1 Proof Street, Makati' | ga set-value --stdin new-tp-registered_address >>"$log" 2>&1 || true
  printf %s 'owner@example.com' | ga set-value --stdin new-tp-email >>"$log" 2>&1 || true
  ga press new-tp-save >>"$log" 2>&1 || fail save-press-failed
  ga wait-until --id tp-page-forms --timeout-ms 20000 >>"$log" 2>&1 || fail profile-not-created
  say save-profile-pass
}

open_form_2551q(){
  tunnels
  ga press nb-new >>"$log" 2>&1 || fail no-new-button
  ga wait-until --id new-return-2551Q --timeout-ms 8000 >>"$log" 2>&1 || fail no-2551q-choice
  ga press new-return-2551Q >>"$log" 2>&1 || fail choose-2551q-failed
  ga press new-return-open >>"$log" 2>&1 || fail open-return-failed
  ga wait-until --id form-page --timeout-ms 30000 >>"$log" 2>&1 || fail form-not-open
  say open-2551q-pass
}

form_rdo_sheet(){
  local look="$1" RDO='fp-frm2551Qv2018:txtRDOCode'
  mode "$look"
  tunnels
  ga wait-until --id form-page --timeout-ms 10000 >>"$log" 2>&1 || fail no-form
  ga press fp-part-1-toggle >>"$log" 2>&1 || true
  sleep 1
  local i
  for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
    if timeout 3 ga wait-until --id "$RDO-trigger" --timeout-ms 700 >/dev/null 2>&1; then break; fi
    ga scroll form-scroll --dy 300 >>"$log" 2>&1 || true
  done
  ga wait-until --id "$RDO-trigger" --timeout-ms 10000 >>"$log" 2>&1 || fail no-form-rdo-trigger
  ga press "$RDO-trigger" >>"$log" 2>&1 || fail form-rdo-open-failed
  ga wait-until --id "$RDO-search" --timeout-ms 10000 >>"$log" 2>&1 || fail form-rdo-search-missing
  ga wait-until --id system-keyboard --timeout-ms 8000 >>"$log" 2>&1 || fail keyboard-not-up
  sleep 2
  shot "03-form-rdo-sheet-${look}-keyboard"
  snap "03-form-rdo-sheet-${look}-keyboard"
  printf %s 040 | ga type --stdin "$RDO-search" >>"$log" 2>&1 || true
  ga wait-until --id "$RDO-opt-040" --timeout-ms 10000 >>"$log" 2>&1 || fail form-rdo-option-missing
  shot "03-form-rdo-sheet-${look}-results"
  ga press "$RDO-opt-040" >>"$log" 2>&1 || fail form-rdo-option-press-failed
  say "form-rdo-${look}	pass"
}

open_profile_edit(){
  tunnels
  ga press tab-home >>"$log" 2>&1 || true
  ga press nb-search >>"$log" 2>&1 || fail no-search
  ga wait-until --id palette-input --timeout-ms 5000 >>"$log" 2>&1 || fail no-palette
  printf %s 'E2E' | ga set-value --stdin palette-input >>"$log" 2>&1 || true
  ga key palette-input Enter >>"$log" 2>&1 || true
  ga wait-until --id tp-tabs-profile --timeout-ms 10000 >>"$log" 2>&1 || fail no-profile-tab
  ga press tp-tabs-profile >>"$log" 2>&1 || true
  ga wait-until --id tp-sec-taxpayer-edit --timeout-ms 10000 >>"$log" 2>&1 || fail no-profile-edit
  ga press tp-sec-taxpayer-edit >>"$log" 2>&1 || fail profile-edit-press-failed
  ga wait-until --id tp-taxpayer-birth_date --timeout-ms 10000 >>"$log" 2>&1 || fail no-birth-date
  say open-profile-edit-pass
}

birth_sheet(){
  local look="$1"
  mode "$look"
  tunnels
  ga press tp-taxpayer-birth_date >>"$log" 2>&1 || fail birth-open-failed
  ga wait-until --id tp-taxpayer-birth_date-sheet-input --timeout-ms 10000 >>"$log" 2>&1 || fail birth-input-missing
  ga press tp-taxpayer-birth_date-sheet-input >>"$log" 2>&1 || true
  sleep 2
  printf %s '02/30/2035' | ga set-value --stdin tp-taxpayer-birth_date-sheet-input >>"$log" 2>&1 || fail birth-type-failed
  sleep 1
  shot "04-birth-sheet-${look}-before-done"
  ga press tp-taxpayer-birth_date-sheet-done >>"$log" 2>&1 || fail birth-done-press-failed
  sleep 1
  shot "04-birth-sheet-${look}-refusal"
  snap "04-birth-sheet-${look}-refusal"
  ga wait-until --id tp-taxpayer-birth_date-sheet-input --timeout-ms 2000 >>"$log" 2>&1 || fail birth-sheet-closed-on-invalid-date
  ga press tp-taxpayer-birth_date-sheet-clear >>"$log" 2>&1 || true
  say "birth-${look}	pass"
}

money_background(){
  tunnels
  # Mirrors agent-recipes/e2e/android-420-money-home.json: prior tax in txt16, amount in txt15, Home and back.
  ga wait-until --id form-page --timeout-ms 10000 >>"$log" 2>&1 || fail no-form
  ga click fp-frm2551Qv2018:amendedRtn_1 >>"$log" 2>&1 || true
  ga click fp-part-2-toggle >>"$log" 2>&1 || true
  ga wait-until --id fp-frm2551Qv2018:txt16 --timeout-ms 10000 >>"$log" 2>&1 || fail no-prior-money-box
  record_start 05-money-background
  ga click fp-frm2551Qv2018:txt16 >>"$log" 2>&1 || fail prior-focus-failed
  printf %s '500.25' | ga type --stdin fp-frm2551Qv2018:txt16 >>"$log" 2>&1 || fail prior-type-failed
  ga click fp-frm2551Qv2018:txt15 >>"$log" 2>&1 || fail money-focus-failed
  printf %s '1234.5' | ga type --stdin fp-frm2551Qv2018:txt15 >>"$log" 2>&1 || fail money-type-failed
  ga wait-until --id fp-frm2551Qv2018:txt15 --value 1234.5 --timeout-ms 5000 >>"$log" 2>&1 || fail money-value-not-entered
  sleep 1
  shot 05-money-before-background
  snap 05-money-before-background
  ga system background >>"$log" 2>&1 || fail background-failed
  sleep 2
  shot 05-money-backgrounded
  ga system foreground >>"$log" 2>&1 || fail foreground-failed
  sleep 3
  shot 05-money-after-foreground
  snap 05-money-after-foreground
  ga wait-until --id fp-frm2551Qv2018:txt15 --value 1234.5 --timeout-ms 5000 >>"$log" 2>&1 || fail money-value-lost
  ga wait-until --id fp-frm2551Qv2018:txt16 --value 500.25 --timeout-ms 5000 >>"$log" 2>&1 || fail prior-value-lost
  ga wait-until --id fp-frm2551Qv2018:txt18 --value 1734.75 --timeout-ms 5000 >>"$log" 2>&1 || fail credits-value-wrong
  record_stop 05-money-background
  say money-background-pass
}

nav_strip(){
  local look="$1"
  mode "$look"
  sleep 2
  shot "06-nav-strip-${look}"
  snap "06-nav-strip-${look}"
  say "nav-${look}-captured"
}

landscape_cutout(){
  tunnels
  "$ADB" -s "$SERIAL" shell cmd overlay enable com.android.internal.display.cutout.emulation.hole >>"$log" 2>&1 || true
  sleep 2
  ga system rotate landscape >>"$log" 2>&1 || "$ADB" -s "$SERIAL" shell settings put system user_rotation 1 >/dev/null 2>&1 || true
  sleep 4
  shot 07-landscape-cutout
  snap 07-landscape-cutout
  "$ADB" -s "$SERIAL" shell dumpsys window > "$PROOF_ROOT/run/landscape-window.txt" 2>/dev/null || true
  ga system rotate portrait >>"$log" 2>&1 || "$ADB" -s "$SERIAL" shell settings put system user_rotation 0 >/dev/null 2>&1 || true
  "$ADB" -s "$SERIAL" shell cmd overlay disable com.android.internal.display.cutout.emulation.hole >>"$log" 2>&1 || true
  say landscape-cutout-captured
}

[ -n "$phase" ] || { echo 'phase required' >&2; exit 2; }
"$phase" "$@"
