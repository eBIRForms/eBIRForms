import json,re,sys
from pathlib import Path
import numpy as np
from PIL import Image
sys.stdout.reconfigure(encoding='utf-8')
OVER16_MAX=8.0;MEAN_MAX=12.0;SHIFT_LIMIT=3
# The coarse search runs on a 1-in-LATTICE_STEP lattice; every reported shift is refined and
# reported in whole pixels, so SHIFT_LIMIT is a pixel limit.
LATTICE_STEP=4
PAGE_FILE=re.compile(r'^(?P<stem>.+)-page-(?P<page>[0-9]{2,})\.png$')

def read_rgb(path):
    with Image.open(path) as image:
        return np.asarray(image.convert('RGB'),dtype=np.int16)

def overlap(arr,dx,dy):
    height,width=arr.shape[:2]
    x0=max(0,dx);y0=max(0,dy)
    x1=min(width,width+dx);y1=min(height,height+dy)
    return arr[y0:y1,x0:x1]

def diff_at(ref,out,dx,dy):
    # Positive dx/dy means output is shifted right/down relative to reference.
    a=overlap(ref,-dx,-dy);b=overlap(out,dx,dy)
    rows=min(a.shape[0],b.shape[0]);cols=min(a.shape[1],b.shape[1])
    if rows<=0 or cols<=0:return None
    a=a[:rows,:cols];b=b[:rows,:cols]
    pixel_diff=np.mean(np.abs(a-b),axis=2,dtype=np.float32)
    return {'mean_diff':float(np.mean(pixel_diff)),'over16':float(np.count_nonzero(pixel_diff>16)/pixel_diff.size*100.0)}

def gray_lattice(array):
    small=array[::LATTICE_STEP,::LATTICE_STEP]
    return np.mean(small,axis=2,dtype=np.float32)

def center_fit_to_reference(ref,out):
    if ref.shape[:2]==out.shape[:2]:return out,{'adjusted':False,'width_delta':0,'height_delta':0}
    rh,rw=ref.shape[:2];oh,ow=out.shape[:2]
    canvas=np.full_like(ref,255)
    def span(rl,ol):
      if ol>=rl:
        ss=(ol-rl)//2;return ss,ss+rl,0,rl
      ts=(rl-ol)//2;return 0,ol,ts,ol
    sx0,sx1,tx0,xlen=span(rw,ow);sy0,sy1,ty0,ylen=span(rh,oh)
    canvas[ty0:ty0+ylen,tx0:tx0+xlen]=out[sy0:sy1,sx0:sx1]
    return canvas,{'adjusted':True,'width_delta':ow-rw,'height_delta':oh-rh}

def shift_error_passes(metrics):
    return metrics['mean_diff']<=MEAN_MAX and metrics['over16']<=OVER16_MAX

def best_shift(ref,out,limit=SHIFT_LIMIT):
    """Best alignment of out against ref, in pixels.

    A coarse search on the lattice finds the neighbourhood; the exact pixel offset is then
    searched one lattice step around it. The window is not clamped to the limit, so an
    alignment outside SHIFT_LIMIT is reported as itself and fails, never collapsed onto the
    nearest allowed offset.
    """
    if ref.shape==out.shape and np.array_equal(ref,out):
      return {'dx':0,'dy':0,'mean_diff':0.0,'over16':0.0}
    small_ref=gray_lattice(ref);small_out=gray_lattice(out)
    coarse=-(-limit//LATTICE_STEP)+1
    best=None
    for dy in range(-coarse,coarse+1):
      for dx in range(-coarse,coarse+1):
        a=overlap(small_ref,-dx,-dy);b=overlap(small_out,dx,dy)
        rows=min(a.shape[0],b.shape[0]);cols=min(a.shape[1],b.shape[1])
        if rows<=0 or cols<=0:continue
        value=float(np.mean(np.abs(a[:rows,:cols]-b[:rows,:cols])))
        # Equal scores keep the smaller shift, so a tie never moves the refine window away from it.
        if best is None or (value,abs(dx)+abs(dy))<(best[2],abs(best[0])+abs(best[1])):best=(dx,dy,value)
    if best is None:return None
    cx=best[0]*LATTICE_STEP;cy=best[1]*LATTICE_STEP
    candidates=[]
    for dy in range(cy-LATTICE_STEP,cy+LATTICE_STEP+1):
      for dx in range(cx-LATTICE_STEP,cx+LATTICE_STEP+1):
        exact=diff_at(ref,out,dx,dy)
        if exact is not None:candidates.append({'dx':dx,'dy':dy,**exact})
    if not candidates:return None
    ranked=[c for c in candidates if shift_error_passes(c)] or candidates
    return min(ranked,key=lambda c:(c['mean_diff'],c['over16'],abs(c['dx'])+abs(c['dy'])))

def page_files(directory,stem):
    """Page numbers of every <stem>-page-NN.png file in directory."""
    numbers=[]
    if directory.is_dir():
      for path in directory.iterdir():
        match=PAGE_FILE.match(path.name)
        if match and match.group('stem')==stem:numbers.append(int(match.group('page')))
    return sorted(numbers)

def parse_args(argv):
    if len(argv)<2:
      raise SystemExit('usage: compare_gate.py GATE_OUT_DIR [--expect EXPECTED_CORPUS_JSON] [--prefix PREFIX] [--title TITLE]')
    base=Path(argv[1])
    expect_path=None
    prefix='windows-gate'
    title='Windows native print gate report'
    index=2
    while index<len(argv):
      flag=argv[index]
      if flag=='--expect' and index+1<len(argv):
        expect_path=Path(argv[index+1]);index+=2
      elif flag=='--prefix' and index+1<len(argv):
        prefix=argv[index+1];index+=2
      elif flag=='--title' and index+1<len(argv):
        title=argv[index+1];index+=2
      else:
        raise SystemExit('usage: compare_gate.py GATE_OUT_DIR [--expect EXPECTED_CORPUS_JSON] [--prefix PREFIX] [--title TITLE]')
    return base,expect_path,prefix,title

def compare_images(reference_path,candidate_path):
    ref=read_rgb(reference_path);out=read_rgb(candidate_path)
    fitted,fit=center_fit_to_reference(ref,out)
    size_within=abs(fit['width_delta'])<=3 and abs(fit['height_delta'])<=3
    m=best_shift(ref,fitted)
    if m is None:return {'error':'no overlap','pass':False}
    return {'over16':m['over16'],'mean_diff':m['mean_diff'],'shift_x':m['dx'],'shift_y':m['dy'],'width_delta':fit['width_delta'],'height_delta':fit['height_delta'],'pass':size_within and abs(m['dx'])<=SHIFT_LIMIT and abs(m['dy'])<=SHIFT_LIMIT and m['over16']<=OVER16_MAX and m['mean_diff']<=MEAN_MAX}

def main():
    base,expect_path,prefix,title=parse_args(sys.argv)
    manifest=json.load(open(base/'windows-gate-manifest.json',encoding='utf-8'))
    pages=manifest['pages']
    results=[]
    for p in pages:
      rp=base/'raster150'/p['file'];pp=base/'pdfium150'/p['file']
      row={'stem':p['stem'],'page':p['page']}
      if rp.exists() and pp.exists():
        row.update(compare_images(pp,rp))
      else:
        row['error']='missing normalized raster side'
      results.append(row)
    sample_rows=[]
    for s in manifest['samples']:
      rows=[r for r in results if r['stem']==s['stem']]
      # Both sides must have exactly the same pages: an extra or missing page on either side fails.
      manifest_pages=sorted(r['page'] for r in rows)
      raster_pages=page_files(base/'raster150',s['stem']);pdfium_pages=page_files(base/'pdfium150',s['stem'])
      pages_match=manifest_pages==raster_pages==pdfium_pages
      passed=bool(rows) and pages_match and all(r.get('pass') for r in rows) and not s.get('error') and s.get('pdf_bytes_equal')
      sample_rows.append({'stem':s['stem'],'slug':s['slug'],'kind':s['kind'],'pages':len(rows),'raster_pages':len(raster_pages),'pdfium_pages':len(pdfium_pages),'pages_match':pages_match,'pass':passed,'error':s.get('error'),'pdf_bytes_equal':s.get('pdf_bytes_equal'),'pdf_sha256':s.get('pdf_sha256'),'pdf_repeat_sha256':s.get('pdf_repeat_sha256')})
    wrong_page=[]
    for s in sample_rows:
      rows=sorted([r for r in results if r['stem']==s['stem']],key=lambda x:x['page'])
      if len(rows)>=2:
        f1=base/'raster150'/f"{s['stem']}-page-01.png";f2=base/'pdfium150'/f"{s['stem']}-page-02.png"
        if f1.exists() and f2.exists():
          r=compare_images(f2,f1);r.update({'stem':s['stem'],'pair':'page1-vs-page2','expected_pass':False})
          wrong_page.append(r)
    wrong_form=[]
    for kind in ['blank','filled']:
      candidates=[s for s in sample_rows if s['kind']==kind and (base/'raster150'/f"{s['stem']}-page-01.png").exists() and (base/'pdfium150'/f"{s['stem']}-page-01.png").exists()]
      # A wrong-form control must use a different slug. For filled samples keep one sample per slug.
      by_slug={}
      for s in candidates:by_slug.setdefault(s['slug'],s['stem'])
      stems=[by_slug[slug] for slug in sorted(by_slug)]
      if len(stems)>=2:
        for i,stem in enumerate(stems):
          other=stems[(i+1)%len(stems)]
          r=compare_images(base/'pdfium150'/f'{other}-page-01.png',base/'raster150'/f'{stem}-page-01.png')
          r.update({'stem':stem,'other':other,'kind':kind,'expected_pass':False})
          wrong_form.append(r)
    pdfium_manifest=base/'pdfium150-manifest.json'
    pdfium_errors=[]
    if pdfium_manifest.exists():
      try:
        pdfium_errors=json.load(open(pdfium_manifest,encoding='utf-8')).get('errors') or []
      except (OSError,ValueError) as error:
        pdfium_errors=[{'error':f'pdfium150-manifest.json could not be read: {error}'}]
    else:
      pdfium_errors=[{'error':'missing pdfium150-manifest.json'}]
    correct_pass=sum(1 for r in results if r.get('pass'))
    blank=[s for s in sample_rows if s['kind']=='blank'];filled=[s for s in sample_rows if s['kind']=='filled']
    worst=sorted([r for r in results if 'over16' in r],key=lambda r:(-r['over16'],-r['mean_diff']))[:15]
    report={
      'thresholds':{'over16_max':OVER16_MAX,'mean_diff_max':MEAN_MAX,'shift_limit':SHIFT_LIMIT},
      'samples_total':len(sample_rows),'samples_pass':sum(s['pass'] for s in sample_rows),
      'blank_total':len(blank),'blank_pass':sum(s['pass'] for s in blank),
      'filled_total':len(filled),'filled_pass':sum(s['pass'] for s in filled),
      'pages_total':len(results),'pages_pass':correct_pass,
      'pdf_equal_total':sum(1 for s in sample_rows if s.get('pdf_sha256')),'pdf_equal_pass':sum(1 for s in sample_rows if s.get('pdf_bytes_equal')),
      'generation_errors':[{'stem':s['stem'],'kind':s['kind'],'error':s['error']} for s in sample_rows if s.get('error')],
      'wrong_page_controls_total':len(wrong_page),'wrong_page_controls_rejected':sum(1 for r in wrong_page if not r['pass']),
      'wrong_form_controls_total':len(wrong_form),'wrong_form_controls_rejected':sum(1 for r in wrong_form if not r['pass']),
      'pdfium_errors':pdfium_errors,
      'worst_pages':worst,
      'samples':sample_rows,'pages':results,'wrong_page_controls':wrong_page,'wrong_form_controls':wrong_form,
    }
    failures=[]
    if not sample_rows:
      failures.append('zero samples')
    page_count_mismatches=[s['stem'] for s in sample_rows if not s['pages_match']]
    report['page_count_mismatches']=page_count_mismatches
    if page_count_mismatches:
      failures.append(f"{len(page_count_mismatches)} sample(s) have different page counts in the manifest, the native raster and pdfium")
    if expect_path is not None:
      expected=set(json.load(open(expect_path,encoding='utf-8'))['stems'])
      found=[s['stem'] for s in sample_rows]
      missing=sorted(expected-set(found));extra=sorted(set(found)-expected)
      duplicates=sorted({stem for stem in found if found.count(stem)>1})
      report['corpus']={'expected':len(expected),'found':len(found),'missing':missing,'extra':extra,'duplicates':duplicates}
      if missing or extra or duplicates:
        failures.append(f"corpus differs from the pinned corpus: {len(missing)} missing, {len(extra)} extra, {len(duplicates)} duplicated")
    failed_samples=[s for s in sample_rows if not s['pass']]
    if failed_samples:
      failures.append(f"{len(failed_samples)} sample(s) failed")
    failed_pages=[r for r in results if not r.get('pass')]
    if failed_pages:
      failures.append(f"{len(failed_pages)} page(s) failed")
    if report['generation_errors']:
      failures.append(f"{len(report['generation_errors'])} generation error(s)")
    if pdfium_errors:
      failures.append(f"{len(pdfium_errors)} pdfium error(s)")
    wrong_page_passed=[r for r in wrong_page if r.get('pass')]
    if wrong_page_passed:
      failures.append(f"{len(wrong_page_passed)} wrong-page control(s) were not rejected")
    wrong_form_passed=[r for r in wrong_form if r.get('pass')]
    if wrong_form_passed:
      failures.append(f"{len(wrong_form_passed)} wrong-form control(s) were not rejected")
    report['fail_closed_errors']=failures
    json.dump(report,open(base/f'{prefix}-report.json','w',encoding='utf-8'),indent=2)
    lines=[f'# {title}\n']
    for key in ['samples_total','samples_pass','blank_total','blank_pass','filled_total','filled_pass','pages_total','pages_pass','pdf_equal_total','pdf_equal_pass','wrong_page_controls_total','wrong_page_controls_rejected','wrong_form_controls_total','wrong_form_controls_rejected']:
      lines.append(f'- {key}: {report[key]}')
    lines.append('\n## Worst pages\n')
    lines.append('| stem | page | over16 % | mean diff | shift | pass |')
    lines.append('|---|---:|---:|---:|---|---|')
    for r in worst:lines.append(f"| {r['stem']} | {r['page']} | {r['over16']:.2f} | {r['mean_diff']:.2f} | ({r['shift_x']},{r['shift_y']}) | {r['pass']} |")
    lines.append('\n## Generation errors\n')
    for e in report['generation_errors'][:100]:lines.append(f"- {e['kind']} `{e['stem']}`: {e['error']}")
    lines.append('\n## Pdfium errors\n')
    for e in pdfium_errors[:100]:lines.append(f"- `{e.get('stem','pdfium')}`: {e.get('error')}")
    lines.append('\n## Fail-closed errors\n')
    for error in failures:lines.append(f'- {error}')
    (base/f'{prefix}-report.md').write_text('\n'.join(lines)+'\n',encoding='utf-8')
    print(json.dumps({k:report[k] for k in ['samples_total','samples_pass','blank_total','blank_pass','filled_total','filled_pass','pages_total','pages_pass','pdf_equal_total','pdf_equal_pass','wrong_page_controls_total','wrong_page_controls_rejected','wrong_form_controls_total','wrong_form_controls_rejected']},indent=2))
    if failures:
      print(f'{prefix} fail-closed: '+'; '.join(failures),file=sys.stderr)
      return 1
    return 0
if __name__=='__main__':raise SystemExit(main())
