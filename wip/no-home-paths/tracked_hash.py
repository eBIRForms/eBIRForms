import os,json,hashlib,struct,sys

def canon_json_bytes(data):
    v=json.loads(data.decode('utf-8'))
    return json.dumps(v,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode('utf-8')

def canonical_text(data):
    # canonical_text normalizes CRLF/CR to LF and requires UTF-8-ish text
    return data.decode('utf-8').replace('\r\n','\n').replace('\r','\n').encode('utf-8')

def tracked(root):
    entries=[]
    for base,ds,fs in os.walk(root):
      ds.sort();fs.sort()
      for f in fs:
        if f in ('README.md','HANDOFF.md') or f.startswith('v2-'):continue
        p=os.path.join(base,f); rel=os.path.relpath(p,root).replace(os.sep,'/')
        data=open(p,'rb').read()
        if rel.endswith('.json'):data=canon_json_bytes(data)
        elif rel.endswith('.md'):data=canonical_text(data)
        else:raise Exception(rel)
        entries.append((rel,data))
    entries.sort()
    h=hashlib.sha256()
    def upd(x):h.update(struct.pack('>Q',len(x)));h.update(x)
    upd(b'bir-tracked-v1-source-set-v1')
    for rel,data in entries:upd(rel.encode());upd(data)
    return h.hexdigest()
if __name__=='__main__':print(tracked(sys.argv[1]))
