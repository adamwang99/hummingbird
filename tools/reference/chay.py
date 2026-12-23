import json, re, statistics as st, sys, time
from pathlib import Path
B=Path(__file__).parent; sys.path.insert(0,str(B/'ma'))
import numpy as np, onnxruntime as ort, soundfile as sf
from chotu_tts.cli.textnorm import text_to_phoneme_ids
def load(p):
    o=ort.SessionOptions(); o.intra_op_num_threads=1; o.inter_op_num_threads=1
    t=time.perf_counter(); s=ort.InferenceSession(str(p),o,providers=['CPUExecutionProvider']); return s,time.perf_counter()-t
def speak(s,text,vocab,voice,vec,look):
    ins=[i for i in s.get_inputs() if i.name not in('phoneme_chunk','voice_vec','commit_len')]; names=[o.name for o in s.get_outputs()]
    out=[]; t0=time.perf_counter(); first=None
    for part in [x.strip() for x in re.findall(r'[^.!?…\n]+(?:[.,]\d+[^.!?…\n]*)*[.!?…]*',text) if re.search(r'\w',x)]:
        ids=text_to_phoneme_ids(part,vocab,voice); pos,chunk=0,2
        state={i.name:np.zeros([d if isinstance(d,int) else 1 for d in i.shape],np.int64 if 'int64' in i.type else np.float32) for i in ins}
        while pos<len(ids):
            n=min(chunk,len(ids)-pos)
            r=dict(zip(names,s.run(None,{'phoneme_chunk':np.array([ids[pos:pos+n+look]],np.int64),'voice_vec':vec,'commit_len':np.array([n],np.int64),**state})))
            state={k:r['new_'+k] for k in state}; a=r[names[0]].reshape(-1); out.append(a); first=first or time.perf_counter()-t0
            pos+=n; chunk+=8
        out.append(np.zeros(4800,np.float32))
    return np.concatenate(out[:-1]),first,time.perf_counter()-t0
C=json.load(open(B/'cau.json',encoding='utf8')); R={}
for tag,lang,model,voice,look in [('vi','vi','vi/model.ort','vn_clone',16),('en_nu','en','en/chotu_tts_v0_3_int8_mm.onnx','af_heart',2),('en_nam','en','en/chotu_tts_v0_3_int8_mm.onnx','am_michael',2),('en_nho','en','en/chotu_tts_v0_3_int8_all.onnx','af_heart',2)]:
    s,ld=load(B/'tai'/model); d=(B/'tai'/model).parent; vec=np.fromfile(d/f'{voice}.bin',np.float32).reshape(1,-1); speak(s,C[lang][0][1],d/'vocab.json',voice,vec,look)
    for i,(n,t) in enumerate(C[lang]):
        runs=[speak(s,t,d/'vocab.json',voice,vec,look) for _ in range(7)]; a=runs[0][0]; sec=len(a)/24000
        first=st.median(r[1] for r in runs)*1000; tot=st.median(r[2] for r in runs)
        sf.write(B/'ra'/f'{tag}_{i}.wav',a,24000); R[f'{tag}_{i}']=dict(sec=round(sec,2),first_ms=round(first,1),x=round(sec/tot,1),peak=round(float(abs(a).max()),2))
        print(tag,i,n,R[f'{tag}_{i}'])
    print('  load',round(ld*1000),'ms')
json.dump(R,open(B/'chotu.json','w'))
