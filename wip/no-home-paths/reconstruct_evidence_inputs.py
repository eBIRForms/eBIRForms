import json,os,sys
from pathlib import Path
sys.path.insert(0,'/tmp')
import tracked_hash

root=Path('.')
out=Path(sys.argv[1]) if len(sys.argv)>1 else Path('/tmp/evidence-inputs')
out.mkdir(parents=True,exist_ok=True)
index=json.load(open('rules/index.json'))
v2index=json.load(open('rules/ir/v2/index.json'))
v2pins={x['rule_set_id']:x['source_set_sha256'] for x in v2index.get('snapshots',[])}
entries=[]
catalog={}
for form in index['forms']:
    fid=form['form_id']
    packet_path=root/'evidence/validation-rules/packets/v1'/fid/'evidence-packet.json'
    summary_path=packet_path.parent/'derived/tracked-v1-summary.json'
    packet=json.load(open(packet_path))
    summary=json.load(open(summary_path))
    session=summary['capture_sessions'][0]
    upstream_assets=summary['upstream_assets']
    official=None
    for asset in upstream_assets:
        if asset.get('upstream_evidence_id')==packet['official_package_evidence_id']:
            official=asset['asset_id'];break
    if official is None:raise SystemExit(f'no official asset for {fid}')
    gaps=[]
    for gap in summary['capture_gaps']:
        if gap.get('source_ref') == 'review-ledger#/capture_gaps':
            gaps.append({k:gap[k] for k in ('gap_id','reason','source_evidence_ids')})
    entries.append({
        'form_id':fid,
        'packet_id':packet['packet_id'],
        'rule_set_id':packet['rule_set_id'],
        'tracked_v1_source_set_sha256':tracked_hash.tracked(root/'rules/forms'/fid),
        'rule_set_source_state':({'status':'pinned','source_set_sha256':v2pins[packet['rule_set_source_state']['source_set_sha256'] and packet['rule_set_id']]} if packet['rule_set_source_state'].get('status')=='pinned' and packet['rule_set_id'] in v2pins else packet['rule_set_source_state']),
        'official_package_asset_id':official,
        'capture_session_id':session['capture_session_id'],
        'source_map_sha256':packet['source_map_sha256'],
        'source_verification_sha256':packet['source_verification_sha256'],
        'capture_provenance':packet['capture_provenance'],
        'created_at_utc':packet['created_at_utc'],
        'review':packet['review'],
        'attestations':packet['attestations'],
        'derived_reviews':[{'path':x['path'],'status':x['review_status']} for x in packet['derived_evidence']],
        'source_excerpts':summary['source_excerpts'],
        'capture_gaps':gaps,
        'expected_packet_digest_sha256':None,
    })
    for up in packet['upstream_evidence']:
        eid=up['evidence_id']
        row={
            'evidence_id':eid,
            'sha256':up['sha256'],
            'size_bytes':up['size_bytes'],
            'content_path':up['path'],
            'capture_session_id':session['capture_session_id'],
            'source_map_sha256':packet['source_map_sha256'],
            'source_verification_sha256':packet['source_verification_sha256'],
            'capture_provenance':packet['capture_provenance'],
        }
        if eid in catalog and catalog[eid]!=row:raise SystemExit(f'conflicting catalog row {eid}')
        catalog[eid]=row
ledger={'format':'bir-evidence-review-ledger-v1','canonicalization':'bir-json-c14n-v1','entries':entries}
cat={'format':'bir-evidence-vault-catalog-v1','canonicalization':'bir-json-c14n-v1','entries':[catalog[k] for k in sorted(catalog)]}
(out/'review-ledger.json').write_text(json.dumps(ledger,ensure_ascii=False,sort_keys=True,separators=(',',':')))
(out/'vault-catalog.json').write_text(json.dumps(cat,ensure_ascii=False,sort_keys=True,separators=(',',':')))
print('wrote',len(entries),'ledger entries',len(cat),'catalog entries',out)
