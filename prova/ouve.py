# quais tons ha em cada faixa. Uso: ouve.py CLIPE "Tudo=700,1100,1900,1318" "Discord=700" "-Nome" ...
# 700 = Discord, 1100 = TeamSpeak, 1900 = musica (outro programa), 1318 = jogo
import sys,av,numpy as np
T=[700,1100,1900,1318];F={}
c=av.open(sys.argv[1])
for k in range(len(c.streams.audio)):
    c=av.open(sys.argv[1]);s=c.streams.audio[k];x=np.concatenate([f.to_ndarray().mean(0) for f in c.decode(s)])[48000:]
    n=len(x)//48000*48000;e=np.abs(np.fft.rfft(x[:n]*np.hanning(n)))*4/n;w=n//48000
    F[s.metadata.get('handler_name')]={t:round(20*np.log10(max(1e-7,e[t*w-3*w:t*w+3*w+1].max()))) for t in T}
for n,v in F.items():print('  ',n,v)
ruim=0
for a in sys.argv[2:]:
    if a[0]=='-':ok=a[1:] not in F
    elif a[0]=='~': # so a presenca: aqui o microfone de mentira ouve o jogo, e as duas copias podem se anular em parte
        n,q=a[1:].split('=');ok=n in F and min(F[n][int(t)] for t in q.split(','))>-62
    else:
        n,q=a.split('=');q=[int(x) for x in q.split(',')];ok=n in F and min(F[n][t] for t in q)>-62 and all(F[n][t]<min(F[n][u] for u in q)-20 for t in T if t not in q)
    print('ok' if ok else 'ERRADO',a);ruim|=not ok
sys.exit(ruim)
