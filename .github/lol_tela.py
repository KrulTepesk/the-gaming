# Usa a aba LoL como uma pessoa usaria, tira as fotos e confere que todos os icones chegaram.
import os,sys,time,subprocess,shutil,json,psutil
from playwright.sync_api import sync_playwright
T=os.environ.get('RUNNER_TEMP',os.environ.get('TEMP','/tmp'));W=os.path.join(T,'lol-dados');A=os.path.join(T,'LastPick');AV=os.path.join(os.environ.get('TEMP','/tmp'),'lol-ao-vivo')
os.makedirs('prints',exist_ok=True)
for d in(W,A):shutil.rmtree(d,ignore_errors=True)
if os.path.exists(AV):os.remove(AV)
env=dict(os.environ,TG_AUTOTESTE=os.path.join(T,'a.json'),TG_DIR=W,TG_LASTPICK=A,TG_LOL_BASE='http://127.0.0.1:9931',WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333')
for h in('HKLM','HKCU'):subprocess.run(['reg','add',h+r'\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments','/v','Tsuzuku.exe','/t','REG_SZ','/d','--remote-debugging-port=9333','/f'],check=True,capture_output=True)
R=subprocess.Popen([sys.executable,'.github/riot.py','9931','real'],stdout=open('riot.log','w'),stderr=subprocess.STDOUT)
def abre():
    p=subprocess.Popen(['./Tsuzuku.exe'],env=env)
    u=None
    for _ in range(60):
        try:
            b=pw.chromium.connect_over_cdp('http://127.0.0.1:9333');pg=[x for c in b.contexts for x in c.pages if 'index.html' in x.url or x.url.rstrip('/').endswith('tauri.localhost')]
            if pg:break
            u=[x.url for c in b.contexts for x in c.pages]
        except Exception as e:u=str(e)
        time.sleep(1)
    else:
        import urllib.request
        try:print('json',urllib.request.urlopen('http://127.0.0.1:9333/json',timeout=5).read()[:800])
        except Exception as e:print('sem porta',e)
        for q in psutil.process_iter(['name','cmdline']):
            if q.info['name'] and ('webview' in q.info['name'].lower() or 'suzuku' in q.info['name']):print(q.info['name'],' '.join(q.info['cmdline'] or [])[:700])
        raise Exception(f'nao abriu: {str(u)[:500]}, saiu {p.poll()}')
    g=pg[0];g.set_default_timeout(20000);g.on('pageerror',lambda e:erros.append(str(e)));g.on('console',lambda m:m.type in('error','warning') and erros.append(m.text));g.set_viewport_size(dict(width=1380,height=860));g.wait_for_function("typeof V==='object'&&V.lol&&document.querySelector('#nav button')");return p,g
erros=[]
def esp(g,js,t=60,q=''):
    a=time.time()
    while time.time()-a<t:
        if g.evaluate(js):return round(time.time()-a,1)
        time.sleep(.4)
    g.screenshot(path='prints/falhou.png');raise Exception(f"nao veio: {q or js}\n"+g.evaluate("$('#main').innerText")[:600])
def icones(g,n):
    esp(g,"$$('.ic img').filter(x=>{const r=x.getBoundingClientRect();return r.top<innerHeight&&r.bottom>0&&r.width}).every(x=>x.complete&&x.naturalWidth>0)",40,'icones de '+n);time.sleep(.6)
    g.screenshot(path=f'prints/{n}.png');print('ok',n,g.evaluate("$$('.ic img').filter(x=>x.naturalWidth>0).length"),'icones',flush=True)
try:
    with sync_playwright() as pw:
        p,g=abre();c=lambda s:g.evaluate("s=>{const b=$(s);if(!b)throw Error('sem '+s);b.click()}",s)
        g.evaluate("vai('lol')");esp(g,"$('#l-conta')",90);icones(g,'00-conectar')
        g.fill('#l-conta [name=k]','RGAPI-11111111-1111-1111-1111-111111111111');g.fill('#l-conta [name=rid]','Krul#BR1');c('#l-conta .bt.p')
        esp(g,"$('#main').innerText.includes('Sua meta agora')",120);print('coleta:',esp(g,"LOL_.S.eloGames>2600",420,'coleta'),'s')
        c('[data-a=l-tab][data-v=games]');time.sleep(1);icones(g,'01-meus-jogos')
        c('[data-a=l-sub][data-v=evolui]');time.sleep(.6);icones(g,'02-evolucao');c('[data-a=l-sub][data-v=melhora]');time.sleep(.6);icones(g,'03-melhorar');c('[data-a=l-sub][data-v=lista]');time.sleep(.5)
        c('.pt_ [data-a=l-abre]');time.sleep(1);icones(g,'04-partida-aberta');g.evaluate("$('#dlg').scrollTop=700");time.sleep(.5);icones(g,'04b-partida-aberta');c('#dlg [data-a=l-resumo]');time.sleep(1);icones(g,'05-resumo');c('#dlg [data-a=l-fechad]')
        c('[data-a=l-tab][data-v=draft]');time.sleep(1);icones(g,'06-draft')
        c('[data-a=l-vaga][data-v="foes:T"]');time.sleep(.8);icones(g,'07-escolher')
        for v,n in(('foes:T','darius'),('foes:J','lee'),('foes:M','yone'),('foes:S','nautilus'),('allies:T','gnar'),('allies:J','vi'),('allies:M','ahri'),('allies:B','jinx')):
            if g.get_attribute(f'[data-v="{v}"]','aria-pressed')!='true':c(f'[data-a=l-vaga][data-v="{v}"]')
            time.sleep(.3);g.fill('[data-lo=q]',n);time.sleep(.3);g.press('[data-lo=q]','Enter');time.sleep(.5)
        print('   ',g.evaluate("JSON.stringify(LOL_.F)"));g.evaluate("document.activeElement.blur()");time.sleep(1);icones(g,'08-draft-cheio');c('[data-a=l-meu]');time.sleep(1.2);g.evaluate("$('.kit').scrollIntoView({block:'center'})");time.sleep(.5);icones(g,'09-draft-runas')
        c('.kit [data-a=l-build]');time.sleep(1.5);icones(g,'10-build');g.evaluate("$('#main').scrollTop=520");time.sleep(.5);icones(g,'11-build')
        for q,n in(("[data-d^='i:']",'item'),("[data-d^='r:']",'runa'),("[data-d^='h:']",'habilidade'),("[data-d^='f:']",'feitico')):
            g.evaluate("s=>$$(s).find(x=>x.offsetParent).scrollIntoView({block:'center'})",q);time.sleep(.3);b=g.locator(q).first;b.hover();time.sleep(.6);t=g.evaluate("$('#dica')&&!$('#dica').hidden?$('#dica').innerText:''");print('   dica',n,'|',t.replace('\n',' / ')[:260]);assert len(t)>12,n;g.screenshot(path=f'prints/12-dica-{n}.png')
        c('[data-a=l-tab][data-v=live]');time.sleep(1);icones(g,'13-esperando');open(AV,'w').write('1');c('[data-a=l-confere]');esp(g,"$('#main').innerText.includes('Você está de')",60);esp(g,"$$('.rc').filter(x=>x.children.length).length>8",90,'recentes');time.sleep(1);icones(g,'14-partida')
        g.evaluate("$('#main').scrollTop=600");time.sleep(.5);icones(g,'15-partida')
        c('[data-a=l-tab][data-v=cfg]');time.sleep(.8);icones(g,'16-ajustes');g.evaluate("$('#main').scrollTop=700");time.sleep(.4);icones(g,'17-ajustes')
        # todos os campeoes, itens, runas e feiticos do patch existem?
        f=g.evaluate("""async()=>{const D=LOL_.D,u='http://lol.localhost/',l=[...D.champs.flatMap(c=>['champion/'+c.alias+'.png','art/'+c.alias+'_0.jpg']),...D.runes.flatMap(s=>[s.icon,...s.slots.flat().map(r=>r.icon)]).map(x=>'rune/'+x),...['top','jungle','middle','bottom','utility'].map(x=>'pos/'+x+'-light.svg'),...['iron','bronze','silver','gold','platinum','emerald','diamond','master','grandmaster','challenger'].map(x=>'tier/'+x+'.svg'),...Object.values(D.items).filter(i=>i.final||i.boots).filter(i=>i.id<10000).map(i=>'item/'+i.id+'.png')];
          const ruins=[];let k=0;await Promise.all([...Array(12)].map(async()=>{while(k<l.length){const x=l[k++];await new Promise(o=>{const i=new Image;i.onload=o;i.onerror=()=>{ruins.push(x);o()};i.src=u+x})}}));return{total:l.length,ruins}}""")
        print('   todos os icones:',f['total'],'faltando:',f['ruins']);assert not f['ruins']
        h=g.evaluate("(async()=>{let n=0,r=[];for(const c of LOL_.D.champs){const v=await call('lol_pede',{rota:'skills?champ='+c.key,corpo:null}).catch(()=>null);if(v?.length===5)n++;else r.push(c.key)}return[n,r]})()");print('   habilidades:',h);assert not h[1]
        # o leitor de texto do print abre dentro do app?
        o=g.evaluate("(async()=>{const w=await LOL_.ocr(),c=document.createElement('canvas');c.width=420;c.height=90;const x=c.getContext('2d');x.fillStyle='#fff';x.fillRect(0,0,420,90);x.fillStyle='#000';x.font='48px Arial';x.fillText('Suporte',20,60);return(await w.recognize(c)).data.text.trim()})()");print('   leitor de print leu:',o);assert 'Suporte' in o
        g.evaluate("vai('hoje')");time.sleep(1)
        q=psutil.Process(p.pid);q.cpu_percent();time.sleep(8);print('   parado: cpu %.1f%%, memoria %.0f MB'%(q.cpu_percent(),q.memory_info().rss/1e6))
        n=g.evaluate("(async()=>{const s=await call('lol_pede',{rota:'state',corpo:null});return[s.games,s.eloGames]})()")
        # os dados do Last Pick, com a chave cifrada pelo Windows, entram sozinhos
        g.evaluate("document.title");time.sleep(1);subprocess.run(['taskkill','/IM','Tsuzuku.exe','/F','/T'],capture_output=True);time.sleep(3);shutil.copytree(os.path.join(W,'lol'),A);shutil.rmtree(os.path.join(W,'lol'));p,g=abre();time.sleep(2);g.evaluate("vai('lol')")
        esp(g,"$('#main').innerText.includes('Sua meta agora')||$('#main').innerText.includes('Você está de')",60);s=g.evaluate("LOL_.S");print('   veio do Last Pick:',s['riotId'],s['games'],'partidas, chave',s['hasKey'],s['keyEnd'],'(antes',n,')');assert s['hasKey'] and s['games']==n[0] and os.path.exists(os.path.join(A,'config.json'))
        print('   avisos do navegador:',list(dict.fromkeys(erros))[:12])
    # as fotos vao no registro, em pedacos
    import base64,glob,io
    from PIL import Image
    for f in sorted(glob.glob('prints/*.png')):
        b=io.BytesIO();Image.open(f).convert('RGB').save(b,'JPEG',quality=86);t=base64.b64encode(b.getvalue()).decode()
        for i in range(0,len(t),6000):print('IMG',os.path.basename(f)[:-4],t[i:i+6000])
finally:
    subprocess.run(['taskkill','/IM','Tsuzuku.exe','/F','/T'],capture_output=True);R.kill();print(open('riot.log',encoding='utf-8').read()[-800:])
