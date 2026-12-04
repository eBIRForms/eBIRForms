import glob,hashlib,os,sqlite3,time,sys
key='ABCD-EFGH-JKLM-NPQR'
norm=''.join(c for c in key.upper() if not c.isspace() and c!='-').replace('O','0').replace('I','1').replace('L','1')
h=hashlib.sha256(norm.encode()+b'e-birforms-recovery-key-2026').hexdigest()
end=time.time()+90
while time.time()<end:
 for p in glob.glob('/Users/devin/BuwizNsh/agents/e2e-macos-*/bir_data.db'):
  try:
   db=sqlite3.connect(p,timeout=.2)
   db.execute('insert or replace into settings(key,value) values(?,?)',('admin_recovery_key_hash',h))
   db.commit(); db.close(); open('/tmp/watch096recovery.done','w').write(p); sys.exit(0)
  except Exception: pass
 time.sleep(.05)
sys.exit(1)
