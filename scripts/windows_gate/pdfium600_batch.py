import ctypes,json,math,os,sys,time
from pathlib import Path
import numpy as np
from PIL import Image

sys.stdout.reconfigure(encoding='utf-8')
DLL=os.environ.get("PDFIUM_DLL", str(Path(__file__).with_name("pdfium.dll")))
pdfium=ctypes.WinDLL(DLL)
pdfium.FPDF_LoadDocument.argtypes=[ctypes.c_char_p,ctypes.c_char_p];pdfium.FPDF_LoadDocument.restype=ctypes.c_void_p
pdfium.FPDF_GetPageCount.argtypes=[ctypes.c_void_p];pdfium.FPDF_GetPageCount.restype=ctypes.c_int
pdfium.FPDF_GetPageSizeByIndex.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.POINTER(ctypes.c_double),ctypes.POINTER(ctypes.c_double)];pdfium.FPDF_GetPageSizeByIndex.restype=ctypes.c_int
pdfium.FPDF_LoadPage.argtypes=[ctypes.c_void_p,ctypes.c_int];pdfium.FPDF_LoadPage.restype=ctypes.c_void_p
pdfium.FPDF_ClosePage.argtypes=[ctypes.c_void_p]
pdfium.FPDF_CloseDocument.argtypes=[ctypes.c_void_p]
pdfium.FPDFBitmap_CreateEx.argtypes=[ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_void_p,ctypes.c_int];pdfium.FPDFBitmap_CreateEx.restype=ctypes.c_void_p
pdfium.FPDFBitmap_FillRect.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_ulong]
pdfium.FPDFBitmap_Destroy.argtypes=[ctypes.c_void_p]
pdfium.FPDF_RenderPageBitmap.argtypes=[ctypes.c_void_p,ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int]
DPI=600.0

def downsample4(rgb):
    h,w,_=rgb.shape
    oh,ow=h//4,w//4
    crop=rgb[:oh*4,:ow*4,:].astype(np.uint32)
    return ((crop.reshape(oh,4,ow,4,3).sum(axis=(1,3))+8)//16).astype(np.uint8)

def render_pdf(pdf_path,outdir,stem):
    pdf_path=Path(pdf_path);outdir=Path(outdir);outdir.mkdir(parents=True,exist_ok=True)
    doc=pdfium.FPDF_LoadDocument(str(pdf_path).encode('utf-8'),None)
    if not doc: raise RuntimeError('FPDF_LoadDocument failed')
    try:
        count=pdfium.FPDF_GetPageCount(doc)
        rows=[]
        for index in range(count):
            pw=ctypes.c_double();ph=ctypes.c_double()
            if not pdfium.FPDF_GetPageSizeByIndex(doc,index,ctypes.byref(pw),ctypes.byref(ph)):
                raise RuntimeError(f'FPDF_GetPageSizeByIndex failed page {index+1}')
            w=math.ceil(pw.value*DPI/72.0);h=math.ceil(ph.value*DPI/72.0)
            page=pdfium.FPDF_LoadPage(doc,index)
            if not page: raise RuntimeError(f'FPDF_LoadPage failed page {index+1}')
            stride=w*4
            buf=(ctypes.c_ubyte*(stride*h))()
            bitmap=pdfium.FPDFBitmap_CreateEx(w,h,4,buf,stride)
            if not bitmap: raise RuntimeError('FPDFBitmap_CreateEx failed')
            pdfium.FPDFBitmap_FillRect(bitmap,0,0,w,h,0xffffffff)
            start=time.perf_counter()
            pdfium.FPDF_RenderPageBitmap(bitmap,page,0,0,w,h,0,0x01)
            ms=(time.perf_counter()-start)*1000
            arr=np.frombuffer(buf,dtype=np.uint8).reshape(h,w,4)
            rgb=np.ascontiguousarray(arr[:,:,:3][:,:,::-1])
            small=downsample4(rgb)
            name=f'{stem}-page-{index+1:02d}.png'
            Image.fromarray(small).save(outdir/name)
            rows.append({'stem':stem,'page':index+1,'file':name,'width600':w,'height600':h,'width150':small.shape[1],'height150':small.shape[0],'pdfium_ms':round(ms,3),'width_pt':pw.value,'height_pt':ph.value})
            pdfium.FPDFBitmap_Destroy(bitmap)
            pdfium.FPDF_ClosePage(page)
        return rows
    finally:
        pdfium.FPDF_CloseDocument(doc)

def main():
    if len(sys.argv)!=2:
        print('usage: pdfium600_batch.py GATE_OUT_DIR',file=sys.stderr);return 2
    base=Path(sys.argv[1])
    manifest=json.load(open(base/'windows-gate-manifest.json',encoding='utf-8'))
    outdir=base/'pdfium150';outdir.mkdir(exist_ok=True)
    pdfium.FPDF_InitLibrary()
    allrows=[];errors=[]
    try:
      for sample in manifest['samples']:
        if not sample.get('pdf_file'):
            continue
        stem=sample['stem']
        try:
            rows=render_pdf(base/'native-pdfs'/sample['pdf_file'],outdir,stem)
            allrows.extend(rows)
            print('pdfium',stem,len(rows),'pages',flush=True)
        except Exception as e:
            errors.append({'stem':stem,'error':str(e)})
            print('pdfium ERROR',stem,e,flush=True)
    finally:
      pdfium.FPDF_DestroyLibrary()
    json.dump({'dpi':600,'normalized_dpi':150,'pages':allrows,'errors':errors},open(base/'pdfium150-manifest.json','w',encoding='utf-8'),indent=2)
    print('done pages',len(allrows),'errors',len(errors))
if __name__=='__main__':raise SystemExit(main())
