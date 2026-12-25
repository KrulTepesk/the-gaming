# servidor de mentira do LoL: python3 lolzin.py [segundos ate a primeira morte] [modo]
import http.server,ssl,json,time,subprocess,sys,os
D=os.environ.get('TEMP','/tmp')
c,k=os.path.join(D,'lol.crt'),os.path.join(D,'lol.key')
if not os.path.exists(c):subprocess.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-keyout',k,'-out',c,'-days','30','-subj','/CN=rclient'],check=True,capture_output=True)
t0=time.time();P=float(sys.argv[1]) if len(sys.argv)>1 else 20;M=sys.argv[2] if len(sys.argv)>2 else 'CLASSIC'
def evs(t):
    e=[(0,'GameStart',{}),(P,'ChampionKill',{'KillerName':'Krul','VictimName':'a','Assisters':[]}),(P+4,'ChampionKill',{'KillerName':'Krul','VictimName':'b','Assisters':[]}),(P+4,'Multikill',{'KillerName':'Krul','KillStreak':2}),(P+8,'ChampionKill',{'KillerName':'Krul','VictimName':'c','Assisters':[]}),(P+8,'Multikill',{'KillerName':'Krul','KillStreak':3})]
    return{'Events':[{'EventID':i,'EventName':n,'EventTime':x,**m} for i,(x,n,m) in enumerate(e) if x<=t]}
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s,*a):pass
    def do_GET(s):
        t=time.time()-t0;p=s.path.split('/')[-1].split('?')[0]
        v={'gamestats':{'gameTime':t,'gameMode':M},'activeplayername':'Krul#BR1','playerlist':[{'riotIdGameName':'Krul','team':'ORDER','championName':'Ahri'}],'eventdata':evs(t)}.get(p)
        b=json.dumps(v).encode();s.send_response(200 if v is not None else 404);s.send_header('Content-Length',str(len(b)));s.end_headers();s.wfile.write(b)
S=http.server.ThreadingHTTPServer(('127.0.0.1',2999),H);x=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);x.load_cert_chain(c,k);S.socket=x.wrap_socket(S.socket,server_side=True);S.serve_forever()
