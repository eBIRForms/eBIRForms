import json,sys
from pathlib import Path
base=Path(sys.argv[1])
samples=[];pages=[]
parts=sorted(base.glob('windows-gate-manifest-shard*.json'))
for p in parts:
 d=json.load(open(p,encoding='utf-8'))
 samples.extend(d['samples']);pages.extend(d['pages'])
# deterministic order: blanks by slug, then filled by stem, matching the unsharded harness shape
samples.sort(key=lambda s:(0 if s['kind']=='blank' else 1,s['stem']))
pages.sort(key=lambda p:(p['stem'],p['page']))
json.dump({'dpi':600.0,'normalized_dpi':150.0,'band_rows':64,'samples':samples,'pages':pages},open(base/'windows-gate-manifest.json','w',encoding='utf-8'),indent=2)
print('merged',len(parts),'shards',len(samples),'samples',len(pages),'pages')
