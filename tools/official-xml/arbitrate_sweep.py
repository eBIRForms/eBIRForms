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

Writes /tmp/arbitrate/<stem>.xml per fixture and prints the classification.
The evidence standard: runtime.js executes BIR's own code, so agreement
between runtime.js and buwiz is independent confirmation; beware the one
shared blind spot - flow-dependent keys (validation-marked bookkeeping such
as txtDisabledOnSave) that neither the steps nor buwiz drive.
"""
import json, re, os, subprocess, sys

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

def main():
    vdir = sys.argv[1]
    stems = sys.argv[2:]
    os.makedirs('/tmp/arbitrate', exist_ok=True)
    for stem in stems:
        steps = f'{W}/crates/bir-core/tests/sample-payloads/{stem}.steps.json'
        hta = hta_for(vdir, stem)
        if not hta or not os.path.exists(hta) or not os.path.exists(steps):
            print(f'{stem}: ERROR no hta/steps'); continue
        r = subprocess.run(['node', f'{W}/tools/official-xml/runtime.js', hta, steps],
                           capture_output=True, timeout=300, cwd=f'{W}/tools/official-xml')
        if r.returncode != 0:
            print(f'{stem}: ERROR {r.stderr.decode()[:200]}'); continue
        open(f'/tmp/arbitrate/{stem}.xml', 'wb').write(r.stdout)
        rt = dict(parse(r.stdout))
        mshta_path = f'{W}/crates/bir-core/tests/mshta-oracle/{stem}.mshta.xml'
        oracle = dict(parse(open(mshta_path, 'rb').read())) if os.path.exists(mshta_path) else {}
        buwiz = dict(parse(open(f'{W}/crates/bir-core/tests/sample-payloads/{stem}.plain.xml', 'rb').read()))
        counts = {'MSHTA-ARTIFACT': 0, 'REAL-DEFECT': 0, 'AMBIGUOUS': 0, 'AGREE': 0}
        for k in sorted(set(oracle) | set(rt)):
            rv, mv, bv = rt.get(k), oracle.get(k), buwiz.get(k)
            if mv == bv:
                counts['AGREE'] += 1
            elif rv == bv and rv != mv:
                counts['MSHTA-ARTIFACT'] += 1
            elif rv == mv and rv != bv:
                counts['REAL-DEFECT'] += 1
            elif rv != mv and mv == bv:
                counts['AGREE'] += 1
            else:
                counts['AMBIGUOUS'] += 1
        print(f'{stem}: {counts}')

if __name__ == '__main__':
    main()
