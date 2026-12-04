import glob, os, shutil, sqlite3, sys, time, hashlib
src=sys.argv[1]; flag=sys.argv[2]
try: os.remove(flag)
except FileNotFoundError: pass
end=time.time()+600
while time.time()<end:
    for dev in glob.glob('/Users/devin/BuwizNsh/agents/e2e-ios-*/device.db'):
        root=os.path.dirname(dev)
        dst=os.path.join(root,'bir_data.db')
        if os.path.exists(dst): break
        try:
            con=sqlite3.connect('file:'+dev+'?mode=ro',uri=True)
            rows=con.execute('select biometrics_on from owner_lock').fetchall()
            con.close()
        except Exception:
            rows=[]
        if any(int(r[0] or 0)==1 for r in rows):
            shutil.copy2(src,dst)
            h=hashlib.sha256(open(dst,'rb').read()).hexdigest()
            open(flag,'w').write(dst+'\nsha256='+h+'\n')
            print('planted',dst,h,'at',time.strftime('%H:%M:%S'),flush=True)
            # Record whether the planted path changes or disappears before the runner cleanup.
            last=h
            while time.time()<end:
                if os.path.exists(dst):
                    hh=hashlib.sha256(open(dst,'rb').read()).hexdigest()
                    if hh!=last: print('changed',hh,'at',time.strftime('%H:%M:%S'),flush=True); last=hh
                else:
                    print('planted-path-absent-at',time.strftime('%H:%M:%S'),flush=True)
                    break
                time.sleep(.2)
            raise SystemExit
    time.sleep(.2)
print('timeout',flush=True)
