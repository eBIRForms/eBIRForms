import json,subprocess,sys,time,os
kind=sys.argv[1]; dur=float(sys.argv[2]) if len(sys.argv)>2 else 75
out=f'/tmp/coversample-{kind}.log'
env=dict(os.environ,GPUI_AGENT_TOKEN='proof524face'+kind,GPUI_AGENT_ADDR='127.0.0.1:17421')
start=time.monotonic()
with open(out,'w') as f:
 while time.monotonic()-start<dur:
  t=time.monotonic()-start
  try:
   p=subprocess.run(['gpui-agent','snapshot'],env=env,capture_output=True,text=True,timeout=2)
   text=p.stdout
   ids=set()
   try:
    data=json.loads(text)
    def walk(o):
     if isinstance(o,dict):
      if isinstance(o.get('id'),str): ids.add(o['id'])
      for v in o.values(): walk(v)
     elif isinstance(o,list):
      for v in o: walk(v)
    walk(data)
   except Exception: pass
   state=[]
   for x in ['owner-lock-page','app-switcher-cover','legacy-unlock','migration-offer','frame','home-tp-000123453']:
    state.append(x+'='+('1' if x in ids else '0'))
   if p.returncode==0 and text.strip(): f.write(f'{t:.3f} '+ ' '.join(state)+'\n')
   else: f.write(f'{t:.3f} err {p.stderr.strip()[:80]}\n')
  except Exception as e: f.write(f'{t:.3f} exc {e}\n')
  f.flush()
  time.sleep(max(0,.2-(time.monotonic()-start-t)))
print(out)
