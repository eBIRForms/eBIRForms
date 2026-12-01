"""gpui-agent helpers for the kit proofs. Pacing: keys sent individually with measured sleeps."""
import json, subprocess, os, sys, time

TOKEN = '<redacted-local-loopback-token>'
CLI = os.path.expanduser('~/.cargo/bin/gpui-agent')

def run(args, addr):
    env = {**os.environ, 'GPUI_AGENT_TOKEN': TOKEN}
    p = subprocess.run([CLI] + args + ['--addr', addr], capture_output=True, env=env, timeout=30)
    try:
        return json.loads(p.stdout)
    except Exception:
        return {'ok': False, 'error': p.stdout.decode()[:200] + p.stderr.decode()[:200]}

def key(addr, target, k):
    return run(['key', target, k, '--no-read-back'], addr)

def type_text(addr, target, text):
    return run(['type', target, text, '--no-read-back'], addr)

def press(addr, target):
    return run(['press', target, '--no-read-back'], addr)

def click_node(addr, target):
    return run(['click', target, '--no-read-back'], addr)

def press_xy(addr, x, y):
    return run(['press', '--x', str(x), '--y', str(y), '--no-read-back'], addr)

def snapshot(addr):
    return run(['snapshot'], addr)

def value(addr, node_id):
    d = snapshot(addr)
    found = []
    def walk(n):
        if n.get('id') == node_id:
            found.append(n)
        for c in n.get('children', []): walk(c)
    try:
        for n in d['tree']['nodes']: walk(n)
    except Exception:
        return None
    return found[0].get('value') if found else None

def node(addr, node_id):
    d = snapshot(addr)
    found = []
    def walk(n):
        if n.get('id') == node_id:
            found.append(n)
        for c in n.get('children', []): walk(c)
    for n in d.get('tree', {}).get('nodes', []): walk(n)
    return found[0] if found else None

def screenshot(addr, outpath):
    return run(['screenshot', '--out', outpath], addr)

def paced_keys(addr, target, keys, interval_s):
    """Send keys/chords individually at a fixed pace. Returns list of ok flags."""
    oks = []
    for k in keys:
        r = key(addr, target, k)
        oks.append(bool(r.get('ok')))
        time.sleep(interval_s)
    return oks
