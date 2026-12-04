#!/usr/bin/env python3
import datetime as dt
import importlib.util
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import time

ROOT = Path('/Users/devin/repos/main403')
OUTROOT = Path('/Users/devin/BuwizNsh/evidence/main403-handoff-probe')
SUITE = OUTROOT / 'suite-files'
spec = importlib.util.spec_from_file_location('e2e_runner', ROOT / 'scripts/e2e/runner.py')
E = importlib.util.module_from_spec(spec)
spec.loader.exec_module(E)
CLI = '/Users/devin/BuwizNsh/tools-queue876873-agent/bin/gpui-agent'
JUST = shutil.which('just') or 'just'
ADDR = '127.0.0.1:17421'
PIN = '1357'

PARAMS = {
 'tin':'11111111400000','name':'E2E OWNER TAXPAYER','address':'1 TEST ST','zip':'1000','rdo':'040',
 'start_option':'new-tp-start-opt-none','tin_root':'111111114','owner_tin_root':'111111114',
 'client_tin':'00065432100000','client_tin_root':'000654321','client_name':'E2E CLIENT TAXPAYER',
 'pin':PIN,'client_pin':'4321'
}


def nodes(snapshot):
    return list(E.tree_nodes(snapshot))

def by_id(snapshot, wanted):
    for node in nodes(snapshot):
        if node.get('id') == wanted:
            return node
    return None

def ids(agent):
    return {n.get('id') for n in nodes(agent.snapshot())}

def wait_id(agent, wanted, timeout_s=15, present=True):
    deadline = time.monotonic() + timeout_s
    last = set()
    while time.monotonic() < deadline:
        last = ids(agent)
        if (wanted in last) == present:
            return True
        time.sleep(0.2)
    raise RuntimeError(f'{wanted} did not become {"present" if present else "absent"}; last={sorted(x for x in last if x)[:100]}')

def action(agent, label, *args, timeout=45, input_text=None):
    code, out, err = agent.run(*args, timeout=timeout, input_text=input_text)
    row = {'label': label, 'args': [str(a) for a in args], 'code': code, 'stdout_tail': out[-1000:], 'stderr_tail': err[-1000:]}
    if code:
        row['error'] = (err or out).strip()[-500:]
    return row

def must_action(agent, actions, label, *args, timeout=45, input_text=None):
    row = action(agent, label, *args, timeout=timeout, input_text=input_text)
    actions.append(row)
    if row['code']:
        raise RuntimeError(f'{label} failed: {row.get("error") or "gpui-agent refused"}')
    return row

def save_snapshot(agent, out, name):
    data = agent.snapshot()
    path = out / f'{name}.json'
    path.write_text(json.dumps(data, indent=1), encoding='utf-8')
    return str(path)

def save_shot(agent, out, name):
    path = out / f'{name}.png'
    code, stdout, stderr = agent.run('screenshot', '--out', str(path), '--inline', timeout=30)
    if code or not path.exists():
        # On this host the file may be local already; retry without inline once.
        code2, stdout2, stderr2 = agent.run('screenshot', '--out', str(path), timeout=30)
        if code2 or not path.exists():
            raise RuntimeError(f'screenshot {name} failed: {(stderr or stdout or stderr2 or stdout2)[-300:]}')
    return str(path)

def capture(agent, out, name):
    return {'tree': save_snapshot(agent, out, name), 'screenshot': save_shot(agent, out, name)}

def run_recipe(agent, path, params, folder, entry_timeout=120):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    receipt = folder / 'receipt.json'
    args = ['recipe', '--schema', str(E.SCHEMA), 'run', str(path)]
    used = E.placeholders(Path(path))
    for key in sorted(used):
        if key not in params:
            raise RuntimeError(f'{path.name}: missing param {key}')
        args += ['--set', f'{key}={params[key]}']
    args += ['--receipt-out', str(receipt), '--screenshot-dir', str(folder), '--screenshot-flagged']
    code, stdout, stderr = agent.run(*args, timeout=entry_timeout)
    if code:
        raise RuntimeError(f'recipe {Path(path).name} failed: {(stderr or stdout).strip()[-700:]}')
    if not receipt.exists():
        raise RuntimeError(f'recipe {Path(path).name} wrote no receipt')
    return json.loads(receipt.read_text())

def input_summary(snapshot):
    node = by_id(snapshot, 'settings-client-handoff-owner-cells') or {}
    switch = by_id(snapshot, 'settings-client-handoff-switch') or {}
    row = by_id(snapshot, 'settings-client-handoff-owner')
    texts = []
    def walk(item):
        if isinstance(item, dict):
            if item.get('role') in ('note','text','button','switch','textbox'):
                val = item.get('name') or item.get('value')
                if isinstance(val, str) and val and len(val) < 160:
                    texts.append(val)
            for child in (item.get('children') or item.get('nodes') or []):
                walk(child)
        elif isinstance(item, list):
            for child in item: walk(child)
    walk(snapshot.get('tree', snapshot))
    interesting = [t for t in texts if any(x in t.lower() for x in ['pin', 'wrong', 'type all', 'hand this device', 'turn on', 'turn off', 'cancel'])]
    return {
      'owner_row_present': row is not None,
      'input_present': bool(node),
      'input_value': node.get('value'),
      'input_value_length': len(node.get('value') or ''),
      'input_focused': node.get('focused'),
      'input_states': node.get('states'),
      'turn_button_enabled': (by_id(snapshot, 'settings-client-handoff-off') or {}).get('enabled'),
      'switch_checked': switch.get('checked'),
      'switch_states': switch.get('states'),
      'interesting_texts': interesting[-30:],
    }

def navigate_to_handoff(agent):
    wait_id(agent, 'nb-avatar', 20)
    a=[]
    must_action(agent,a,'open account menu','click','nb-avatar')
    wait_id(agent, 'nb-menu-settings', 8)
    must_action(agent,a,'open settings','click','nb-menu-settings')
    wait_id(agent, 'settings-nav-account', 10)
    must_action(agent,a,'open account settings','click','settings-nav-account')
    wait_id(agent, 'settings-security', 10)
    return a

def probe(agent, out, method):
    probe_dir = out / 'probe'
    probe_dir.mkdir(exist_ok=True)
    result = {'method': method, 'captures': {}, 'actions': [], 'states': {}}
    result['actions'] += navigate_to_handoff(agent)
    result['captures']['before_row'] = capture(agent, probe_dir, '01-before-row')
    must_action(agent,result['actions'],'open handoff owner pin','click','settings-client-handoff-switch')
    wait_id(agent, 'settings-client-handoff-owner-cells', 8)
    result['captures']['before_input'] = capture(agent, probe_dir, '02-before-input')
    result['states']['before_input'] = input_summary(agent.snapshot())
    if method == 'type':
        must_action(agent,result['actions'],'focus pin cells','press','settings-client-handoff-owner-cells')
        must_action(agent,result['actions'],'type owner pin','type','settings-client-handoff-owner-cells',PIN)
    elif method == 'setvalue':
        must_action(agent,result['actions'],'set owner pin value','set-value','settings-client-handoff-owner-cells',PIN)
    else:
        raise ValueError(method)
    result['captures']['after_input'] = capture(agent, probe_dir, '03-after-input')
    after_input_snapshot = agent.snapshot()
    result['states']['after_input'] = input_summary(after_input_snapshot)
    must_action(agent,result['actions'],'tap turn on','click','settings-client-handoff-off')
    result['captures']['after_turn_click'] = capture(agent, probe_dir, '04-after-turn-click')
    result['states']['after_turn_click'] = input_summary(agent.snapshot())
    deadline = time.monotonic() + 10
    final = agent.snapshot()
    while time.monotonic() < deadline:
        final = agent.snapshot()
        summ = input_summary(final)
        if not summ['owner_row_present'] and summ['switch_checked'] is True:
            break
        time.sleep(0.25)
    result['captures']['final'] = capture(agent, probe_dir, '05-final')
    result['states']['final'] = input_summary(final)
    result['completed'] = (not result['states']['final']['owner_row_present']) and result['states']['final']['switch_checked'] is True
    # Diagnostic only after the scored outcome is captured: a second tap distinguishes a missed first tap from a state/input failure.
    if not result['completed']:
        must_action(agent,result['actions'],'diagnostic second tap turn on','click','settings-client-handoff-off')
        time.sleep(1.0)
        diag = agent.snapshot()
        result['captures']['diagnostic_second_click'] = capture(agent, probe_dir, '06-diagnostic-second-click')
        result['states']['diagnostic_second_click'] = input_summary(diag)
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            diag = agent.snapshot()
            summ = input_summary(diag)
            if not summ['owner_row_present'] and summ['switch_checked'] is True:
                break
            time.sleep(0.25)
        result['captures']['diagnostic_final'] = capture(agent, probe_dir, '07-diagnostic-final')
        result['states']['diagnostic_final'] = input_summary(diag)
        result['completed_after_second_click'] = (not result['states']['diagnostic_final']['owner_row_present']) and result['states']['diagnostic_final']['switch_checked'] is True
    (probe_dir / 'probe-result.json').write_text(json.dumps(result, indent=1), encoding='utf-8')
    return result

def base_env():
    env = dict(os.environ)
    env.pop('BIR_AUTH_BYPASS', None)
    env['BUWIZ_NO_KEYCHAIN'] = '1'
    env['EBIR_TEST_ENV'] = '1'
    env['BIR_SFTP_DRY_RUN'] = '1'
    env['CARGO_INCREMENTAL'] = '0'
    env['NSH_TOOLS'] = '/Users/devin/BuwizNsh/tools-queue876873'
    env['CARGO_TARGET_DIR'] = '/Users/devin/BuwizNsh/target-main403'
    env['PATH'] = '/Users/devin/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:/Users/devin/BuwizNsh/tools-queue876873-agent/bin:/Users/devin/BuwizNsh/tools-queue876873/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin'
    return env

def run_one(method, index, label_prefix='iphone'):
    stamp = dt.datetime.now().strftime('%Y%m%d-%H%M%S')
    out = OUTROOT / f'{label_prefix}-{method}-{index}'
    out.mkdir(parents=True, exist_ok=True)
    token = secrets.token_hex(16)
    mock_db, device = E.default_database('ios', stamp, accounts='mock')
    environ = base_env()
    fixtures = E.mock_account_params()
    secrets_list = [token] + [fixtures[f'code_{n}'] for n in range(1,9)] + [fixtures['owner_pin']]
    log = E.RunLog(out / 'run.log', secrets_=secrets_list, echo=True)
    env = E.launch_env(environ, token, ADDR, accounts='mock', device_dir=device, database_path=mock_db, test_run_dir=out)
    proc = mock_proc = recorder = None
    meta = {'method': method, 'index': index, 'out': str(out), 'started': stamp, 'device_dir': str(device), 'db': str(mock_db)}
    try:
        E.prepare_mock_device_dir(device)
        mock_proc = E.start_mock_account(JUST, env, out, log, 120)
        account_state = E.pin_account_state(env, mock_db)
        if not E.remove_files(account_state, log):
            raise RuntimeError('stale sign-in state could not be removed')
        proc = E.launch('ios', mock_db, env, out, log, JUST)
        agent = E.Agent(CLI, ADDR, env, log, reply_timeout_ms=30000)
        if not E.wait_for(agent, proc, 240, log, 'window plane'):
            raise RuntimeError('window plane not ready')
        E.wait_for_device_marker(device, proc, out / 'app.log', log, timeout_s=10)
        E.assert_sign_in_gate(agent)
        data = E.Agent(CLI, E.data_plane(ADDR), env, log, reply_timeout_ms=30000)
        context = {'target':'ios','device_dir':device}
        params = {**PARAMS, **fixtures}
        meta['sign_in'] = run_recipe(agent, SUITE/'sign-in-mock-fresh.wants', params, out/'01-sign-in')
        if not E.mock_layout_is_proven(data, context, log, need_database=True):
            raise RuntimeError('rooms-mode database proof failed: ' + str(context.get('layout_error')))
        meta['setup_start'] = run_recipe(agent, SUITE/'setup-start.wants', params, out/'02-setup-start')
        snap = agent.snapshot()
        spec_resolve = {'role':['textbox','textfield'],'name_regex':'^TIN, 9 digits'}
        tin_field = E.resolve(spec_resolve, snap) or 'new-tp-tin'
        params['tin_field'] = tin_field
        meta['tin_field'] = tin_field
        meta['sign_up'] = run_recipe(agent, SUITE/'sign-up-phone.json', params, out/'03-sign-up')
        meta['client_second_profile'] = run_recipe(data, SUITE/'client-second-profile.json', params, out/'04-client-second-profile')
        (out/'05-probe').mkdir(exist_ok=True)
        recorder = E.Recorder('ios', out/'05-probe', env, log) if label_prefix == 'iphone' else None
        try:
            meta['probe'] = probe(agent, out, method)
        finally:
            if recorder:
                meta['recording'] = recorder.stop()
        meta['ok'] = True
        return meta
    except Exception as error:
        meta['ok'] = False
        meta['error'] = str(error)
        try:
            if proc and proc.poll() is None:
                agent = E.Agent(CLI, ADDR, env, log, reply_timeout_ms=30000)
                save_snapshot(agent, out, 'error-tree')
                save_shot(agent, out, 'error')
        except Exception as capture_error:
            meta['capture_error'] = str(capture_error)
        return meta
    finally:
        if recorder and not meta.get('recording'):
            try: recorder.stop()
            except Exception: pass
        if proc:
            E.stop(proc, log)
        if mock_proc:
            E.stop_mock_account(mock_proc, log)
        E.remove_mock_scratch(device, log)
        (out / 'run-meta.json').write_text(json.dumps(meta, indent=1), encoding='utf-8')
        print('RUNMETA', json.dumps({'out':str(out),'ok':meta.get('ok'),'error':meta.get('error'),'completed':(meta.get('probe') or {}).get('completed'),'after_second':(meta.get('probe') or {}).get('completed_after_second_click')}))

def main():
    method = sys.argv[1]
    index = sys.argv[2] if len(sys.argv) > 2 else '1'
    prefix = sys.argv[3] if len(sys.argv) > 3 else 'iphone'
    meta = run_one(method, index, prefix)
    raise SystemExit(0 if meta.get('ok') else 1)

if __name__ == '__main__':
    main()
