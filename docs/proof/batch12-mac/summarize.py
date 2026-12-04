#!/usr/bin/env python3
"""Summarize batch12 e2e report.json files without depending on the repository."""
import json
import re
from pathlib import Path

ROOT = Path('/Users/devin/proofs/batch12-mac')


def visible_text(tree_path, limit=10):
    if not tree_path:
        return ''
    p = Path(tree_path.replace('$HOME', '/Users/devin'))
    if not p.exists():
        return ''
    try:
        data = json.loads(p.read_text(errors='replace')).get('tree', {})
    except Exception:
        return ''
    vals = []
    def walk(node):
        for key in ('name', 'value', 'text', 'label'):
            value = node.get(key)
            if not isinstance(value, str):
                continue
            value = ' '.join(value.split())
            if not value or value in vals:
                continue
            # Prefer human text over technical identifiers, but keep short status labels too.
            if re.fullmatch(r'[a-z0-9_:$-]+', value) and ' ' not in value:
                continue
            vals.append(value)
        for child in node.get('children', []) or []:
            walk(child)
    for node in data.get('nodes', []) or []:
        walk(node)
    interesting = [v for v in vals if any(word in v.lower() for word in (
        'wrong', 'error', 'not filed', 'sign in', 'pin', 'taxpayer', 'client', 'owner', 'locked',
        'return', 'settings', 'jobs', 'gate', 'account'))]
    chosen = interesting or vals
    return ' | '.join(chosen[:limit])


def summarize_run(report_path):
    try:
        data = json.loads(report_path.read_text(errors='replace'))
    except Exception as exc:
        return {'unparsed': str(exc)}
    recipes = data.get('recipes', [])
    passes = sum(1 for r in recipes if r.get('status') == 'pass')
    fails = [r for r in recipes if r.get('status') == 'fail']
    skipped = sum(1 for r in recipes if r.get('status') == 'skipped')
    notrun = sum(1 for r in recipes if r.get('status') == 'not run')
    first = fails[0] if fails else {}
    return {
        'suite': data.get('suite'), 'target': data.get('target'), 'app': data.get('app_commit'),
        'passes': passes, 'total': len(recipes), 'fails': len(fails), 'skipped': skipped, 'notrun': notrun,
        'failed_recipe': first.get('name'), 'step': first.get('step'), 'error': first.get('error'),
        'line': first.get('line'), 'screenshot': first.get('screenshot'), 'tree': first.get('tree'),
        'text': visible_text(first.get('tree')),
        'relay': data.get('mock_relay_submissions'), 'recipes': recipes,
    }


def main():
    rows = []
    for report in sorted(ROOT.glob('pr*/*/*/run*/report.json')):
        parts = report.parts
        # .../pr/suite/target/runN/report.json
        pr, suite, target, run = parts[-5], parts[-4], parts[-3], parts[-2]
        row = summarize_run(report)
        row.update(pr=pr, suite_name=suite, target_name=target, run=run, report=str(report))
        rows.append(row)
    print('| pr | suite | target | run | result | failure | on-screen/text | relay |')
    print('|---|---|---|---|---|---|---|---|')
    for r in rows:
        if r.get('unparsed'):
            print(f"| {r['pr']} | {r['suite_name']} | {r['target_name']} | {r['run']} | unparsed | {r['unparsed']} |  |  |")
            continue
        result = f"{r['passes']}/{r['total']} pass"
        if r['fails']:
            result += f"; {r['failed_recipe']} FAIL"
        failure = ''
        if r['fails']:
            failure = ' '.join(x for x in [r.get('step') or '', r.get('line') or '', r.get('error') or ''] if x)
        print(f"| {r['pr']} | {r['suite_name']} | {r['target_name']} | {r['run']} | {result} | {failure} | {r.get('text','')} | {r.get('relay')} |")

if __name__ == '__main__':
    main()
