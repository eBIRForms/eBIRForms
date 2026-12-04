#!/usr/bin/env python3
import json
from pathlib import Path
ROOT=Path('/Users/devin/proofs/batch12-mac')
groups={}
for p in sorted(ROOT.glob('pr*/*/*/run*/report.json')):
    pr,suite,target,run=p.parts[-5],p.parts[-4],p.parts[-3],p.parts[-2]
    d=json.loads(p.read_text(errors='replace'))
    recipes=d.get('recipes',[])
    fails=[r for r in recipes if r.get('status')=='fail']
    key=(pr,suite,target)
    g=groups.setdefault(key,{'pass':0,'fail':0,'rows':[],'relays':[],'special':[]})
    if fails: g['fail']+=1
    else: g['pass']+=1
    relays=d.get('mock_relay_submissions')
    g['relays'].append(relays)
    spec=[]
    for name in ('nothing-sent-after-end','positive-send-arrives'):
        for r in recipes:
            if r.get('name')==name: spec.append(f"{name}={r.get('status')}")
    g['special'].append(','.join(spec) or '-')
    if fails:
        r=fails[0]
        fail=f"{r.get('name')} {r.get('step') or ''}: {r.get('error')}"
    else: fail=''
    g['rows'].append((run,len([r for r in recipes if r.get('status')=='pass']),len(recipes),fail,p))
for (pr,suite,target),g in sorted(groups.items()):
    print(f"{pr} {suite} {target}: {g['pass']}/3 pass, relays={g['relays']}, special={g['special']}")
    for run,np,nt,fail,p in g['rows']:
        print(f"  {run}: {np}/{nt} pass {fail}")
