import glob, os, shutil, sqlite3, time
src='/tmp/legacyoffer-src-open/bir_data.db'
flag='/tmp/watch524twice2.done'
for p in [flag,'/tmp/case2-room-after-first.db','/tmp/case2-room-after-second.db']:
    try: os.remove(p)
    except FileNotFoundError: pass

def backup(db,out):
    try:
        srcdb=sqlite3.connect(db)
        dst=sqlite3.connect(out)
        srcdb.backup(dst)
        dst.close(); srcdb.close()
        return True
    except Exception as e:
        print('backup failed',out,e,flush=True); return False

def taxpayers(db):
    try:
        con=sqlite3.connect(db)
        rows=con.execute('select tin_root,count(*) from taxpayers group by tin_root order by tin_root').fetchall()
        con.close(); return rows
    except Exception: return []
end=time.time()+420
root=room=None
while time.time()<end:
    if root is None:
        for candidate in glob.glob('/Users/devin/BuwizNsh/agents/e2e-macos-*/rooms/*/bir_data.db'):
            rows=taxpayers(candidate)
            if len(rows)>=1:
                room=candidate
                root=os.path.dirname(os.path.dirname(os.path.dirname(room)))
                dst=os.path.join(root,'bir_data.db')
                if not os.path.exists(dst): shutil.copy2(src,dst)
                print('planted first',dst,'rows',rows,flush=True)
                break
    elif not os.path.exists(os.path.join(root,'bir_data.db')) and not os.path.exists('/tmp/case2-room-after-first.db'):
        time.sleep(1)
        backup(room,'/tmp/case2-room-after-first.db')
        shutil.copy2(src,os.path.join(root,'bir_data.db'))
        print('replanted same file',os.path.join(root,'bir_data.db'),flush=True)
    elif os.path.exists('/tmp/case2-room-after-first.db') and not os.path.exists(flag):
        # Give the relaunched app time to classify the reappearance, then snapshot the room.
        time.sleep(7)
        backup(room,'/tmp/case2-room-after-second.db')
        open(flag,'w').write('root='+root+'\nroom='+room+'\n')
        print('snapshots done',flush=True)
        raise SystemExit
    time.sleep(.2)
print('timeout',flush=True)
