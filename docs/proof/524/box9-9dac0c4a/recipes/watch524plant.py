import glob, os, shutil, sqlite3, time
src='/tmp/legacyoffer-src-open/bir_data.db'
flag='/tmp/watch524plant.done'
try: os.remove(flag)
except FileNotFoundError: pass
end=time.time()+300
while time.time()<end:
    for room in glob.glob('/Users/devin/BuwizNsh/agents/e2e-macos-*/rooms/*/bir_data.db'):
        try:
            con=sqlite3.connect(room)
            n=con.execute('select count(*) from taxpayers').fetchone()[0]
            con.close()
        except Exception:
            continue
        if n>=1:
            root=os.path.dirname(os.path.dirname(os.path.dirname(room)))
            dst=os.path.join(root,'bir_data.db')
            if not os.path.exists(dst):
                shutil.copy2(src,dst)
                open(flag,'w').write(dst+'\nroom='+room+'\n')
                print('planted',dst,'at',time.strftime('%H:%M:%S'),flush=True)
            raise SystemExit
    time.sleep(.2)
print('timeout at',time.strftime('%H:%M:%S'),flush=True)
