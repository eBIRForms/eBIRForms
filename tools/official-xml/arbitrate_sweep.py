#!/usr/bin/env python3
"""Batch-arbitrate oracle divergences: execute every fixture's steps through
the official form scripts (runtime.js) and classify each divergent key.

For every fixture stem given, runs runtime.js with the fixture's steps.json,
then classifies each key that diverges between the mshta capture and buwiz:

  MSHTA-ARTIFACT  runtime == buwiz, runtime != mshta capture
                  (the capture does not reflect correctly-driven behavior)
  REAL-DEFECT     runtime == mshta capture, runtime != buwiz
                  (the official chain genuinely produces what buwiz does not)
  AMBIGUOUS       all three differ - needs manual chain analysis

Usage: python3 arbitrate_sweep.py <buwiz-validation dir> <stem> [<stem>...]
       python3 arbitrate_sweep.py <buwiz-validation dir> --all-diverging

Writes the runtime output to a temporary directory per fixture and prints
the classification. Note on evidence weight: runtime.js executes BIR's own
scripts, but it executes them under jsdom emulation driven by buwiz's own
fixture steps, so agreement between runtime.js and buwiz is NOT independent
confirmation of correctness - only the real-mshta captures are. Beware the
shared blind spot: flow-dependent keys (validation-marked bookkeeping such
as txtDisabledOnSave) that neither the steps nor buwiz drive.
"""
import json, re, os, subprocess, sys, tempfile

W = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))

def parse(data):
    if isinstance(data, bytes):
        data = data.replace(b'\r\n', b'\n').decode('cp1252', errors='replace')
    return [(m.group(1), m.group(2)) for m in re.finditer(r'<div>([^=<]*)=([^<]*?)\1=</div>', data)]

def hta_for(vdir, stem):
    forms = {}
    for line in open(os.path.join(W, 'tools/official-xml/forms.txt')):
        parts = line.split()
        if len(parts) == 2:
            forms[parts[0]] = parts[1]
    code = stem.split('-')[0].lower()
    for fid, h in forms.items():
        if fid.split('-v')[0] == code or fid.split('-')[0] == code:
            return os.path.join(vdir, 'package/forms/BIR-Form' + h + '.hta')
    return None

def classify(rt, oracle, buwiz):
    """Classify divergences between the runtime execution, the mshta capture
    and the buwiz plaintext. Strict key accounting: a key present only in the
    capture is CAPTURE-ONLY (never blessed as an artifact), a key present only
    in the runtime is RUNTIME-ONLY (a difference), and a missing capture key
    is an error, not silence."""
    counts = {'MSHTA-ARTIFACT': 0, 'REAL-DEFECT': 0, 'AMBIGUOUS': 0, 'AGREE': 0,
              'CAPTURE-ONLY': 0, 'RUNTIME-ONLY': 0, 'CAPTURE-MISSING-KEY': 0, 'BUWIZ-ONLY': 0}
    detail = []
    for k in sorted(set(oracle) | set(rt) | set(buwiz)):
        rv, mv, bv = rt.get(k), oracle.get(k), buwiz.get(k)
        if mv is None and rv is None and bv is not None:
            counts['BUWIZ-ONLY'] += 1
            detail.append(f'{k}: BUWIZ-ONLY buwiz={bv!r}')
        elif mv is None and rv is not None:
            counts['RUNTIME-ONLY'] += 1
            detail.append(f'{k}: RUNTIME-ONLY runtime={rv!r}')
        elif rv is None and mv is not None:
            counts['CAPTURE-ONLY'] += 1
            detail.append(f'{k}: CAPTURE-ONLY capture={mv!r}')
        elif mv is not None and bv is None:
            counts['CAPTURE-MISSING-KEY'] += 1
            detail.append(f'{k}: ERROR capture key missing from buwiz plaintext capture={mv!r}')
        elif mv == bv:
            counts['AGREE'] += 1
        elif rv == bv and rv != mv:
            counts['MSHTA-ARTIFACT'] += 1
        elif rv == mv and rv != bv:
            counts['REAL-DEFECT'] += 1
        else:
            counts['AMBIGUOUS'] += 1
    return counts, detail


def main():
    global global_errors
    global_errors = []
    vdir = sys.argv[1]
    stems = sys.argv[2:]
    if stems == ['--all-diverging']:
        oracle_dir = f'{W}/crates/bir-core/tests/mshta-oracle'
        stems = sorted(
            fn[:-len('.mshta.xml')]
            for fn in os.listdir(oracle_dir)
            if fn.endswith('.mshta.xml')
        )
    outdir = tempfile.mkdtemp(prefix='arbitrate-')
    for stem in stems:
        steps = f'{W}/crates/bir-core/tests/sample-payloads/{stem}.steps.json'
        hta = hta_for(vdir, stem)
        if not hta or not os.path.exists(hta) or not os.path.exists(steps):
            print(f'{stem}: ERROR no hta/steps'); global_errors.append(stem + ':no-hta-steps'); continue
        r = subprocess.run(['node', f'{W}/tools/official-xml/runtime.js', hta, steps],
                           capture_output=True, timeout=300, cwd=f'{W}/tools/official-xml')
        if r.returncode != 0:
            print(f'{stem}: ERROR {r.stderr.decode()[:200]}'); global_errors.append(stem + ':runtime-error'); continue
        open(os.path.join(outdir, stem + '.xml'), 'wb').write(r.stdout)
        rt = dict(parse(r.stdout))
        mshta_path = f'{W}/crates/bir-core/tests/mshta-oracle/{stem}.mshta.xml'
        oracle = dict(parse(open(mshta_path, 'rb').read())) if os.path.exists(mshta_path) else {}
        buwiz = dict(parse(open(f'{W}/crates/bir-core/tests/sample-payloads/{stem}.plain.xml', 'rb').read()))
        counts, detail = classify(rt, oracle, buwiz)
        print(f'{stem}: {counts}')
        for line in detail:
            print(f'  {line}')
        if not os.path.exists(mshta_path):
            print(f'{stem}: ERROR no mshta capture at {mshta_path}')
            global_errors.append(stem)
    if global_errors:
        print(f'ERROR: {len(global_errors)} fixture(s) without a capture: {global_errors}')
        sys.exit(1)

if __name__ == '__main__':
    main()
