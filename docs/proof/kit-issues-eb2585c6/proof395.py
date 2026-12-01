"""Issue #395 proof driver: tap/click a middle digit of a full TIN, type a digit.
Attempts log exact readbacks. Input: gpui-agent key/press at documented pace (150ms keys).
Reset via set-value is NOT part of the measured steps."""
import sys, time, json, subprocess
sys.path.insert(0, '$HOME/repos/buwiz-forms-kitproof-evidence')
from gpa import key, value, run, press, press_xy, node

def region_shot(region, outpath):
    subprocess.run(['screencapture', '-x', f'-R{region}', outpath], check=False)

def attempt_395(addr, target, n, digit_index, click_xy, shotprefix, shotfn, log):
    """digit_index: 2 or 3 (3rd/4th digit). click_xy: logical window coords of that cell center."""
    out = {}
    # reset (not part of measured steps)
    run(['set-value', target, '', '--no-read-back'], addr); time.sleep(0.3)
    press(addr, target); time.sleep(0.5)
    # type full TIN at a person's pace, 150 ms between keys
    for d in '000123453':
        key(addr, target, d); time.sleep(0.15)
    time.sleep(0.4)
    typed = value(addr, target)
    out['typed'] = typed
    shotfn(f'{shotprefix}-attempt{n}-1-typed.png')
    time.sleep(0.3)
    # tap/click the digit
    press_xy(addr, click_xy[0], click_xy[1]); time.sleep(0.6)
    shotfn(f'{shotprefix}-attempt{n}-2-after-click.png')
    # type one digit
    key(addr, target, '9'); time.sleep(0.6)
    result = value(addr, target)
    out['result'] = result
    shotfn(f'{shotprefix}-attempt{n}-3-after-type.png')
    log.write(f"attempt {n}: typed={typed!r} click-digit-index={digit_index} xy={click_xy} result={result!r}\n")
    log.flush()
    return out
