#!/usr/bin/env python3
import json,glob,os
R='$HOME/proofs/1079-move-lock-ios'
def receipt(path):
 try:return json.load(open(path))
 except:return None
def stepmap(d):return {s.get('id'):s for s in (d or {}).get('steps',[])}
def report(path):
 try:return json.load(open(path))
 except:return {}
def audit(path):
 try:return json.load(open(path+'/device-store-audit.json'))
 except:return []
def audit_summary(path):
 a=audit(path); rooms=[x for x in a if x['path'].startswith('rooms/')]
 rootdb=[x for x in a if x['path']=='bir_data.db']
 partial=[x for x in a if 'partial' in x['path']]
 migrated=[x for x in rooms if '.migrated-' in x['path']]
 zips=[x for x in rooms if x['path'].endswith('.zip')]
 return {'root_bir_data':len(rootdb),'migrated':[(os.path.basename(x['path']),x['size']) for x in migrated],'zips':[(os.path.basename(x['path']),x['size']) for x in zips],'partial':[x['path'] for x in partial],'entries':len(a)}
print('ROW1 existing')
for dev in ['iphone','ipad']:
 for rep in sorted(glob.glob(f'{R}/row1/{dev}/run*/report.json')):
  r=report(rep); rec=receipt(os.path.dirname(rep)+'/02-legacy-unlock-one-pin/receipt.json'); sm=stepmap(rec)
  post=sum((sm.get(k,{}).get('elapsed_ms') or 0) for k in ['s4','s5','s6'])
  print(dev,os.path.basename(os.path.dirname(rep)),[x['status'] for x in r.get('recipes',[])],'pin_home_ms',post)
print('ROW1 asserted iphone')
for rep in sorted(glob.glob(f'{R}/row1-asserted/iphone/run*/report.json')):
 r=report(rep); rec=receipt(os.path.dirname(rep)+'/02-1079-move-home/receipt.json'); sm=stepmap(rec)
 print(os.path.basename(os.path.dirname(rep)),[x['status'] for x in r.get('recipes',[])],'pin_home_ms',sm.get('home-after-pin',{}).get('elapsed_ms'),audit_summary(os.path.dirname(rep)))
print('ROW2')
for rep in sorted(glob.glob(f'{R}/row2/*/report.json')):
 r=report(rep); rec=receipt(os.path.dirname(rep)+'/02-1079-move-home/receipt.json'); sm=stepmap(rec)
 print(os.path.basename(os.path.dirname(rep)),[x['status'] for x in r.get('recipes',[])],'pin_home_ms',sm.get('home-after-pin',{}).get('elapsed_ms'),audit_summary(os.path.dirname(rep)))
print('ROW3/4')
for rep in sorted(glob.glob(f'{R}/row[34]/*/report.json')):
 r=report(rep)
 print(os.path.basename(os.path.dirname(rep)),[(x['name'],x['status'],x['ms'],x.get('note')) for x in r.get('recipes',[])],audit_summary(os.path.dirname(rep)))
