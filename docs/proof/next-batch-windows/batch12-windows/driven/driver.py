import subprocess,os,pathlib,sys,time,shutil
repo=r'C:\Users\Administrator\repos\eBIRForms-batch12'; root=pathlib.Path(r'C:\batch12-driven-proof')
env=os.environ.copy(); env.update({'PATH':r'C:\Users\Administrator\.cargo\bin;C:\Users\Administrator\BuwizNsh\tools\bin;'+env.get('PATH',''),'RUSTUP_TOOLCHAIN':'1.99.0','RUST_MIN_STACK':'268435456','CARGO_INCREMENTAL':'0','CARGO_TARGET_DIR':r'C:\batch12-target','BUWIZ_NO_KEYCHAIN':'1','EBIR_TEST_ENV':'1','BIR_SFTP_DRY_RUN':'1','GPUI_AGENT_TOKEN':'change-me-e2e-token','EBIR_TEST_OS_LOGIN':'1'})
for x in ('BIR_AUTH_BYPASS','BIR_SFTP_LIVE'): env.pop(x,None)
suites=['legacy-unlock-one-pin','legacy-v020-lock','legacy-v020-computer','sign-out-mock','second-account']
log=open(root/'driver.log','w')
for s in suites:
 for n in (1,2,3):
  out=root/f'{s}-run{n}'; shutil.rmtree(out,ignore_errors=True); out.mkdir(parents=True,exist_ok=True)
  cmd=['python','scripts/e2e','windows',s,'--accounts','mock','--out',str(out/'runner'),'--launch-timeout','1800']
  log.write(f'RUN {s} {n}\n'); log.flush()
  p=subprocess.run(cmd,cwd=repo,env=env,stdout=open(out/'runner-out.txt','w'),stderr=subprocess.STDOUT)
  log.write(f'END {s} {n} rc={p.returncode}\n'); log.flush()
log.close()
