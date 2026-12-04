import glob, os, shutil, sqlite3, time
src='/tmp/legacyoffer-src-open/bir_data.db'
end=time.time()+420
state='need-first'
root=None
lastcopy=0
while time.time()<end:
    if root is None:
        for room in glob.glob('/Users/devin/BuwizNsh/agents/e2e-macos-*/rooms/*/bir_data.db'):
            try:
                con=sqlite3.connect(room); n=con.execute('select count(*) from taxpayers').fetchone()[0]; con.close()
            except Exception: continue
            if n>=1:
                root=os.path.dirname(os.path.dirname(os.path.dirname(room)))
                print('root',root,flush=True)
                break
    else:
        dst=os.path.join(root,'bir_data.db')
        if state=='need-first':
            if not os.path.exists(dst): shutil.copy2(src,dst); print('planted first',flush=True); state='first-planted'
        elif state=='first-planted':
            if not os.path.exists(dst): print('first consumed',flush=True); state='consumed'; lastcopy=time.time()
        elif state=='consumed':
            if time.time()-lastcopy>5:
                shutil.copy2(src,dst); print('planted second',flush=True); state='second-planted'
        elif state=='second-planted':
            if not os.path.exists(dst): print('second consumed',flush=True); break
    time.sleep(.2)
print('watcher end',state,flush=True)
