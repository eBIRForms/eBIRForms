#!/usr/bin/env python3
# Real mouse click through CoreGraphics; used only on the visible Simulator's app-switcher card.
import ctypes, ctypes.util, sys, time
x=float(sys.argv[1]); y=float(sys.argv[2])
class CGPoint(ctypes.Structure):
    _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]
cg=ctypes.CDLL(ctypes.util.find_library('CoreGraphics'))
cg.CGEventCreateMouseEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint32,CGPoint,ctypes.c_uint32]
cg.CGEventCreateMouseEvent.restype=ctypes.c_void_p
cg.CGEventPost.argtypes=[ctypes.c_uint32,ctypes.c_void_p]
p=CGPoint(x,y)
for kind in (5,1,2):  # move, left down, left up
    ev=cg.CGEventCreateMouseEvent(None,kind,p,0)
    cg.CGEventPost(0,ev)
    time.sleep(0.12 if kind==1 else 0.04)
