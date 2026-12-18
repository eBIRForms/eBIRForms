
from collections import Counter
import sys, os, re, json, subprocess, glob
from multiprocessing import Pool

DARK = 0.5          # every colour component below this counts as ink
THIN = 1.3          # pt: a rect this thin across is a line
THICK = 4.5         # pt: a dark rect up to this thick across is a rule
SKIP_CROSS = set('_|-—–/\\()[]{}.,:;')

def parse_trace(pdf, page):
    out = subprocess.run(['mutool', 'trace', pdf, str(page)], capture_output=True, text=True).stdout
    rects = []
    for m in re.finditer(r'<fill_path ([^>]*)>(.*?)</fill_path>', out, re.S):
        attrs, body = m.group(1), m.group(2)
        col = re.search(r' color="([^"]*)"', attrs); tr = re.search(r'transform="([^"]*)"', attrs)
        if not col or not tr: continue
        c = [float(v) for v in col.group(1).split()]
        dark = all(v < DARK for v in c) if len(c) in (1, 3) else (len(c) == 4 and c[3] > 0.5)
        t = [float(v) for v in tr.group(1).split()]
        pts = re.findall(r'<(?:moveto|lineto) x="([-\d.e]+)" y="([-\d.e]+)"/>', body)
        if len(pts) < 4 or '<curveto' in body: continue
        X = [t[0]*float(x) + t[2]*float(y) + t[4] for x, y in pts]; Y = [t[1]*float(x) + t[3]*float(y) + t[5] for x, y in pts]
        x0, x1, y0, y1 = min(X), max(X), min(Y), max(Y)
        # axis-aligned rectangles only
        if not all(any(abs(px - e) < 0.01 for e in (x0, x1)) and any(abs(py - e) < 0.01 for e in (y0, y1)) for px, py in zip(X, Y)): continue
        rects.append({'x0': x0, 'y0': y0, 'x1': x1, 'y1': y1, 'dark': dark, 'col': c})
    return rects

def parse_text(pdf, page):
    out = subprocess.run(['mutool', 'draw', '-F', 'stext', '-o', '-', pdf, str(page)], capture_output=True, text=True).stdout
    chars = []; line_id = 0
    for lm in re.finditer(r'<line [^>]*>(.*?)</line>', out, re.S):
        line_id += 1
        size = None
        for part in re.finditer(r'<font name="([^"]*)" size="([\d.]+)"|<char c="([^"]*)" quad="([^"]*)" x="([-\d.]+)" y="([-\d.]+)"', lm.group(1)):
            if part.group(1):
                font, size = part.group(1), float(part.group(2)); continue
            ch = part.group(3)
            if ch.strip() == '' : continue
            q = [float(v) for v in part.group(4).split()]
            chars.append({'c': ch.replace('&amp;', '&').replace('&lt;', '<').replace('&gt;', '>').replace('&quot;', '"'), 'x0': min(q[0::2]), 'x1': max(q[0::2]), 'y0': min(q[1::2]), 'y1': max(q[1::2]),
                          'ox': float(part.group(5)), 'base': float(part.group(6)), 'line': line_id, 'size': size, 'font': font})
    return chars

def inter(a, b):
    return max(0.0, min(a['x1'], b['x1']) - max(a['x0'], b['x0'])), max(0.0, min(a['y1'], b['y1']) - max(a['y0'], b['y0']))

def load_cells(pdf):
    p = pdf[:-4] + '.cells.json'
    if not os.path.exists(p): return None
    return [pg['cells'] for pg in json.load(open(p))['papers'][0]['pages']]

def check_page(job):
    pdf, page = job
    rects = parse_trace(pdf, page); chars = parse_text(pdf, page)
    allcells = load_cells(pdf); cells = allcells[page - 1] if allcells and page - 1 < len(allcells) else []
    def cell_of(c):
        cx, cy = (c['x0'] + c['x1']) / 2, (c['y0'] + c['y1']) / 2
        for cell in cells:
            if cell['x'] <= cx <= cell['x'] + cell['w'] and cell['y'] <= cy <= cell['y'] + cell['h']: return cell
        return None
    blank_keys = set()
    bdir = os.environ.get('BLANK_DIR')
    if bdir:
        slug = json.load(open(pdf[:-4] + '.cells.json'))['slug'] if os.path.exists(pdf[:-4] + '.cells.json') else None
        bpdf = os.path.join(bdir, (slug or '') + '.pdf')
        if slug and os.path.exists(bpdf) and page <= pages(bpdf):
            blank_keys = {(b['c'], round(b['ox'] * 2) / 2, round(b['base'] * 2) / 2) for b in parse_text(bpdf, page)}
    # The form's own text inside a box (a row number, a code prefix such as "XA"): what a
    # print with every field empty (BARE_DIR) still shows. It is no value, and the value
    # typed after it follows its size.
    bare_keys = set()
    bare = os.environ.get('BARE_DIR')
    if bare:
        slug = json.load(open(pdf[:-4] + '.cells.json'))['slug'] if os.path.exists(pdf[:-4] + '.cells.json') else None
        bpdf = os.path.join(bare, (slug or '') + '.pdf')
        if slug and os.path.exists(bpdf) and page <= pages(bpdf):
            bare_keys = {(b['c'], round(b['ox'] * 2) / 2, round(b['base'] * 2) / 2) for b in parse_text(bpdf, page)}
    own_cells = set()
    for c in chars:
        key = (c['c'], round(c['ox'] * 2) / 2, round(c['base'] * 2) / 2)
        own = key in bare_keys
        c['caption'] = own or key in blank_keys
        c['cell'] = None if c['caption'] else cell_of(c)
        if own:
            cell = cell_of(c)
            if cell: own_cells.add(cell['id'])
    lines = [r for r in rects if r['dark'] and min(r['x1'] - r['x0'], r['y1'] - r['y0']) <= THIN and max(r['x1'] - r['x0'], r['y1'] - r['y0']) > 1.0]
    hl = [r for r in lines if (r['x1'] - r['x0']) >= (r['y1'] - r['y0'])]; vl = [r for r in lines if (r['x1'] - r['x0']) < (r['y1'] - r['y0'])]
    rules = [r for r in rects if r['dark'] and THIN < min(r['x1'] - r['x0'], r['y1'] - r['y0']) <= THICK and max(r['x1'] - r['x0'], r['y1'] - r['y0']) > 10.0]
    f = []
    # 1. text over text: ink boxes of glyphs from different text lines overlap
    cs = sorted(chars, key=lambda c: c['x0'])
    for i, a in enumerate(cs):
        for b in cs[i + 1:]:
            if b['x0'] >= a['x1']: break
            if a['line'] == b['line']: continue
            w, h = inter(a, b)
            if w * h <= 0: continue
            sm = min((a['x1'] - a['x0']) * (a['y1'] - a['y0']), (b['x1'] - b['x0']) * (b['y1'] - b['y0']))
            if sm > 0 and w * h / sm > 0.2 and w > 0.4 and h > 0.4:
                f.append({'check': ('value' if (a['cell'] or b['cell']) else 'caption') + ' over text', 'box': [min(a['x0'], b['x0']), min(a['y0'], b['y0']), max(a['x1'], b['x1']), max(a['y1'], b['y1'])], 'what': f"'{a['c']}' and '{b['c']}' overlap {w:.2f} x {h:.2f} pt"})
    # A peso sign is a capital P before a digit with a short rule through its stem
    # (at most 12 pt long and 1 pt thick, between the P's top and baseline): the
    # strike is part of the sign, not a line the caption runs into.
    def peso_strike(i, r):
        c = chars[i]
        if c['c'] != 'P' or r['x1'] - r['x0'] > 12.0 or r['y1'] - r['y0'] > 1.0 or r['y0'] < c['y0'] or r['y1'] > c['y1']: return False
        nxt = chars[i + 1] if i + 1 < len(chars) and chars[i + 1]['line'] == c['line'] else None
        return bool(nxt and nxt['c'].isdigit())
    # 2. text crossing a line: the glyph's ink box runs into a line by more than 0.3 pt
    for i, c in enumerate(chars):
        if c['c'] in SKIP_CROSS: continue
        ink = {'x0': c['x0'] + 0.15 * (c['x1'] - c['x0']), 'x1': c['x1'] - 0.15 * (c['x1'] - c['x0']), 'y0': c['y0'], 'y1': c['y1']}
        for r in lines:
            w, h = inter(ink, r)
            if w > 0.3 and h > 0.3 and not peso_strike(i, r):
                f.append({'check': ('value' if c['cell'] else 'caption') + ' crosses a line', 'box': [c['x0'], c['y0'], c['x1'], c['y1']], 'what': f"'{c['c']}' ({c['size']:.1f} pt) runs {min(w, h):.2f} pt into a {'horizontal' if r in hl else 'vertical'} line"})
                break
        else:
            # 2b. the same against a thick rule (a band border), by more than 0.5 pt
            for r in rules:
                w, h = inter(ink, r)
                if w > 0.5 and h > 0.5:
                    f.append({'check': ('value' if c['cell'] else 'caption') + ' crosses a thick rule', 'box': [c['x0'], c['y0'], c['x1'], c['y1']], 'what': f"'{c['c']}' ({c['size']:.1f} pt) runs {min(w, h):.2f} pt into a {(r['y1'] - r['y0']) if (r['x1'] - r['x0']) >= (r['y1'] - r['y0']) else (r['x1'] - r['x0']):.1f} pt rule"})
                    break
    # 3. a value in a comb box: its advance box centred on its slot, one baseline per cell
    slots = []
    bycell = {}
    for c in chars:
        cell = c['cell']
        if not cell: continue
        bycell.setdefault(cell['id'], (cell, []))[1].append(c)
    def drawn_edge(x, y0, y1):
        return any(abs((r['x0'] + r['x1']) / 2 - x) < 0.8 and r['y0'] < y1 and r['y1'] > y0 for r in vl)
    def drawn_slot(s):
        return drawn_edge(s['x'], s['y'], s['y'] + s['h']) and drawn_edge(s['x'] + s['w'], s['y'], s['y'] + s['h'])
    for cid, (cell, cs_) in bycell.items():
        if cell['comb_slots']:
            for c in cs_:
                cx = (c['x0'] + c['x1']) / 2
                slot = next((s for s in cell['comb_slots'] if s['x'] <= cx <= s['x'] + s['w']), None)
                if not slot or not drawn_slot(slot): continue
                slots.append(c)
                off = cx - (slot['x'] + slot['w'] / 2)
                if abs(off) > 0.5:
                    f.append({'check': 'value off-centre in its comb box', 'box': [slot['x'], slot['y'], slot['x'] + slot['w'], slot['y'] + slot['h']], 'what': f"'{c['c']}' sits {off:+.2f} pt from the centre of its {slot['w']:.2f} pt box"})
            bases = [c['base'] for c in cs_ if c in slots]
            if len(bases) > 1 and max(bases) - min(bases) > 0.2:
                f.append({'check': 'baselines disagree in one comb', 'box': [cell['x'], cell['y'], cell['x'] + cell['w'], cell['y'] + cell['h']], 'what': f"baselines span {max(bases) - min(bases):.2f} pt in {cell['id']}"})
        # 4. a value outside its own box
        for c in cs_:
            out_x = max(cell['x'] - c['x0'], c['x1'] - (cell['x'] + cell['w']), 0)
            out_y = max(cell['y'] - c['y0'], c['y1'] - (cell['y'] + cell['h']), 0)
            if out_x > 0.5 or out_y > 0.5:
                f.append({'check': 'value runs outside its box', 'box': [min(c['x0'], cell['x']), min(c['y0'], cell['y']), max(c['x1'], cell['x'] + cell['w']), max(c['y1'], cell['y'] + cell['h'])], 'what': f"'{c['c']}' runs {max(out_x, out_y):.2f} pt outside {cell['id']}"})
                break
    # 7. one table row, values at different sizes or heights (cells of one row: same top and height)
    rowsv = {}
    for cid, (cell, cs_) in bycell.items():
        if cell['comb_slots'] or not cs_: continue
        key = (round(cell['y'] * 2) / 2, round(cell['h'] * 2) / 2)
        sizes = sorted({round(c['size'], 2) for c in cs_}); base = sum(c['base'] for c in cs_) / len(cs_)
        if len({round(c['base'], 1) for c in cs_}) > 1: continue   # wrapped text: one cell, several lines
        rowsv.setdefault(key, []).append((cell, sizes[-1], base))
    for key, items in rowsv.items():
        if len(items) < 2: continue
        sized = [s for cell, s, _ in items if cell['id'] not in own_cells] or [s for _, s, _ in items]
        smax = max(sized); smin = min(sized)
        bmax = max(b for _, _, b in items); bmin = min(b for _, _, b in items)
        if smax - smin > 0.3 or bmax - bmin > 0.5:
            x0 = min(c['x'] for c, _, _ in items); x1 = max(c['x'] + c['w'] for c, _, _ in items)
            f.append({'check': 'values differ in one row', 'box': [x0, key[0], x1, key[0] + key[1]], 'what': f"{len(items)} values: sizes {smin:.1f}-{smax:.1f} pt, baselines span {bmax - bmin:.2f} pt"})
    # 8. one table row, amounts aligned to different sides of their boxes
    AMOUNT = re.compile(r'^\(?-?[\d,]*\d\.\d{2}\)?$')
    rowsa = {}
    for cid, (cell, cs_) in bycell.items():
        if cell['comb_slots'] or not cs_: continue
        text = ''.join(c['c'] for c in sorted(cs_, key=lambda c: c['x0'])).replace(' ', '')
        if not AMOUNT.match(text): continue
        gl = min(c['x0'] for c in cs_) - cell['x']; gr = cell['x'] + cell['w'] - max(c['x1'] for c in cs_)
        side = 'left' if gl < gr - 3 else 'right' if gr < gl - 3 else None
        if side:
            rowsa.setdefault(('row', round(cell['y'] * 2) / 2, round(cell['h'] * 2) / 2), []).append((cell, side, text))
            rowsa.setdefault(('column', round(cell['x'] * 2) / 2, round(cell['w'] * 2) / 2), []).append((cell, side, text))
    flagged = set()
    for key in sorted(rowsa, key=lambda k: k[0] != 'row'):     # rows first: a cell is reported once
        items = rowsa[key]
        sides = Counter(s for _, s, _ in items)
        if len(sides) < 2: continue
        odd = min(sides, key=lambda s: (sides[s], s == 'right'))
        for cell, side, text in items:
            if side == odd and cell['id'] not in flagged:
                flagged.add(cell['id'])
                f.append({'check': f'amounts align differently in one {key[0]}', 'box': [cell['x'], cell['y'], cell['x'] + cell['w'], cell['y'] + cell['h']], 'what': f"{cell['id']} '{text}' is {side}-aligned; {sides[[s for s in sides if s != odd][0]]} other amount(s) in the {key[0]} are not"})
    # 6. a value printed in a different face from the page's other values
    fam = lambda c: re.sub(r'[-,].*$', '', c['font'] or '')
    vf = Counter(fam(c) for c in chars if c['cell'])
    if vf:
        main = vf.most_common(1)[0][0]
        seen = set()
        for c in chars:
            if c['cell'] and fam(c) != main and c['cell']['id'] not in seen:
                seen.add(c['cell']['id'])
                cell = c['cell']
                f.append({'check': 'value in a different face', 'box': [cell['x'], cell['y'], cell['x'] + cell['w'], cell['y'] + cell['h']], 'what': f"{cell['id']} prints in {c['font']}; the page's other values use {main}"})
    # 5. lines that stop short of the line they should meet (gap 0.05..1.5 pt)
    def gaps(seg, cross, horiz):
        for s in seg:
            ends = [('start', s['x0']), ('end', s['x1'])] if horiz else [('start', s['y0']), ('end', s['y1'])]
            mid = (s['y0'] + s['y1']) / 2 if horiz else (s['x0'] + s['x1']) / 2
            for side, e in ends:
                touching = False; best = None
                for c in cross:
                    lo, hi = (c['y0'], c['y1']) if horiz else (c['x0'], c['x1'])
                    if not (lo - 0.05 <= mid <= hi + 0.05): continue
                    a0, a1 = (c['x0'], c['x1']) if horiz else (c['y0'], c['y1'])
                    if a0 - 0.05 <= e <= a1 + 0.05: touching = True; break
                    g = (a0 - e) if side == 'end' else (e - a1)
                    if 0.25 <= g < 1.5 and (best is None or g < best): best = g
                if touching or best is None: continue
                # continued by another collinear segment of the same direction?
                if any(o is not s and ((o['y0'] - 0.05 <= mid <= o['y1'] + 0.05) if horiz else (o['x0'] - 0.05 <= mid <= o['x1'] + 0.05)) and
                       (((o['x0'] - 0.1 <= e <= o['x1'] + 0.1) if horiz else (o['y0'] - 0.1 <= e <= o['y1'] + 0.1))) for o in seg): continue
                x, y = (e, mid) if horiz else (mid, e)
                f.append({'check': 'line stops short of its join', 'box': [x - 2, y - 2, x + 2, y + 2], 'what': f"{'horizontal' if horiz else 'vertical'} line {side} stops {best:.2f} pt before the line it meets"})
    gaps(hl, vl, True); gaps(vl, hl, False)
    return {'pdf': os.path.basename(pdf), 'page': page, 'findings': f, 'chars': len(chars), 'lines': len(lines), 'slots': len(slots)}

def pages(pdf):
    info = subprocess.run(['pdfinfo', pdf], capture_output=True, text=True).stdout
    return int(re.search(r'Pages:\s+(\d+)', info).group(1))

if __name__ == '__main__':
    indir, out = sys.argv[1], sys.argv[2]
    jobs = [(p, i) for p in sorted(glob.glob(os.path.join(indir, '*.pdf'))) for i in range(1, pages(p) + 1)]
    with Pool(int(os.environ.get('NATIVE_CHECK_JOBS', '3'))) as pool: res = pool.map(check_page, jobs)
    json.dump(res, open(out, 'w'), indent=1)
    from collections import Counter
    c = Counter(x['check'] for r in res for x in r['findings'])
    print(len(res), 'pages;', dict(c))
