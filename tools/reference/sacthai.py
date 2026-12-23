import json,sys,math,numpy as np,onnxruntime as ort,soundfile as sf
from pathlib import Path
B=Path(__file__).parent; sys.path[:0]=[str(B),str(B/'ma')]
from pb import model
import re
src=(B/'chay.py').read_text(encoding='utf8').split("C=json.load")[0]; exec(src)
raw=(B/'tai/en/chotu_tts_v0_3_int8_mm.onnx').read_bytes(); T,_=model(raw)
def patch(semi=0,rng=1,speed=1,loud=0,whisper=0,spk=5.0):
    b=bytearray(raw)
    def ed(k,f):
        i,j=T[k]['off']; a=np.frombuffer(bytes(b[i:j]),np.float32).copy(); a=np.asarray(f(a),np.float32); b[i:j]=a.tobytes()
    ed('pred.lf0_mean',lambda a:rng*a+(1-rng)*spk+semi*math.log(2)/12); ed('pred.lf0_std',lambda a:a*rng)
    ed('pred.dur_head.2.bias',lambda a:a-math.log(speed))
    def out(a):
        a[87]+=loud
        if whisper: a[1]-=30; a[50:55]+=8
        return a
    ed('pred.out_head.bias',out)
    o=ort.SessionOptions(); o.intra_op_num_threads=1; return ort.InferenceSession(bytes(b),o)
def f0(a,sr=24000):
    r=[];w=960
    for i in range(0,len(a)-w,480):
        x=a[i:i+w]-a[i:i+w].mean()
        if (x*x).mean()<1e-4: continue
        c=np.correlate(x,x,'full')[w-1:]; lo,hi=sr//400,sr//65; k=lo+int(c[lo:hi].argmax())
        if c[k]>.6*c[0]: r.append(sr/k)
    return np.array(r)
M={'Bình thường':{}, 'Vui':dict(semi=2,rng=1.4,speed=1.08,loud=.3),'Hào hứng':dict(semi=3.5,rng=1.7,speed=1.15,loud=.6),
 'Buồn':dict(semi=-2,rng=.55,speed=.82,loud=-.5),'Nghiêm':dict(semi=-1.5,rng=.7,speed=.93,loud=.3),'Dịu, kể khuya':dict(semi=-1,rng=.85,speed=.85,loud=-.8),'Thì thầm':dict(speed=.9,loud=-.5,whisper=1)}
S={'same':"I can't believe you came all this way to see me.",'Vui':"What a beautiful morning! Let's go outside and play.",'Hào hứng':"We did it! We finally won the championship!",'Buồn':"She left this morning, and the house feels so empty now.",'Nghiêm':"Listen carefully. This door must stay closed at all times.",'Dịu, kể khuya':"Close your eyes. The moon is high, and the forest is asleep.",'Thì thầm':"Be quiet. I think someone is standing behind the door."}
R=[]
for v in('am_michael','af_heart'):
    vec=np.fromfile(B/f'tai/en/{v}.bin',np.float32).reshape(1,-1); voc=B/'tai/en/vocab.json'
    base=speak(patch(),S['same'],voc,v,vec,2)[0]; spk=float(np.log(f0(base)).mean())
    for m,p in M.items():
        s=patch(**p,spk=spk)
        for kind in ('same','own'):
            if kind=='own' and m not in S: continue
            t=S['same'] if kind=='same' else S[m]; a,first,tot=speak(s,t,voc,v,vec,2); f=f0(a); n=f"st_{v}_{list(M).index(m)}_{kind}"
            sf.write(B/'ra'/f'{n}.wav',a,24000)
            d=dict(f=n,voice=v,mood=m,kind=kind,text=t,sec=round(len(a)/24000,2),x=round(len(a)/24000/tot,1),hz=int(np.median(f)) if len(f)>5 else 0,spread=round(float(np.std(12*np.log2(f))),1) if len(f)>5 else 0,voiced=len(f),db=round(20*math.log10(float(np.sqrt((a*a).mean()))),1),peak=round(float(abs(a).max()),2)); R.append(d); print(*[d[k] for k in('voice','mood','kind','sec','x','hz','spread','voiced','db','peak')])
json.dump(R,open(B/'sacthai.json','w',encoding='utf8'),ensure_ascii=False)
