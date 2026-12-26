# Riot de mentira para os testes da aba LoL: python3 riot.py PORTA [real]
# "real": os nomes e icones vem do Data Dragon de verdade; so as partidas sao inventadas.
import http.server,json,random,sys,time,os,urllib.request,zlib,struct,threading
PT=int(sys.argv[1]);REAL='real' in sys.argv;AQUI=os.path.dirname(os.path.abspath(__file__))
R=random.Random;AGORA=int(time.time()*1000);AO_VIVO=os.path.join(os.environ.get('TEMP','/tmp'),'lol-ao-vivo')
POS=dict(T='TOP',J='JUNGLE',M='MIDDLE',B='BOTTOM',S='UTILITY');ORD='TJMBS'
linhas=[l.strip().split('|') for l in open(os.path.join(AQUI,'..','src-tauri','src','lp','champs.txt'),encoding='utf-8') if l.count('|')==3 and not l.startswith('#')]
def baixa(u):return json.load(urllib.request.urlopen(u,timeout=40))
ITENS={1001:('Botas',300),2003:('Poção de Vida',50),3865:('Atlas Mundial',400),1055:('Lâmina de Doran',450),1056:('Anel de Doran',400),3006:('Grevas do Berserker',1100),3158:('Botas Ionianas da Lucidez',900),3047:('Passos Revestidos',1200),3190:('Medalhão dos Solari de Ferro',2200),3107:('Redenção',2300),6617:('Renovador de Pedra-Lunar',2200),3504:('Turíbulo Ardente',2200),6616:('Cajado das Águas Fluentes',2250),3050:('Convergência de Zeke',2200),3109:('Voto do Cavaleiro',2300),2065:('Hino Bélico de Shurelya',2200),3869:('Oposição Celestial',400),3870:('Criadora de Sonhos',400),3876:('Solstício de Trenó',400),3031:('Gume do Infinito',3500),3094:('Canhão Fumegante',2650),3036:('Lembranças do Lorde Dominik',3100),3089:('Capuz da Morte de Rabadon',3500),3157:('Ampulheta de Zhonya',3250),6655:('Eco de Luden',2750),3078:('Força da Trindade',3333),3053:('Sinal de Sterak',3200),3071:('Cutelo Negro',3000)}
if REAL:
    ver=baixa('https://ddragon.leagueoflegends.com/api/versions.json')[0];cd=baixa(f'https://ddragon.leagueoflegends.com/cdn/{ver}/data/pt_BR/champion.json')['data'];rn=baixa(f'https://ddragon.leagueoflegends.com/cdn/{ver}/data/pt_BR/runesReforged.json');it=baixa(f'https://ddragon.leagueoflegends.com/cdn/{ver}/data/pt_BR/item.json')['data']
    ID={k:int(v['key']) for k,v in cd.items()}
else:
    ver='16.25.1';ID={l[0]:i+1 for i,l in enumerate(linhas)};rn=[]
    for i,(s,n) in enumerate(((8100,'Dominação'),(8300,'Inspiração'),(8000,'Precisão'),(8400,'Determinação'),(8200,'Feitiçaria'))):
        rn.append(dict(id=s,key=n,name=n,icon=f'perk-images/Styles/{s}.png',slots=[dict(runes=[dict(id=s+10*(a+1)+b,name=f'{n} {a+1}.{b+1}',icon=f'perk-images/Styles/{s}/r{a}{b}.png',shortDesc=f'Faz algo de <b>{n.lower()}</b> por 4s.') for b in range(3)]) for a in range(4)]))
    it={str(k):dict(name=n,description=f'<mainText><stats><attention>20</attention> de Aceleração de Habilidade<br><attention>200</attention> de Vida</stats><br><br><passive>Efeito</passive><br>Ajuda um aliado próximo.</mainText>',gold=dict(total=g,purchasable=k not in(3869,3870,3876)),into=[],tags=(['Boots'] if k in(1001,3006,3158,3047) else ['Consumable'] if k==2003 else []),maps={'11':True}) for k,(n,g) in ITENS.items()}
P={r:[l[0] for l in linhas if r in l[1] and l[0] in ID] for r in ORD}
MEU=[c for c in('Seraphine','Leona','Thresh','Nautilus','Morgana','Lulu','Braum') if c in ID]
SUP=[x for x in(3190,3107,6617,3504,6616,3050,3109,2065) if str(x) in it];AD=[x for x in(3031,3094,3036) if str(x) in it];AP=[x for x in(6655,3157,3089) if str(x) in it];LUT=[x for x in(3078,3071,3053) if str(x) in it]
def pagina(r):
    a,b=r.sample(rn[:],2);sa=[x['runes'][min(int(r.random()**2*len(x['runes'])),len(x['runes'])-1)]['id'] for x in a['slots']];sb=[r.choice(x['runes'])['id'] for x in r.sample(b['slots'][1:],2)]
    return dict(statPerks=dict(defense=5001,flex=5008,offense=r.choice((5008,5005,5007))),styles=[dict(description='primaryStyle',style=a['id'],selections=[dict(perk=p) for p in sa]),dict(description='subStyle',style=b['id'],selections=[dict(perk=p) for p in sb])])
def forca(c):return (zlib.crc32(c.encode())%1000)/1000-.5
G={}
ESCALA=[['Gnar','Vi','Ahri','Jinx','Seraphine'],['Darius','LeeSin','Yone','Jhin','Nautilus']]
def jogo(mid):
    if mid in G:return G[mid]
    n=int(mid[4:]);meu=n<2000000;i=n-1000000 if meu else n%100;r=R(n)
    ts=[[],[]];ja=set()
    for t in(0,1):
        for x in ORD:
            c=None
            while not c or c in ja:c=r.choice(P[x])
            ja.add(c);ts[t].append(c)
    lado=r.randrange(2)
    if meu:
        c=MEU[min(int(r.random()**1.6*len(MEU)),len(MEU)-1)]
        for t in(0,1):
            for k in range(5):
                if ts[t][k]==c:ts[t][k]=r.choice([x for x in P[ORD[k]] if x not in ja])
        ts[lado][4]=c
    f=sum(forca(c) for c in ts[0])-sum(forca(c) for c in ts[1]);azul=r.random()<1/(1+2.718**(-f*.7))
    dur=r.randint(1320,2280);ps=[];mt=dur//60
    for t in(0,1):
        for k,x in enumerate(ORD):
            c=ts[t][k];w=azul==(t==0);kk=int(r.triangular(0,12 if x!='S' else 4,3 if x!='S' else 1));d=max(0,int(r.gauss(4 if w else 6.4,1.8)));a=int(r.gauss(9 if x!='S' else 15,3)*(1.2 if w else .7))
            L=dict(S=SUP,B=AD,M=AP,T=LUT,J=LUT)[x];its=(L[:]);r.shuffle(its);its=its[:r.randint(2,3) if x!='S' else r.randint(2,4)]
            bota=3158 if x=='S' else 3006 if x=='B' else 3047;final=([r.choice((3869,3870,3876))] if x=='S' else [])+[bota]+its
            pg=pagina(R(zlib.crc32(c.encode())+int(r.random()**2*4)));p=dict(puuid=f'J{n}-{t*5+k}',participantId=t*5+k+1,teamId=100+100*t,championName=c,championId=ID[c],teamPosition=POS[x],win=w,kills=kk,deaths=d,assists=max(0,a),totalMinionsKilled=int(mt*(6.8 if x in'TMB' else 1.1 if x=='S' else .8)*r.uniform(.85,1.1)),neutralMinionsKilled=int(mt*(5 if x=='J' else .2)),visionScore=int(mt*(2.3 if x=='S' else .8)*r.uniform(.7,1.2)),totalDamageDealtToChampions=int(mt*r.uniform(300,900)),visionWardsBoughtInGame=r.randint(0,6),summoner1Id=4,summoner2Id=dict(T=12,J=11,M=14,B=7,S=r.choice((3,14,14)))[x],gameEndedInEarlySurrender=False,challenges=dict(laneMinionsFirst10Minutes=r.randint(50,85) if x in'TMB' else 8,jungleCsBefore10Minutes=60 if x=='J' else 0),perks=pg)
            for q in range(6):p[f'item{q}']=final[q] if q<len(final) else 0
            p['_f']=final;ps.append(p)
    if meu:ps[lado*5+4]['puuid']='EU'
    if 9000000<=n<9010000:
        v=(n-9000000)//100;ps[lado*5+v%5]['puuid']=f'V-{v}';c0=[x for t in ESCALA for x in t][v]
        if r.random()<.45 and c0 not in ja:ps[lado*5+v%5]['championName']=c0
    when=AGORA-int((i*.62+.1)*86400000) if meu else AGORA-r.randint(1,9)*86400000
    bans=r.sample([c for c in ID if c not in ja],10)
    g=dict(metadata=dict(matchId=mid),info=dict(gameCreation=when,gameDuration=dur,gameVersion='.'.join(ver.split('.')[:2])+'.1',queueId=420 if not meu or r.random()<.8 else 400,mapId=11,teams=[dict(teamId=100+100*t,bans=[dict(championId=ID[b]) for b in bans[t*5:t*5+5]]) for t in(0,1)],participants=ps))
    G[mid]=g;return g
LUG=dict(T=(2200,12000),J=(6000,8500),M=(7400,7400),B=(12200,2400),S=(11600,2600))
def tempo(mid):
    g=jogo(mid);r=R(int(mid[4:])+7);ps=g['info']['participants'];mt=g['info']['gameDuration']//60;fr=[]
    ev=[]
    for p in ps:
        ini=[3865,2003] if p['teamPosition']=='UTILITY' else [1055,2003];ev+=[(5000,dict(type='ITEM_PURCHASED',participantId=p['participantId'],itemId=x)) for x in ini]
        t=6*60
        for x in p['_f'][1 if p['teamPosition']=='UTILITY' else 0:]:t+=r.randint(170,330);ev.append((min(t,g['info']['gameDuration']-30)*1000,dict(type='ITEM_PURCHASED',participantId=p['participantId'],itemId=x)))
        sk=r.choice(([1,2,3,1,1,4,1,2,1,2,4,2,2,3,3,4,3,3],[1,3,2,3,3,4,3,1,3,1,4,1,1,2,2,4,2,2]))
        ev+=[((20+q*70)*1000,dict(type='SKILL_LEVEL_UP',participantId=p['participantId'],skillSlot=s,levelUpType='NORMAL')) for q,s in enumerate(sk) if 20+q*70<mt*60]
        for _ in range(p['deaths']):
            t=r.randint(150,mt*60-10);ini=[q for q in ps if q['teamId']!=p['teamId']];ks=r.sample(ini,r.choice((1,1,2,2,3)));x,y=LUG[{v:k for k,v in POS.items()}[p['teamPosition']]] if t<900 else (r.randint(3000,12000),r.randint(3000,12000))
            ev.append((t*1000,dict(type='CHAMPION_KILL',killerId=ks[0]['participantId'],victimId=p['participantId'],assistingParticipantIds=[q['participantId'] for q in ks[1:]],position=dict(x=x+r.randint(-1500,1500),y=y+r.randint(-1500,1500)),shutdownBounty=300 if r.random()<.1 else 0)))
    for t in range(360,mt*60,330):w=r.random()<.65;az=ps[0]['win']==w;ev.append((t*1000,dict(type='ELITE_MONSTER_KILL',killerId=2 if az else 7,killerTeamId=100 if az else 200,monsterType='DRAGON' if t%660 else 'BARON_NASHOR')))
    ev.sort(key=lambda x:x[0]);des={p['participantId']:r.uniform(-.1,.1)+(.05 if p['win'] else -.05) for p in ps}
    for m in range(mt+1):
        pf={}
        for p in ps:
            s=p['teamPosition']=='UTILITY';x,y=LUG[{v:k for k,v in POS.items()}[p['teamPosition']]]
            pf[str(p['participantId'])]=dict(totalGold=int(500+m*(250 if s else 390)*(1+des[p['participantId']])),minionsKilled=int(p['totalMinionsKilled']*m/mt),jungleMinionsKilled=int(p['neutralMinionsKilled']*m/mt),position=dict(x=x,y=y) if m<14 else dict(x=r.randint(3000,12000),y=r.randint(3000,12000)))
        fr.append(dict(timestamp=m*60000,participantFrames=pf,events=[dict(e,timestamp=t) for t,e in ev if (m-1)*60000<t<=m*60000]))
    return dict(metadata=dict(matchId=mid),info=dict(frames=fr,frameInterval=60000))
NO=['Caçador do Vale','Bruma','Marreta','Tempestade','Krul','Gelo Fino','Sombra Azul','Vento Sul','Oculto','Pedra Rúnica']
def agora():
    r=R(5);ts=ESCALA;o=[]
    for t in(0,1):
        for k,c in enumerate(ts[t]):
            n=t*5+k;o.append(dict(puuid='EU' if n==4 else '' if n==8 else f'V-{n}',teamId=100+100*t,championId=ID[c],spell1Id=4,spell2Id=(12,11,14,7,14)[k],riotId='' if n==8 else f'{NO[n]}#BR1'))
    return dict(gameId=777,mapId=11,gameQueueConfigId=420,participants=o)
TI=['EMERALD','EMERALD','DIAMOND','EMERALD','EMERALD','EMERALD','DIAMOND','PLATINUM','GOLD','MASTER']
def png(t,w=64,h=64):
    c=zlib.crc32(t.encode());a=bytes(((c>>s)&255)//2+80 for s in(0,8,16));l=b''.join(b'\0'+b''.join(bytes(max(0,v-(x+y)*60//(w+h)) for v in a) for x in range(w)) for y in range(h))
    b=lambda k,d:struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d));return b'\x89PNG\r\n\x1a\n'+b(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+b(b'IDAT',zlib.compress(l))+b(b'IEND',b'')
def riot(p,q):
    s=p.strip('/').split('/')[1:];f='/'.join(s)
    if f.startswith('riot/account'):return dict(puuid='EU' if 'Krul' in s[-2] else 'V-0',gameName=urllib.request.unquote(s[-2]),tagLine=s[-1])
    if 'league/v4/entries/by-puuid' in f:
        n=0 if s[-1]=='EU' else int(s[-1][2:])+1 if s[-1][:2]=='V-' else 3;r=R(n);return[dict(queueType='RANKED_SOLO_5x5',tier=TI[n%10],rank='I' if n==0 else r.choice(('I','II','III','IV')),leaguePoints=48,wins=r.randint(80,180),losses=r.randint(80,170),puuid=s[-1])]
    if 'league/v4/entries/RANKED' in f:return[dict(queueType='RANKED_SOLO_5x5',tier=s[-2],rank=s[-1],leaguePoints=1,wins=9,losses=9,puuid=f'E-{random.randrange(200000)}') for _ in range(30)]
    if f.endswith('/ids'):
        u=s[-2];a=int(q.get('start','0'))
        if u=='EU':return[f'BR1_{1000000+i}' for i in range(90)][a:a+int(q.get('count','20'))]
        
        if u[:2]=='V-':return[f'BR1_{9000000+int(u[2:])*100+i}' for i in range(int(q.get('count','10')))]
        n=zlib.crc32(u.encode())%600000;return[f'BR1_{2000000+n*8+i}' for i in range(int(q.get('count','10')))]
    if f.endswith('/timeline'):return tempo(s[-2])
    if 'match/v5/matches' in f:
        g=jogo(s[-1]);u=None;return g
    if 'champion-mastery' in f:return dict(championPoints=R(zlib.crc32(f.encode())).randint(4000,420000))
    if 'spectator' in f:return agora() if os.path.exists(AO_VIVO) else None
def dd(p):
    if p=='/api/versions.json':return[ver]
    if '/data/pt_BR/' in p:
        n=p.split('/data/pt_BR/')[1]
        if n=='champion.json':return dict(data={l[0]:dict(id=l[0],key=str(ID[l[0]]),name=l[0],tags=[],info={}) for l in linhas})
        if n=='item.json':return dict(data=it)
        if n=='runesReforged.json':return rn
        if n=='summoner.json':return dict(data={k:dict(key=str(i),name=t,description=f'Usa <b>{t}</b>.') for i,k,t in((4,'SummonerFlash','Flash'),(14,'SummonerDot','Incendiar'),(3,'SummonerExhaust','Exaustão'),(7,'SummonerHeal','Curar'),(11,'SummonerSmite','Golpear'),(12,'SummonerTeleport','Teleporte'))})
        c=n.split('/')[1][:-5];h=lambda k:dict(name=f'{c} {k}',description=f'Habilidade {k} de {c}. <br>Causa dano mágico.',image=dict(full=f'{c}{k}.png'));return dict(data={c:dict(passive=h('P'),spells=[h(k) for k in'QWER'])})
CO={'png':'image/png','svg':'image/svg+xml','jpg':'image/jpeg'}
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(s,*a):pass
    def do_GET(s):
        p,_,q=s.path.partition('?');q=dict(x.split('=',1) for x in q.split('&') if '=' in x);e=p.rsplit('.',1)[-1];ct='application/json'
        try:
            if p.startswith('/ddragon') and e in CO or p.startswith('/cdragon'):
                ct=CO.get(e,'image/png');n=p.rsplit('/',1)[1]
                if e=='svg':b=f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 34 34"><path d="M17 3l13 9-5 18H9L4 12z" fill="#c8aa6e"/></svg>'.encode()
                elif 'centered' in p:b=png(n,320,180);ct='image/png'
                else:b=png(n)
            else:
                v=dd(p[8:]) if p.startswith('/ddragon') else riot(p,q);b=json.dumps(v).encode() if v is not None else b'{"status":{"message":"Data not found"}}'
                if v is None:s.send_response(404);s.send_header('Content-Length',str(len(b)));s.end_headers();s.wfile.write(b);return
            s.send_response(200);s.send_header('Content-Type',ct);s.send_header('Content-Length',str(len(b)));s.end_headers();s.wfile.write(b)
        except (BrokenPipeError,ConnectionError):pass
        except Exception as x:
            print('falhou',p,repr(x),flush=True)
            try:s.send_response(500);s.send_header('Content-Length','0');s.end_headers()
            except Exception:pass
print('riot de mentira na porta',PT,ver,len(ID),flush=True)
class S(http.server.ThreadingHTTPServer):request_queue_size=128;daemon_threads=True
S(('127.0.0.1',PT),H).serve_forever()
