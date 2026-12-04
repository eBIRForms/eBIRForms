import glob,os,sqlite3,time,sys
secret='JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP'
end=time.time()+90
while time.time()<end:
 for p in glob.glob('/Users/devin/BuwizNsh/agents/e2e-macos-*/bir_data.db'):
  try:
   db=sqlite3.connect(p,timeout=.2)
   db.execute('insert or replace into settings(key,value) values(?,?)',('app_totp_secret',secret))
   db.commit(); db.close(); open('/tmp/watch096totp.done','w').write(p); sys.exit(0)
  except Exception: pass
 time.sleep(.05)
sys.exit(1)
