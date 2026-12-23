# Minimal ONNX protobuf reader: gives name, shape, type and byte offset of each stored tensor.
import struct
def var(b,i):
    r=s=0
    while 1:
        c=b[i]; i+=1; r|=(c&127)<<s; s+=7
        if c<128: return r,i
def fields(b,i,e):
    while i<e:
        k,i=var(b,i); f,w=k>>3,k&7
        if w==0: v,i=var(b,i); yield f,w,v,i
        elif w==2: n,i=var(b,i); yield f,w,(i,i+n),i; i+=n
        elif w==5: yield f,w,(i,i+4),i; i+=4
        elif w==1: yield f,w,(i,i+8),i; i+=8
def model(b):
    g=[v for f,w,v,_ in fields(b,0,len(b)) if f==7][0]; T={}; N=[]
    for f,w,v,_ in fields(b,*g):
        if f==5: 
            d=dict(dims=[],type=0,off=None)
            for a,w2,x,_ in fields(b,*v):
                if a==1: 
                    if w2==0: d['dims'].append(x)
                    else:
                        i=x[0]
                        while i<x[1]: q,i=var(b,i); d['dims'].append(q)
                elif a==2: d['type']=x
                elif a==8: d['name']=b[x[0]:x[1]].decode()
                elif a in(4,9): d['off']=x
            T[d['name']]=d
        if f==1:
            n=dict(i=[],o=[],t='',n='',c=None)
            for a,w2,x,_ in fields(b,*v):
                if a==1:n['i'].append(b[x[0]:x[1]].decode())
                elif a==2:n['o'].append(b[x[0]:x[1]].decode())
                elif a==3:n['n']=b[x[0]:x[1]].decode()
                elif a==4:n['t']=b[x[0]:x[1]].decode()
            N.append(n)
    return T,N
