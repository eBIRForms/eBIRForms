#!/usr/bin/env python3
# Real CoreGraphics mouse drag, for the iPhone Simulator swipe-up Home gesture.
import ctypes, ctypes.util, sys, time
x1,y1,x2,y2=map(float,sys.argv[1:5])
class CGPoint(ctypes.Structure):
    _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]
cg=ctypes.CDLL(ctypes.util.find_library('CoreGraphics'))
cg.CGEventCreateMouseEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint32,CGPoint,ctypes.c_uint32]
cg.CGEventCreateMouseEvent.restype=ctypes.c_void_p
cg.CGEventPost.argtypes=[ctypes.c_uint32,ctypes.c_void_p]
def post(kind,x,y):
    ev=cg.CGEventCreateMouseEvent(None,kind,CGPoint(x,y),0)
    cg.CGEventPost(0,ev)
post(5,x1,y1); time.sleep(.04)
post(1,x1,y1); time.sleep(.08)
steps=18
for i in range(1,steps+1):
    x=x1+(x2-x1)*i/steps; y=y1+(y2-y1)*i/steps
    post(6,x,y); time.sleep(.018)
post(2,x2,y2)
