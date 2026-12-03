import hashlib, os, re, sqlite3, subprocess, sys, time
from pathlib import Path
suite=sys.argv[1]; out=Path(sys.argv[2]).resolve()
root=Path('/Users/devin/repos/batchmac-1021/app')
out.parent.mkdir(parents=True,exist_ok=True)
if out.exists():
    import shutil; shutil.rmtree(out)
out.mkdir(parents=True,exist_ok=True)
env=dict(os.environ)
env['CARGO_TARGET_DIR']='/Users/devin/repos/target-1043-proof'
env['CARGO_PROFILE_DEV_DEBUG']='0'
env['CARGO_PROFILE_DEV_INCREMENTAL']='false'
env['PATH']='/opt/homebrew/opt/python@3.13/libexec/bin:'+env.get('PATH','')
cmd=['just','e2e','macos',suite,'--accounts','mock','--out',str(out)]
log=out/'wrapper.log'
with log.open('w') as stream:
    proc=subprocess.Popen(cmd,cwd=root,env=env,stdout=stream,stderr=subprocess.STDOUT,text=True)
seeded=False; admin_seeded=False; seed_error=None; plant=None
pin=hashlib.sha256(b'2468'+b'e-birforms-pin-salt-2024').hexdigest()
deadline=time.time()+240
while proc.poll() is None and time.time()<deadline:
    runlog=out/'run.log'
    lines=[]
    if runlog.exists():
        try: lines=runlog.read_text(errors='replace').splitlines()
        except FileNotFoundError: pass
    if not plant:
        for line in lines:
            cols=line.split('\t')
            if len(cols)>=4 and cols[1]=='plant' and cols[3].startswith('legacy fixture generated'):
                plant=Path(cols[2]); break
    if plant and plant.exists() and not seeded:
        try:
            db=sqlite3.connect(plant)
            db.execute('UPDATE taxpayers SET pin_hash=? WHERE tin_root=?',(pin,'123456788'))
            db.execute("INSERT INTO settings(key,value) VALUES('client_handoff','1') ON CONFLICT(key) DO UPDATE SET value='1'")
            db.commit(); db.close()
            seeded=True
        except Exception as e:
            seed_error='client seed: '+repr(e); proc.kill(); break
    if seeded and not admin_seeded and any('\trecipe\tproof-1043-signin\tpass\t' in line for line in lines):
        try:
            roomdbs=list(plant.parent.glob('rooms/*/bir_data.db'))
            if roomdbs:
                db=sqlite3.connect(roomdbs[0],timeout=2)
                db.execute('UPDATE taxpayers SET pin_hash=? WHERE tin_root=?',(pin,'111111114'))
                db.commit(); db.close()
                admin_seeded=True
        except Exception as e:
            seed_error='admin seed: '+repr(e); proc.kill(); break
    if seeded and admin_seeded:
        break
    time.sleep(0.1)
if not seeded and proc.poll() is None:
    proc.kill()
proc.wait()
print(f'rc={proc.returncode} seeded={seeded} admin_seeded={admin_seeded} plant={plant} seed_error={seed_error} out={out}')
for name in ('report.json','run.log'):
    p=out/name
    print(f'--- {name} tail ---')
    if p.exists(): print('\n'.join(p.read_text(errors='replace').splitlines()[-25:]))
    else: print('missing')
sys.exit(proc.returncode if proc.returncode is not None else 1)
