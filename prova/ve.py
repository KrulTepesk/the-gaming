# confere o clipe: quadros, faixas, e se o apito cai junto com a piscada
import sys,av,numpy as np,base64,io
p=sys.argv[1];c=av.open(p)
print('faixas',[(s.type,s.codec_context.name,s.metadata.get('handler_name'),float((s.duration or 0)*s.time_base)) for s in c.streams])
v=c.streams.video[0];Y=[];T=[];img=None
for i,f in enumerate(c.decode(v)):
    a=f.to_ndarray(format='gray');Y.append(a.mean());T.append(f.time)
    if i==150:img=f.to_image()
print('video',v.codec_context.width,v.codec_context.height,len(T),'quadros',round(T[-1]-T[0],2),'s; fps',round((len(T)-1)/(T[-1]-T[0]),1),'maior buraco ms',round(max(np.diff(T))*1000))
Y=np.array(Y);pis=[T[i] for i in range(1,len(Y)) if Y[i]>200 and Y[i-1]<=200];print('piscadas',[round(x,3) for x in pis])
for k in range(len(c.streams.audio)):
    c=av.open(p);s=c.streams.audio[k];R=[];t0=None
    for f in c.decode(s):
        a=f.to_ndarray().astype(float);a=a.mean(0) if f.format.is_planar else a.reshape(-1,2).mean(1)
        if t0 is None:t0=f.time
        R.append(a)
    x=np.abs(np.concatenate(R));m=x.max();b=np.array([x[i:i+48].max() for i in range(0,len(x),48)])
    on=[i for i in range(1,len(b)) if b[i]>m*.15 and b[max(0,i-300):i].max()<m*.12] if m>1e-4 else []
    ap=[t0+i*.001 for i in on];print('som',s.metadata.get('handler_name'),'max',round(float(m),3),'apitos',[round(z,3) for z in ap])
    if pis and ap:print('   diferença apito-piscada ms',[round((min(ap,key=lambda z:abs(z-q))-q)*1000) for q in pis])
if img:
    b=io.BytesIO();img.resize((320,180)).save(b,'JPEG',quality=60);print('IMG',base64.b64encode(b.getvalue()).decode())
