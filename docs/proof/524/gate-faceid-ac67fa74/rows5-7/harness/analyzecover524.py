import sys
p=sys.argv[1]
rows=[]
for line in open(p):
 parts=line.split()
 if len(parts)<7 or parts[1].startswith('err') or parts[1].startswith('exc'):continue
 try:t=float(parts[0])
 except:continue
 d={k:v for x in parts[1:] for k,v in [x.split('=',1)]}
 rows.append((t,d))
# final locked section: last sample with owner lock visible
locks=[i for i,(t,d) in enumerate(rows) if d.get('owner-lock-page')=='1']
if not locks: print('no owner-lock sample');raise SystemExit
start=locks[-1]
post=rows[start+1:]
unlock=None
for i,(t,d) in enumerate(post):
 if d.get('owner-lock-page')=='0' and (d.get('frame')=='1' or d.get('legacy-unlock')=='1' or d.get('migration-offer')=='1'):
  unlock=(i,t,d);break
if unlock is None: print('no post-unlock sample');raise SystemExit
ui,ut,ud=unlock
print(f'unlock_ui_first_seen t={ut:.3f} state={ud}')
cover1=None
for i,(t,d) in enumerate(post[ui:],ui):
 if d.get('app-switcher-cover')=='1':cover1=(i,t);break
if cover1 is None:
 print('cover_after_match: never seen in sampled post-unlock state (duration 0 or shorter than sample interval)')
else:
 ci,ct=cover1
 clear=None
 for i,(t,d) in enumerate(post[ci+1:],ci+1):
  if d.get('app-switcher-cover')=='0':clear=(i,t);break
 if clear:print(f'cover_after_match: first seen {ct:.3f}, cleared {clear[1]:.3f}, duration {clear[1]-ct:.3f}s')
 else:print(f'cover_after_match: first seen {ct:.3f}, still present through {post[-1][0]:.3f}, lower bound {post[-1][0]-ct:.3f}s')
print('post-unlock transitions:')
last=None
for t,d in post:
 state=tuple(d.get(x) for x in ['owner-lock-page','app-switcher-cover','legacy-unlock','migration-offer','frame','home-tp-000123453'])
 if state!=last:print(f'{t:.3f}',d);last=state
