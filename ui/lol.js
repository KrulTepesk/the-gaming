'use strict';
/* a aba LoL: draft, partida, runas e build, meus jogos. O motor fica no Rust; aqui e so a tela */
(()=>{
const RT={T:'Topo',J:'Selva',M:'Meio',B:'Atirador',S:'Suporte'},RO=Object.keys(RT),PF={T:'top',J:'jungle',M:'middle',B:'bottom',S:'utility'},PARA={T:'o topo',J:'a selva',M:'o meio',B:'atirador',S:'suporte'};
const ELO={IRON:'Ferro',BRONZE:'Bronze',SILVER:'Prata',GOLD:'Ouro',PLATINUM:'Platina',EMERALD:'Esmeralda',DIAMOND:'Diamante',MASTER:'Mestre',GRANDMASTER:'Grão-Mestre',CHALLENGER:'Desafiante'},ALTO=['MASTER','GRANDMASTER','CHALLENGER'];
const FILA={420:'Solo/duo',440:'Flex',400:'Normal',430:'Normal',480:'Rápida',490:'Rápida'};
const FT={1:['SummonerBoost','Purificar'],3:['SummonerExhaust','Exaustão'],4:['SummonerFlash','Flash'],6:['SummonerHaste','Fantasma'],7:['SummonerHeal','Curar'],11:['SummonerSmite','Golpear'],12:['SummonerTeleport','Teleporte'],14:['SummonerDot','Incendiar'],21:['SummonerBarrier','Barreira']};
const FR={5008:['AdaptiveForce','Força Adaptativa'],5005:['AttackSpeed','Velocidade de Ataque'],5007:['CDRScaling','Aceleração de Habilidade'],5010:['MovementSpeed','Velocidade de Movimento'],5001:['HealthPlus','Vida por nível'],5011:['HealthScaling','Vida'],5013:['Tenacity','Tenacidade e Resistência à Lentidão']},FRL=[[5008,5005,5007],[5008,5010,5001],[5011,5013,5001]];
const APE={gp:'gangplank',mf:'missfortune',tf:'twistedfate',j4:'jarvaniv',asol:'aurelionsol',wu:'monkeyking',wukong:'monkeyking',yi:'masteryi',mundo:'drmundo',tk:'tahmkench',cait:'caitlyn',cass:'cassiopeia',kata:'katarina',morde:'mordekaiser',lb:'leblanc',ww:'warwick',vlad:'vladimir',heca:'hecarim',noc:'nocturne',trynda:'tryndamere',sera:'seraphine',fiddle:'fiddlesticks',blitz:'blitzcrank',naut:'nautilus',ali:'alistar',ez:'ezreal',kog:'kogmaw',trist:'tristana',malz:'malzahar',aurelion:'aurelionsol',lee:'leesin',xin:'xinzhao',eve:'evelynn',liss:'lissandra',ori:'orianna',zil:'zilean',voli:'volibear',panth:'pantheon',sej:'sejuani',raka:'soraka'};
const SERV={br1:'Brasil',la1:'América Latina Norte',la2:'América Latina Sul',na1:'América do Norte',euw1:'Europa Oeste',eun1:'Europa Nórdica e Leste',tr1:'Turquia',ru:'Rússia',me1:'Oriente Médio',kr:'Coreia',jp1:'Japão',oc1:'Oceania',sg2:'Sudeste Asiático',tw2:'Taiwan',vn2:'Vietnã'};
const PQ={gank:'Pego por mais de um inimigo',alone:'Longe do time, no lado inimigo',objective:'Logo antes de um objetivo do inimigo',bounty:'Entregou recompensa'},CONF=['muito baixa','baixa','média','alta'];
const TB={draft:'Draft',live:'Partida',build:'Runas e build',games:'Meus jogos'};
let S={},D=null,C={},R={},ST={},tb='',hab={},pediu=0;
let F={role:'S',allies:{},foes:{},bans:[]},sel=['foes','S'],esc_=false,q='',todos=false,foco='',linhas=null,dres=null;
let B={champ:'',role:'S'},bres=null,src='elo',pgR=-1,bq='';
let G={role:'',ranked:false},gres=null,sub='lista',quente='',most=20,lv=null;
const api=(rota,corpo)=>call('lol_pede',{rota,corpo:corpo??null});
const norm=s=>s.normalize('NFD').replace(/[^\w]/g,'').toLowerCase(),num=(x,d=1)=>Number(x).toLocaleString('pt-BR',{minimumFractionDigits:d,maximumFractionDigits:d}),int=x=>Math.round(x).toLocaleString('pt-BR'),pc=(w,n)=>n?Math.round(100*w/n)+'%':'',p1=x=>num(x*100)+'%',ms=s=>Math.floor(s/60)+':'+String(Math.round(s%60)).padStart(2,'0'),dm=t=>new Date(t).toLocaleDateString('pt-BR',{day:'2-digit',month:'2-digit'});
const nm=k=>C[k]?.name||k,kk=n=>n>=1e6?num(n/1e6)+' mi':n>=1000?int(n/1000)+' mil':int(n);
const conn=()=>S.hasKey&&S.riotId;

/* ---------- icones: todos da Riot, guardados no PC ---------- */
const U=navigator.userAgent.includes('Windows')?'http://lol.localhost/':'lol://localhost/';
const ic=(src,s,d,cls='',alt='')=>`<span class="ic ${cls}" style="--s:${s}px"${d?` data-d="${esc(d)}"`:''}><img src="${U}${esc(src)}" alt="${esc(alt)}" loading="lazy" decoding="async"></span>`;
const pic=(k,s=40,cls='')=>C[k]?ic(`champion/${C[k].alias}.png`,s,'c:'+k,'cp '+cls,nm(k)):`<span class="ic cp ${cls}" style="--s:${s}px"></span>`;
const iti=(id,s=36)=>ic(`item/${id}.png`,s,'i:'+id,'',D.items[id]?.name||'');
const fei=(k,s=36)=>k?String(k).split(',').map(i=>FT[i]?ic(`spell/${FT[i][0]}.png`,s,'f:'+i,'',FT[i][1]):'').join(''):'';
const run=(r,s=34,on=true)=>r?ic('rune/'+r.icon,s,'r:'+r.id,'ru '+(on?'on':''),on?r.name:''):'';
const frg=(id,s=24,on=true)=>FR[id]?ic(`rune/perk-images/StatMods/StatMods${FR[id][0]}Icon.png`,s,'g:'+id,'ru '+(on?'on':''),on?FR[id][1]:''):'';
const rot=(r,s=18)=>`<span class="ic rt" style="--s:${s}px"><img src="${U}pos/${PF[r]}-light.svg" alt=""></span>`;
const elo=(t,s=26)=>ELO[t]?`<span class="ic rt" style="--s:${s}px"><img src="${U}tier/${t.toLowerCase()}.svg" alt=""></span>`:'';
const art=(k,g)=>C[k]?`background-image:url(${U}${g?'art':'thumb'}/${C[k].alias}_0.jpg)`:'';
const habs=(k,s=40,ord='')=>(hab[k]||[]).map(h=>{const n=ord.indexOf(h.k);return`<span class="hb">${ic(h.img,s,`h:${k}:${h.k}`,'',h.nome)}<b>${h.k}</b>${ord&&n>=0?`<small>${n+1}ª</small>`:''}</span>`}).join('');
const cf=c=>c==null||c<0?'':`<span class="cf" data-c="${c}" role="img" aria-label="confiança ${CONF[c]}" title="Confiança ${CONF[c]}, pela quantidade de partidas"><i></i><i></i><i></i></span>`;
const conf_=x=>{const n=x.n,p=n?x.w/n:0,z=1.96,m=n?z/(1+z*z/n)*Math.sqrt(p*(1-p)/n+z*z/(4*n*n)):1;return m<=.04?3:m<=.08?2:m<=.16?1:0};
/* sem internet na primeira vez o icone falta: tenta de novo sozinho */
document.addEventListener('error',e=>{const t=e.target,s=t.src||'';if(t.tagName!=='IMG'||!s.startsWith(U))return;const n=+(t.dataset.n||0)+1;t.dataset.n=n;t.style.visibility='hidden';if(n<8)setTimeout(()=>{if(t.isConnected){t.src='';t.src=s.split('?')[0]+'?'+n}},n*4000)},true);
document.addEventListener('load',e=>{const t=e.target;if(t.tagName==='IMG'&&t.style.visibility&&t.src.startsWith(U))t.style.visibility=''},true);

/* ---------- o que cada coisa faz, ao passar o mouse ---------- */
let dica,dicaT;
function textoD(d){
  const [k,a,b]=d.split(':');
  if(k==='c')return C[a]&&[nm(a),C[a].pos?[...C[a].pos].map(r=>RT[r]).join(', '):''];
  if(k==='i'){const i=D.items[a];return i&&[i.name,i.txt,i.gold?int(i.gold)+' de ouro':'']}
  if(k==='r')return R[a]&&[R[a].name,R[a].txt];
  if(k==='g')return[FR[a][1],''];
  if(k==='f')return[ST[a]?.nome||FT[a][1],ST[a]?.txt];
  if(k==='h'){const h=(hab[a]||[]).find(x=>x.k===b);return h&&[h.nome,h.txt,b==='P'?'Passiva':'Tecla '+b]}
}
function mostraD(e){
  const t=e.target.closest?.('[data-d]');clearTimeout(dicaT);if(!t||!D){if(dica)dica.hidden=true;return}
  dicaT=setTimeout(()=>{
    const x=textoD(t.dataset.d);if(!x||!t.isConnected)return;
    if(!dica){dica=document.createElement('div');dica.id='dica';dica.setAttribute('popover','manual')}
    /* dentro de um dialogo aberto ela precisa estar no dialogo para aparecer por cima */
    (t.closest('dialog')||document.body).append(dica);
    dica.innerHTML=`<b>${esc(x[0])}</b>${x[2]?`<small>${esc(x[2])}</small>`:''}${x[1]?`<p>${esc(x[1])}</p>`:''}`;dica.hidden=false;
    const r=t.getBoundingClientRect(),w=dica.offsetWidth,h=dica.offsetHeight;
    dica.style.left=Math.max(8,Math.min(innerWidth-w-8,r.left+r.width/2-w/2))+'px';dica.style.top=(r.top-h-8>8?r.top-h-8:Math.min(innerHeight-h-8,r.bottom+8))+'px';
  },180);
}
document.addEventListener('pointerover',mostraD);document.addEventListener('scroll',()=>{clearTimeout(dicaT);if(dica)dica.hidden=true},true);

/* ---------- moldura ---------- */
const solo=()=>(S.leagues||[]).find(l=>l.queue==='RANKED_SOLO_5x5'),eloN=l=>`${ELO[l.tier]||l.tier}${ALTO.includes(l.tier)?'':' '+l.rank}`;
function topo_(){
  const l=solo();
  return`<div class="topo"><h1>League of Legends</h1><div class="linha">${conn()&&l?`<span class="eu_">${elo(l.tier,34)}<span><b>${eloN(l)}</b><small>${l.lp} PdL</small></span></span>`:''}<button class="bt" data-a="l-tab" data-v="cfg" ${tb==='cfg'?'aria-pressed="true"':''}>Conta e ajustes</button></div></div>
  <div class="chips abas">${Object.entries(TB).map(([k,t])=>`<button data-a="l-tab" data-v="${k}" aria-pressed="${k===tb}">${t}${k==='live'&&S.liveId?'<i class="vivo" title="Partida em andamento"></i>':''}</button>`).join('')}</div>${recado()}`;
}
function recado(){
  const r=(t,b='')=>`<p class="rec_">${t}${b}</p>`;
  if(S.staticError&&!S.ready)return r(esc(cap(S.staticError))+'. Tentando de novo.');
  if(S.antigo)return r('O Last Pick está aberto. Os dois juntos dividem o limite da sua chave, então a coleta daqui espera ele fechar.');
  if(S.error)return r(esc(cap(S.error)),S.keyBad&&tb!=='cfg'?' <button class="lk" data-a="l-tab" data-v="cfg">Trocar a chave</button>':'');
  if(S.ready&&!conn()&&tb!=='cfg')return r('Falta conectar com a Riot para ver suas partidas e as estatísticas do seu elo.',' <button class="lk" data-a="l-tab" data-v="cfg">Conectar</button>');
  return'';
}
async function base(){
  if(!S.platform){S=await api('state');if(S.ui?.role in RT){F.role=S.ui.role;sel=['foes',F.role]}B.role=F.role}
  if(!D&&S.ready){
    D=await api('static');C=Object.fromEntries(D.champs.map(c=>[c.key,c]));R={};for(const s of D.runes){R[s.id]=s;for(const l of s.slots)for(const r of l)R[r.id]=r}
    api('spells').then(v=>ST=v).catch(()=>{});
    const p=(S.styles?.[F.role]||'').replace(/^champ:/,'');B.champ=C[p]?p:C.seraphine?'seraphine':D.champs[0].key;
  }
  if(!tb)tb=conn()||S.hasKey?S.liveId?'live':'games':'cfg';
}
const pegaHab=async k=>{if(k&&!hab[k]){try{hab[k]=await api('skills?champ='+encodeURIComponent(k))}catch{hab[k]=null}}};
/* so pede de novo quando algo mudou */
const mem={};async function novo(n,k,fn){if(mem[n]!==k){const v=await fn();mem[n]=k;return v}}
V.lol=async()=>{
  await base();vigia();
  if(!D)return`<div class="lol">${topo_()}<div class="vazio"><h2 style="margin:0">Baixando os dados do patch</h2><p style="margin-bottom:0">Campeões, itens e runas vêm da Riot e ficam guardados no seu PC. É só na primeira vez de cada patch.</p></div></div>`;
  return`<div class="lol">${topo_()}${await({draft,live,build,games,cfg})[tb]()}</div>`;
};
const quero=t=>{tb=t;return pag==='lol'?render().then(()=>{$('#main').scrollTop=0}):vai('lol')};

/* ---------- draft ---------- */
const guarda=(k,v)=>{S.ui={...S.ui,[k]:v};api('config',{ui:{[k]:v}}).catch(()=>{})};
const acha=(t,l=D.champs)=>{const x=norm(t);return l.map(c=>{const n=norm(c.name);return[APE[x]===c.key||n===x?0:n.startsWith(x)||c.key.startsWith(x)?1:n.includes(x)?2:9,c]}).filter(a=>a[0]<9).sort((a,b)=>a[0]-b[0]).map(a=>a[1])};
const lista=()=>{const r=sel[0]==='bans'?'':sel[1];return norm(q)?acha(q):D.champs.filter(c=>todos||!r||c.pos.includes(r))};
function poe(k){
  for(const t of['allies','foes'])for(const r in F[t])if(F[t][r]===k)delete F[t][r];
  F.bans=F.bans.filter(b=>b!==k);
  if(sel[0]==='bans'){if(F.bans.length<10)F.bans.push(k)}
  else{F[sel[0]][sel[1]]=k;const o=[...RO.map(r=>['foes',r]),...RO.map(r=>['allies',r])],i=o.findIndex(x=>x[0]===sel[0]&&x[1]===sel[1]);
    sel=o.slice(i+1).concat(o.slice(0,i+1)).find(x=>!F[x[0]][x[1]]&&!(x[0]==='allies'&&x[1]===F.role))||sel}
  esc_=false;q='';
}
const poeRota=r=>{F.role=r;guarda('role',r);if(sel[0]!=='bans'&&!esc_)sel=['foes',r]};
const bons=(p,n)=>p.reasons.filter(r=>p.n<30||!r.text.includes('de vitória no seu elo em')).slice(0,n);
const vaga=(t,r)=>{const k=F[t][r],eu=t==='allies'&&r===F.role;return`<button class="sl ${eu?'me':''} ${k?'':'no'}" data-a="l-vaga" data-v="${t}:${r}" aria-pressed="${(esc_||!!q)&&sel[0]===t&&sel[1]===r}">${k?pic(k,42):`<span class="ic cp vz" style="--s:42px">${rot(r,22)}</span>`}<span><b>${k?esc(nm(k)):'Escolher'}</b><small>${rot(r,15)}${RT[r]}${eu?' (você)':''}</small></span></button>`};
async function draft(){
  const v=await novo('draft',JSON.stringify([F,S.games,S.eloGames/25|0]),()=>api('draft',F));if(v)dres=v;
  const meu=F.allies[F.role],top=dres.picks.slice(0,8),h=top.find(p=>p.champ===foco)||top.find(p=>p.champ===meu)||top[0],ab=esc_||!!q,us=new Set([...Object.values(F.allies),...Object.values(F.foes),...F.bans]),op=F.foes[F.role],ro=sel[0]==='bans'?'':sel[1],l=ab?lista():[];
  const usa=meu?await kitDe(meu,F.role,F.foes):'';
  const escolhe=()=>`<div class="topo" style="align-items:center"><h2 style="margin:0">${sel[0]==='bans'?'Quem foi banido?':`${RT[ro]} ${sel[0]==='foes'?'inimigo':'do seu time'}`}</h2><div class="linha">${ro&&!q?`<button class="lk" data-a="l-todos">${todos?`Só os de ${RT[ro].toLowerCase()}`:'Ver todos'}</button>`:''}${ro&&F[sel[0]][ro]?'<button class="lk" data-a="l-tira">Deixar vazio</button>':''}<button class="lk" data-a="l-fecha">Fechar</button></div></div>
    ${l.length?`<div class="gc">${l.map((c,i)=>`<button data-a="l-poe" data-v="${c.key}" class="${q&&!i?'pri':''}" ${us.has(c.key)&&!q?'disabled':''}>${pic(c.key,48)}<span>${esc(c.name)}</span></button>`).join('')}</div>`:'<p class="mute" style="margin-top:14px">Nenhum campeão com esse nome.</p>'}`;
  const opcoes=()=>!h?'<p>Nenhuma opção disponível.</p>':`<h2>Opções para ${PARA[F.role]}</h2>
    <div class="st"><i class="arte" style="${art(h.champ,1)}"></i><div><h3>${esc(nm(h.champ))}</h3><ul>${bons(h,5).map(r=>`<li class="${r.pts<0?'neg':''}">${esc(r.text)}${cf(r.conf)}</li>`).join('')||'<li>Joga bem nesta rota</li>'}</ul></div>
      <div class="big">${h.n>=30?`<b>${p1(h.wr)}</b><span>no seu elo<br>${pl(h.n,'jogo','jogos')}${cf(h.conf)}</span>`:h.myN?`<b>${h.myW} de ${h.myN}</b><span>vitórias suas com ele</span>`:''}</div>
      <div class="ac">${meu===h.champ?'<span class="ja_">Seu campeão</span>':`<button class="bt p" data-a="l-meu" data-v="${h.champ}">Marcar no meu time</button>`}<button class="bt" data-a="l-build" data-v="${h.champ}">Runas e build</button></div></div>
    ${usa}
    <div class="oqs">${top.filter(p=>p!==h).slice(0,6).map(p=>{const m=bons(p,1)[0];return`<button class="oq" data-a="l-foco" data-v="${p.champ}">${pic(p.champ,40)}<b>${esc(nm(p.champ))}</b><span class="${m?.pts<0?'neg':''}">${esc(m?.text||'')}</span><em>${p.n>=30?`<strong>${p1(p.wr)}</strong><small>${pl(p.n,'jogo','jogos')}</small>`:p.myN?`<strong>${p.myW} de ${p.myN}</strong><small>suas</small>`:''}</em></button>`}).join('')}</div>
    <p class="mute pe_">${S.eloGames<300?`${S.hasKey?`Ainda juntando partidas do seu elo (${int(S.eloGames)} de 300). Por enquanto, `:'Sem a chave da Riot, '}as sugestões usam a composição, o seu estilo e o que você já jogou.`:S.model?.learned?`Em ${int(S.model.testN)} partidas de teste, só o draft apontou o vencedor em ${p1(S.model.acc)}. O jogo decide muito mais.`:`Com base em ${int(S.eloGames)} partidas do seu elo.`}</p>`;
  return`<div class="dr"><section><h2>Seu time</h2>${RO.map(r=>vaga('allies',r)).join('')}${dres.bans.length?`<h2 class="h_">Vale banir</h2><div class="vb">${dres.bans.map(b=>`<div>${pic(b.champ,34)}<span><b>${esc(nm(b.champ))}</b><small>${esc(b.text)}</small></span></div>`).join('')}</div>`:''}</section>
  <section class="mid"><div class="chips rts" role="group" aria-label="Sua rota">${RO.map(r=>`<button data-a="l-rota" data-v="${r}" aria-pressed="${r===F.role}">${rot(r)}${RT[r]}</button>`).join('')}</div>
    <div class="bs"><input data-lo="q" value="${esc(q)}" placeholder="${sel[0]==='bans'?'Campeão banido':`${RT[ro]} ${sel[0]==='foes'?'inimigo':'do seu time'}`}" autocomplete="off" spellcheck="false" aria-label="Buscar campeão"><button class="bt" data-a="l-print" title="Na janela do LoL, aperte Alt+PrtSc. Depois clique aqui ou use Ctrl+V.">Ler print</button><button class="bt" data-a="l-banir" aria-pressed="${sel[0]==='bans'}">Banir</button><button class="bt" data-a="l-limpa">Limpar</button></div>
    ${F.bans.length?`<div class="bns"><span class="mute">Banidos</span>${F.bans.map(k=>`<button data-a="l-desban" data-v="${k}" aria-label="Tirar ${esc(nm(k))} dos banidos">${pic(k,30)}</button>`).join('')}</div>`:''}
    ${linhas&&linhas.me<0?`<div class="cx"><b>Qual destes é você?</b><div class="linha" style="margin-top:10px">${linhas.allyRows.map((k,i)=>`<button class="bt" data-a="l-sou" data-v="${i}">${k?pic(k,26):''}${k?esc(nm(k)):`${i+1}ª linha`}</button>`).join('')}</div></div>`:''}
    ${ab?escolhe():opcoes()}</section>
  <section><h2>Time inimigo</h2>${RO.map(r=>vaga('foes',r)).join('')}
    ${!Object.keys(F.foes).length?`<h2 class="h_">Preencher rápido</h2><p class="mute">Na janela do LoL, aperte Alt+PrtSc. Volte aqui e use Ctrl+V: os campeões, os banimentos e a sua rota entram sozinhos.</p>${S.client?`<p class="mute" style="margin-top:8px">${S.clientSt==='on'?'Cliente do LoL conectado: a seleção entra aqui sozinha.':'Abra o cliente do LoL: a seleção entra aqui sozinha.'}</p>`:'<p style="margin-top:8px"><button class="lk" data-a="l-tab" data-v="cfg">Preencher sem print</button></p>'}`:''}
    ${dres.notes.length?`<h2 class="h_">Composição</h2>${dres.notes.map(n=>`<p class="nt_">${esc(n)}</p>`).join('')}`:''}
    ${op?nota('vs:'+op,`Sua nota contra ${esc(nm(op))}`,'Ex.: respeitar o nível 2'):''}</section></div>`;
}
const nota=(k,t,p)=>`<h2 class="h_">${t}</h2><textarea data-lo="nota" data-k="${esc(k)}" placeholder="${p}">${esc(S.notes?.[k]||'')}</textarea>`;

/* ---------- runas e itens, no draft e na partida ---------- */
/* a que mais vence com seguranca, entre as que tem uso de verdade; sem amostra, a mais usada */
const piso=x=>{const n=x.n,p=x.w/n,z=1.96;return(p+z*z/(2*n)-z*Math.sqrt(p*(1-p)/n+z*z/(4*n*n)))/(1+z*z/n)};
function melhor(v){const t=v.reduce((a,x)=>a+x.n,0),ok=v.map((x,i)=>[i,x]).filter(x=>x[1].n>=Math.max(20,t*.08));return ok.length?{i:ok.sort((a,b)=>piso(b[1])-piso(a[1]))[0][0],certo:true}:{i:0,certo:false}}
function arvore(key,s=32){
  const v=key.split(',').map(Number),a=D.runes.find(x=>x.id===v[0]),b=D.runes.find(x=>x.id===v[5]);if(!a||!b)return'<p class="mute">Página de runas de um patch antigo.</p>';
  const on=new Set(v),li=(l,g)=>`<div class="rl ${g?'g':''}">${l.map(r=>run(r,g?s*1.35:s,on.has(r.id))).join('')}</div>`,ns=x=>x.slots.flat().filter(r=>on.has(r.id)).map(r=>esc(r.name)).join(', ');
  return`<div class="av_"><div><h3>${run(a,26)}${esc(a.name)}</h3>${a.slots.map((l,i)=>li(l,!i)).join('')}<p class="mute">${ns(a)}</p></div><div><h3>${run(b,26)}${esc(b.name)}</h3>${b.slots.slice(1).map(l=>li(l)).join('')}<p class="mute">${ns(b)}</p><div class="fr_">${FRL.map((l,i)=>`<div class="rl">${l.map(x=>frg(x,24,v[8+i]===x)).join('')}</div>`).join('')}</div></div></div>`;
}
const kits=new Map();
async function buildDe(champ,role,foes){
  const k=JSON.stringify([champ,role,foes,S.eloGames/50|0,S.games]);if(!kits.has(k)){kits.set(k,await api('build',{champ,role,foes}));if(kits.size>30)kits.delete(kits.keys().next().value)}
  return kits.get(k);
}
const letras=k=>k.split('');
async function kitDe(champ,role,foes){
  let b;try{b=await buildDe(champ,role,foes)}catch{return''}await pegaHab(champ);
  const m=b.elo.n<10&&b.mine.n>b.elo.n,s=m?b.mine:b.elo,by=m?b.myBuy:b.buy;
  if(!s.runes?.length)return`<div class="cx"><b>Runas para ${esc(nm(champ))}</b><p class="mute">${S.hasKey?'Ainda não há partidas dele nesta rota na coleta. O app dá prioridade aos campeões que você escolhe.':'Conecte com a Riot para juntar partidas do seu elo.'}</p></div>`;
  const {i,certo}=melhor(s.runes),p=s.runes[i],bl=(t,h)=>h?`<div><h3>${t}</h3><div class="linha">${h}</div></div>`:'';
  return`<div class="cx kit"><div class="topo" style="align-items:center"><div><b class="tt">Runas e itens de ${esc(nm(champ))}</b><p class="mute">${certo?'A página que mais vence':'A página mais usada'}, ${pc(p.w,p.n)} em ${pl(p.n,'jogo','jogos')}${m?' seus':' do seu elo'}${cf(conf_(p))}</p></div><button class="bt" data-a="l-build" data-v="${champ}" data-r="${role}">Ver tudo</button></div>
    <div class="kg">${arvore(p.key,28)}<div class="kr">${bl('Feitiços',s.spells[0]?fei(s.spells[0].key,38):'')}${bl('Começo',by.starts[0]?by.starts[0].key.split(',').map(x=>iti(+x,34)).join(''):'')}${by.n>=5?bl('Itens, em ordem',by.slots.map(x=>x[0]?iti(x[0].id,38):'').join(''))+bl('Botas',by.boots[0]?iti(by.boots[0].id,38):'')+bl('Habilidades',by.skills[0]?hab[champ]?habs(champ,36,by.skills[0].key):esc(letras(by.skills[0].key).join(', ')):''):''}</div></div></div>`;
}

/* ---------- partida ---------- */
function jog(p,dir,parc){
  if(!p)return'<div class="lp"></div>';
  const n=p.w+p.l,com=p.recent.filter(x=>x.champ===p.champ),ti=p.hidden?`<b>Nome oculto</b><small>${parc?'Esperando a Riot':'Sem dados'}</small>`:`<b class="el">${elo(p.tier,24)}${p.tier?`${ELO[p.tier]||p.tier}${ALTO.includes(p.tier)?'':' '+p.rank}`:p.loaded?S.hasKey?'Sem elo':'Falta a chave':'Buscando'}</b><small>${[n?`${pc(p.w,n)} em ${int(n)}`:'',p.mastery?kk(p.mastery)+' de maestria':p.loaded&&S.hasKey?'Primeiros jogos com ele':''].filter(Boolean).join(', ')}</small>`;
  return`<div class="lp ${dir?'r':''} ${p.me?'eu':''}">${pic(p.champ,50)}<div class="n_"><b>${esc(nm(p.champ))}</b><small title="${esc(p.name)}">${p.hidden?parc?RT[p.role]:'Oculto':p.me?'Você':esc(p.name.split('#')[0])}</small><span class="fs">${fei(p.spells,20)}</span></div><div>${ti}
    <div class="rc" role="img" aria-label="${p.recent.filter(x=>x.win).length} vitórias nas últimas ${p.recent.length}">${p.recent.map(x=>`<span class="${x.win?'w':''}" title="${esc(nm(x.champ))}, ${x.k}/${x.d}/${x.a}, ${x.win?'vitória':'derrota'}">${pic(x.champ,20)}</span>`).join('')}</div>${com.length?`<small>Com ele em ${com.length} dos últimos ${p.recent.length}</small>`:''}</div></div>`;
}
const metaC=(g,troca)=>!g?'':`<div class="mt_"><div><small>Sua meta agora</small><b>${esc(g.text)}</b><p class="mute">${esc(g.tip)}</p></div><div><span class="gd" role="img" aria-label="${g.streak} de 3 seguidas">${[0,1,2].map(i=>`<i class="${i<g.streak?'on':''}"></i>`).join('')}</span><small>${g.of?`Cumprida em ${g.hits} de ${pl(g.of,'partida','partidas')}`:'Começa na próxima partida'}</small>${troca?'<button class="lk" data-a="l-meta">Trocar meta</button>':''}</div></div>`;
const forma=(m,n=20)=>`<div class="fm" role="img" aria-label="${m.slice(0,n).filter(x=>x.win).length} vitórias nas últimas ${Math.min(n,m.length)}">${m.slice(0,n).reverse().map(x=>`<i class="${x.win?'w':''}" title="${esc(nm(x.champ))}: ${x.win?'vitória':'derrota'}"></i>`).join('')}</div>`;
async function live(){
  lv=await api('live');const j=lv;
  if(!j.live){
    let m=null;if(conn()&&S.games)try{m=await jogosDe('',false)}catch{}
    const u=m?.matches||[],cs=m?.analysis.champs||[];
    return`<div class="esp">${u[0]?`<i class="arte" style="${art(cs[0]?.champ||u[0].champ,1)}"></i>`:''}<div><h2 style="margin:0">${j.msg?'Partida escondida':'Pronto para a próxima'}</h2><p>${esc(j.msg||'')||(S.noLive&&!S.hasKey?'Ligue o reconhecimento em Conta e ajustes.':'Quando a partida começar, os dez campeões, os elos e as suas runas aparecem aqui sozinhos.')}</p>
      ${u.length?`<div class="linha" style="gap:14px;margin-bottom:16px">${forma(u)}<span class="mute">${u.slice(0,20).filter(x=>x.win).length} vitórias nas últimas ${Math.min(20,u.length)}</span></div>`:''}
      ${S.hasKey?`<div class="linha"><button class="bt p" data-a="l-confere">Conferir agora</button>${j.at?`<span class="mute">Última consulta às ${new Date(j.at).toLocaleTimeString('pt-BR',{hour:'2-digit',minute:'2-digit'})}</span>`:''}</div>`:'<button class="bt p" data-a="l-tab" data-v="cfg">Conectar com a Riot</button>'}</div></div>
      ${metaC(S.goal,true)}${cs.length?`<h2>Seus campeões</h2><div class="cc_">${cs.slice(0,6).map(c=>`<button data-a="l-build" data-v="${c.champ}" data-r="${(C[c.champ]?.pos||'S')[0]}"><i class="arte" style="${art(c.champ)}"></i><b>${esc(nm(c.champ))}</b><small>${pc(c.w,c.n)} em ${pl(c.n,'jogo','jogos')}</small></button>`).join('')}</div>`:''}`;
  }
  const L=j.live,de=(a,r)=>L.players.find(p=>p.ally===a&&p.role===r),eu=L.players.find(p=>p.me),op=eu&&de(false,eu.role),oc=L.players.filter(p=>p.hidden).length;
  const inf=L.partial?`Campeões e rotas informados pelo próprio jogo. ${esc(j.msg||'')||(S.hasKey?L.loading?'Ainda buscando elo e jogos recentes, seu oponente de rota primeiro.':'':'Conecte com a Riot para ver elo e jogos recentes.')}`:`Dados públicos de antes da partida.${L.loading?' Ainda buscando os jogos recentes, seu oponente de rota primeiro.':''}`;
  return`<h2 class="mn_">${eu?`Você está de ${esc(nm(eu.champ))}, ${RT[eu.role].toLowerCase()}${op?`, contra ${esc(nm(op.champ))}`:''}`:`${FILA[L.queue]||'Partida'} em andamento`}</h2><p class="mute">${inf}${L.unknown?' Você está com o nome oculto, então não dá para saber qual lado é o seu: o time azul está à esquerda.':''}</p>
    ${L.partial&&oc>1?`<div class="cx"><b>Faltam os dados dos outros jogadores</b><p class="mute">A Riot ainda não entregou esta partida pela sua conta. ${S.client?'O app também está perguntando pelos outros jogadores dela, a cada minuto.':'O app pode procurar a mesma partida pelos outros jogadores dela, se você deixar ele ler o cliente do LoL.'} Se nada aparecer, desligue no LoL a opção do Modo Streamer que esconde o nome dos outros jogadores.</p><div class="linha" style="margin-top:12px">${S.client?'':'<button class="bt p" data-a="l-cli">Ligar a leitura do cliente</button>'}<button class="bt" data-a="l-diag">Copiar diagnóstico</button></div></div>`:''}
    <div class="lns">${RO.map(r=>{const l=j.lanes.find(x=>x.role===r);return`<div class="ln_">${jog(de(true,r),0,L.partial)}<div class="mei">${rot(r,22)}<span>${RT[r]}</span>${l&&l.n>=8?`<b>${p1(l.wr)}</b>${L.unknown?'para o azul':'para o seu lado'}${cf(l.conf)}`:'<small>Sem amostra</small>'}</div>${jog(de(false,r),1,L.partial)}</div>`}).join('')}</div>
    ${S.goal?`<p class="mg_"><small>Sua meta nesta partida</small><b>${esc(S.goal.text)}</b></p>`:''}
    ${eu?await kitDe(eu.champ,eu.role,Object.fromEntries(L.players.filter(p=>!p.ally).map(p=>[p.role,p.champ]))):''}
    <div class="duas"><div><h2>Para a sua rota</h2>${j.tips.map(t=>`<p class="nt_">${esc(t.text)}${cf(t.conf)}</p>`).join('')||'<p class="mute">Ainda sem partidas suficientes para uma dica confiável.</p>'}</div><div>${op?nota('vs:'+op.champ,`Sua nota contra ${esc(nm(op.champ))}`,'Ex.: respeitar o nível 2'):''}</div></div>`;
}

/* ---------- runas e build ---------- */
const sg=x=>(x>0?'+':x<0?'−':'')+num(Math.abs(x*100));
const itL=x=>`<div class="it_">${iti(x.id,40)}<span><b>${esc(D.items[x.id]?.name||x.id)}</b><small>${Math.round(x.pick*100)}% compram${x.min?`, aos ${int(x.min)}\u00a0min`:''}</small><small>${x.n<20?`Só ${pl(x.n,'jogo','jogos')}`:`<span class="${x.sure?x.diff>0?'v_':'d_':''}">${x.sure?`${sg(x.diff)} pontos de vitória`:'Na média'}</span> em ${int(x.n)}`}</small></span></div>`;
const itF=x=>`<div class="it_">${iti(x.id,40)}<span><b>${esc(D.items[x.id]?.name||x.id)}</b><small>${Math.round(x.pick*100)}% das partidas</small><small>Vence ${pc(x.w,x.n)} em ${int(x.n)}${cf(conf_(x))}</small></span></div>`;
async function build(){
  if(!C[B.champ])B.champ=D.champs[0].key;
  const k=B.champ+B.role;bres=await buildDe(B.champ,B.role,F.foes);await pegaHab(B.champ);
  if(mem.bk!==k){mem.bk=k;pgR=-1;src=bres.elo.n>=10||!bres.mine.n?'elo':'mine'}
  const s=bres[src],by=src==='elo'?bres.buy:bres.myBuy,ac=norm(bq)?acha(bq).slice(0,8):[],sd='<span class="mute">Sem dados</span>';
  const cab=`<div class="hero"><i class="arte" style="${art(B.champ,1)}"></i><div><h2>${esc(nm(B.champ))}</h2><div class="chips rts">${RO.map(r=>`<button data-a="l-brota" data-v="${r}" aria-pressed="${r===B.role}">${rot(r)}${RT[r]}</button>`).join('')}</div><div class="hbs">${habs(B.champ,44,by.skills?.[0]?.key||'')}</div></div><div class="tc"><input data-lo="bq" value="${esc(bq)}" placeholder="Trocar de campeão" autocomplete="off" spellcheck="false" aria-label="Trocar de campeão">${ac.length?`<div class="ac_">${ac.map((c,i)=>`<button data-a="l-champ" data-v="${c.key}" class="${i?'':'pri'}">${pic(c.key,30)}${esc(c.name)}</button>`).join('')}</div>`:''}</div></div>
    <div class="chips" style="margin:20px 0">${[['elo',`Seu elo (${pl(bres.elo.n,'jogo','jogos')})`],['mine',`Suas partidas (${int(bres.mine.n)})`]].map(([k,t])=>`<button data-a="l-src" data-v="${k}" aria-pressed="${k===src}">${t}</button>`).join('')}</div>`;
  if(!s.n)return cab+`<p class="mute">${src==='elo'?S.hasKey?`Nenhuma partida de ${esc(nm(B.champ))} nesta rota apareceu na coleta ainda. Ela continua sozinha enquanto você não está jogando.`:'Conecte com a Riot para começar a juntar builds do seu elo.':'Você ainda não jogou com ele nesta rota.'}</p>`;
  const me=melhor(s.runes);if(pgR<0||pgR>=s.runes.length)pgR=me.i;
  return cab+`<p class="${s.n<30?'mute':''}" style="margin-bottom:6px">${s.n<30?'Amostra pequena: use como ideia, não como regra.':`<b class="gr_">${p1(s.w/s.n)}</b> de vitória em ${pl(s.n,'jogo','jogos')}${cf(conf_(s))}`}</p>
  <div class="bd"><section><h2>Runas</h2><div class="pgs">${s.runes.map((r,i)=>{const v=r.key.split(',');return`<button data-a="l-pg" data-v="${i}" aria-pressed="${i===pgR}">${run(R[v[1]],36)}${run(R[v[5]],20)}<span><b>${esc(R[v[1]]?.name||'Página')}</b><small>${pc(r.w,r.n)} em ${pl(r.n,'jogo','jogos')}${cf(conf_(r))}</small>${i===me.i?`<em>${me.certo?'A que mais vence':'A mais usada'}</em>`:''}</span></button>`}).join('')}</div>${s.runes.length?arvore(s.runes[pgR].key,36):''}
      <h2>Feitiços</h2><div class="gi">${s.spells.map(x=>`<div class="it_">${fei(x.key,36)}<span><b>${x.key.split(',').map(i=>FT[i]?.[1]||i).join(' e ')}</b><small>${pl(x.n,'jogo','jogos')}</small></span></div>`).join('')}</div></section>
    <section>${bres.notes.length||by.versus.length?`<h2>Contra este time</h2>${by.versus.length?`<div class="gi">${by.versus.map(x=>`<div class="it_">${iti(x.id,40)}<span><b>${esc(D.items[x.id]?.name)}</b><small>${Math.round(x.pick*100)}% compram contra ${esc(x.label)}</small><small>Nos outros jogos, ${Math.round(x.usual*100)}%</small></span></div>`).join('')}</div>`:''}${bres.notes.map(n=>`<p class="nt_">${esc(n)}</p>`).join('')}`:''}
      ${by.n>=5?`<h2>Ordem de compra</h2><div class="ods">${by.slots.map((v,i)=>`<div><h3>${i+1}º item</h3>${v.map(itL).join('')||sd}</div>`).join('')}</div>
      <div class="ods"><div><h3>Botas</h3>${by.boots.map(itL).join('')||sd}</div><div><h3>Começo</h3>${by.starts.map(x=>`<div class="it_">${x.key.split(',').map(i=>iti(+i,34)).join('')}<span><small>${Math.round(100*x.n/by.n)}%</small></span></div>`).join('')||sd}</div><div><h3>Ordem das habilidades</h3>${by.skills.map(x=>`<p class="so">${letras(x.key).map(l=>{const h=(hab[B.champ]||[]).find(y=>y.k===l);return h?ic(h.img,30,`h:${B.champ}:${l}`,'',h.nome):`<b>${l}</b>`}).join('<i></i>')}<small class="mute">${pl(x.n,'jogo','jogos')}</small></p>`).join('')||sd}</div></div>
      <p class="mute pe_">De ${pl(by.n,'partida','partidas')} com a compra minuto a minuto. Cada item é comparado só com quem chegou ao mesmo ponto do jogo.</p>`:`<h2>Ordem de compra</h2><p class="mute">Aparece depois de 5 partidas com ele (${by.n} até agora). A coleta dá prioridade aos campeões que você abre aqui.</p>`}
      ${s.supp.length?`<h2>Item de suporte</h2><div class="gi">${s.supp.map(itF).join('')}</div>`:''}
      <details ${by.n>=5?'':'open'}><summary>Itens no fim da partida</summary><p class="mute" style="margin:8px 0 12px">Aqui a vitória engana: quem está ganhando completa mais itens.</p><div class="gi">${[...s.boots,...s.items].map(itF).join('')||sd}</div></details>
      <p style="margin-top:22px"><button class="bt p" data-a="l-copia">Copiar conjunto para a loja</button></p><p class="mute" style="margin-top:8px">No cliente do LoL, abra Coleção, Itens, Importar conjunto, e cole.</p></section></div>`;
}
function conjunto(){
  const s=bres[src],by=src==='elo'?bres.buy:bres.myBuy,b=[],p=(type,ids)=>{if(ids.length)b.push({type,items:ids.map(id=>({id:String(id),count:1}))})};
  p('Início',by.starts[0]?by.starts[0].key.split(',').map(Number):bres.start);p('Item de suporte',s.supp.map(x=>x.id));
  if(by.n>=5){by.slots.forEach((v,i)=>p(`${i+1}º item`,v.map(x=>x.id)));p('Botas',by.boots.map(x=>x.id));p('Contra este time',by.versus.map(x=>x.id))}else{p('Botas',s.boots.map(x=>x.id));p('Mais usados',s.items.map(x=>x.id))}
  return{title:`Tsuzuku ${nm(B.champ)} ${RT[B.role]}`,associatedMaps:[11],associatedChampions:[C[B.champ].id],blocks:b};
}

/* ---------- meus jogos ---------- */
const jc=new Map();
async function jogosDe(role,ranked){const k=JSON.stringify([role,ranked,S.riotId,S.games,S.eloGames/50|0]);if(!jc.has(k)){const v=await api(`matches?role=${role}&ranked=${ranked?1:0}`);jc.set(k,v);if(jc.size>6)jc.delete(jc.keys().next().value)}return jc.get(k)}
const sac=(m,s=30)=>(m.items||[]).filter(i=>D.items[i]).map(i=>iti(i,s)).join('');
const PT_=(x,y)=>[x/100,149-y/100];
function mapa(ds,hl,t){
  const L=d=>`<path d="${d}" fill="none" stroke="var(--mute)" stroke-opacity=".5" stroke-width="1.5" stroke-linecap="round"/>`;
  return`<svg class="map" viewBox="0 0 149 149" role="img" aria-label="Mapa com ${ds.length} mortes"><path d="M12 26 Q48 52 74 76 T124 124" fill="none" stroke="var(--rio)" stroke-width="13" stroke-linecap="round"/>${L('M14 116 L14 26 Q14 14 27 14 L116 14')}${L('M33 134 L122 134 Q135 134 135 121 L135 33')}${L('M36 113 L113 36')}${L('M5 109 A36 36 0 0 1 40 144')}${L('M109 5 A36 36 0 0 0 144 40')}<text x="6" y="128" fill="var(--mute)" font-size="6">Sua base</text>
  ${ds.map(d=>{const [x,y]=PT_(d.x,d.y),on=!hl||(hl==='early'?d.t<840:(d.why||[]).includes(hl));return on?`<g stroke="var(--ruim)" stroke-width="1.6" stroke-linecap="round" opacity="${ds.length>60&&!hl?.6:.95}"><path d="M${x-2} ${y-2}l4 4m0-4l-4 4"/>${t?`<text x="${x+3.5}" y="${y+2}" font-size="5.8" stroke="none" fill="var(--ink)">${ms(d.t)}</text>`:''}</g>`:''}).join('')}</svg>`;
}
function marcas(lo,hi){if(hi-lo<1e-9){lo-=1;hi+=1}const w=(hi-lo)/2,p=10**Math.floor(Math.log10(w)),st=[1,2,2.5,5,10].map(x=>x*p).find(x=>x>=w)||10*p,a=Math.floor(lo/st)*st,o=[];for(let v=a;v<hi+st*.999;v+=st)o.push(+v.toFixed(6));return o}
function linha_(pts,f){
  const W=340,H=142,l=44,b=20,top=10,ok=pts.map((p,i)=>[p,i]).filter(x=>x[0].v!=null),vs=ok.map(x=>x[0].v),t=marcas(Math.min(...vs),Math.max(...vs)),lo=t[0],hi=t.at(-1),x=i=>l+8+i*(W-l-24)/Math.max(1,pts.length-1),y=v=>top+(H-b-top)*(1-(v-lo)/(hi-lo)),ca=Math.ceil(pts.length/4);
  return`<svg class="lnh" viewBox="0 0 ${W} ${H}" width="100%" role="img" aria-label="${esc(ok.map(([p])=>`${p.x}: ${f(p.v)}`).join('; '))}"><g font-size="11" fill="var(--mute)">${t.map(v=>`<line x1="${l}" x2="${W-8}" y1="${y(v)}" y2="${y(v)}" stroke="var(--line)"/><text x="${l-6}" y="${y(v)+4}" text-anchor="end">${f(v,1)}</text>`).join('')}${pts.map((p,i)=>(pts.length-1-i)%ca?'':`<text x="${x(i)}" y="${H-4}" text-anchor="middle">${p.x}</text>`).join('')}</g><polyline points="${ok.map(([p,i])=>`${x(i).toFixed(1)},${y(p.v).toFixed(1)}`).join(' ')}" fill="none" stroke="var(--acc)" stroke-width="2" stroke-linejoin="round"/>${ok.map(([p,i])=>`<circle cx="${x(i).toFixed(1)}" cy="${y(p.v).toFixed(1)}" r="4.2" fill="${p.fino?'var(--bg)':'var(--acc)'}" stroke="var(--acc)" stroke-width="2"><title>${esc(f(p.v))}, ${esc(p.sub)}</title></circle>`).join('')}</svg>`;
}
const pdlN=v=>{if(v>=2800)return`Mestre ${v-2800} PdL`;const d=Math.floor(v/100);return`${Object.values(ELO)[d>>2]} ${['IV','III','II','I'][d&3]}, ${v%100} PdL`},pdlC=v=>v>=2800?'Mestre':`${Object.values(ELO)[Math.floor(v/400)]?.slice(0,3)} ${['IV','III','II','I'][Math.floor(v/100)&3]}`;
const MED=[['deaths','Mortes por partida',1,'Mortes por partida',1],['csm','Farm por minuto',1,'Farm por minuto',0],['gold15','Ouro contra a rota aos 15 min',0,'Ouro contra a rota aos 15',0],['kp','Participação em abates',0,'Participação em abates',0],['err','Erros por partida',1,'',1]];
function evolui(g){
  const W=g.weeks||[],dd=new Map();for(const p of g.pdl||[])if(p.q==='RANKED_SOLO_5x5')dd.set(new Date(p.t).toDateString(),p);
  const ca=(t,c,s)=>`<figure><figcaption><b>${t}</b>${s||''}</figcaption>${c}</figure>`,un=k=>k==='kp'?'%':'';
  const cs=MED.map(([k,n,dc,r,menos])=>{if(W.filter(w=>w[k]!=null).length<2)return'';const t=g.analysis.trends.find(t=>t.label===r),f=v=>(k==='gold15'&&v>0?'+':'')+(k==='gold15'?int(v):num(v,dc))+un(k);let s='';
    if(t){const d=+t.now.toFixed(t.dec)- +t.prev.toFixed(t.dec);s=`<small class="${!d||!t.real?'':(d>0)!==!!menos?'v_':'d_'}">${!d?`${f(t.now)}, igual às ${g.analysis.trendN} anteriores`:`De ${f(t.prev)} para ${f(t.now)} nas últimas ${g.analysis.trendN}${t.real?'':', variação normal'}`}</small>`}
    return ca(n,linha_(W.map(w=>({x:dm(w.start),v:w[k],fino:w.n<3,sub:`semana de ${dm(w.start)}, ${pl(w.n,'partida','partidas')}`})),f),s)}).join('');
  const lp=[...dd.values()],lc=lp.length>1?ca('PdL na solo/duo',linha_(lp.slice(-30).map(p=>({x:dm(p.t),v:p.v,sub:`${dm(p.t)}, ${p.w} V ${p.l} D`})),(v,e)=>e?pdlC(v):pdlN(v)),`<small>${pdlN(lp.at(-1).v)}</small>`):'';
  return cs||lc?`<p class="mute" style="margin-bottom:18px">Cada ponto é uma semana. Ponto vazado tem menos de 3 partidas e diz pouco.</p><div class="evo">${lc}${cs}</div>`:'<p class="mute">Aparece quando houver partidas em pelo menos 2 semanas.</p>';
}
const lch=l=>`<tr><td>${pic(l.champ,30)}</td><td>${esc(nm(l.champ))}</td><td class="n">${l.w} V ${l.n-l.w} D</td><td class="n">${pc(l.w,l.n)}${cf(conf_(l))}</td></tr>`;
function melhora(g){
  const a=g.analysis;
  return`<div class="duas"><div><h2>O que mais se repete nas derrotas</h2>${a.patterns.length?`<p class="mute">Só aparece o que dificilmente é coincidência. Clique para ver no mapa.</p>${a.patterns.slice(0,5).map(p=>`<button class="pat" data-a="l-quente" data-v="${p.id}" aria-pressed="${p.id===quente}"><b>${esc(p.title)}</b><span>${esc(p.tip)}</span>${p.withWr<0?`<small>Em ${p.games} das ${p.of} partidas em que você saiu na frente</small>`:`<span class="wb"><small>Acontece</small><i style="--v:${p.withWr*100}%;--c:var(--ruim)"></i><em>${Math.round(p.withWr*100)}%</em><small>Não</small><i style="--v:${p.withoutWr*100}%;--c:var(--bom)"></i><em>${Math.round(p.withoutWr*100)}%</em></span>`}</button>`).join('')}`:`<p class="mute">${a.n<10?'Ainda são poucas partidas para apontar um padrão com segurança.':'Nenhum erro se destaca nas derrotas com esse filtro.'}</p>`}</div>
    <div><h2>Onde você morre</h2>${mapa(a.deaths,['early','gank','alone','objective','bounty'].includes(quente)?quente:'')}<p class="mute" style="margin-top:8px">${pl(a.deaths.length,'morte','mortes')}. A sua base está sempre embaixo.</p></div></div>
  ${g.bench.length?`<h2>Onde dá para ganhar mais</h2><p class="mute">Sua média comparada com ${int(S.eloGames)} partidas do seu elo.</p><table><tr><th></th><th class="n">Você</th><th class="n">Quem joga assim vence</th><th class="n">Próxima faixa</th><th class="n">Quem chega lá vence</th></tr>${g.bench.slice(0,5).map(t=>`<tr><td>${rot(t.role)} ${RT[t.role]}: ${esc(t.label.toLowerCase())}</td><td class="n">${num(t.mine,t.dec)}</td><td class="n">${p1(t.wr)}</td><td class="n">${num(t.goalLo,t.dec)} a ${num(t.goalHi,t.dec)}</td><td class="n v_">${p1(t.goalWr)}${cf(t.conf)}</td></tr>`).join('')}</table>`:''}
  <div class="tres">${a.avgs.length?`<div><h2>Você e seus oponentes</h2><table><tr><th></th><th class="n">Você</th><th class="n">Eles</th></tr>${a.avgs.map(t=>`<tr><td>${esc(t.label)}</td><td class="n ${t.me>=t.opp?'v_':'d_'}">${num(t.me)}</td><td class="n">${num(t.opp)}</td></tr>`).join('')}</table></div>`:''}<div><h2>Seus campeões</h2><table>${a.champs.slice(0,8).map(lch).join('')}</table></div><div><h2>Oponentes difíceis</h2>${a.hard.length?`<table>${a.hard.slice(0,8).map(lch).join('')}</table>`:'<p class="mute">Nenhum oponente enfrentado 3 vezes ou mais está te vencendo.</p>'}</div></div>`;
}
async function games(){
  const lendo=S.syncDone<S.syncTotal?`<p class="mute" style="margin:14px 0">Lendo suas partidas: ${S.syncDone} de ${S.syncTotal}. A análise melhora enquanto isso.</p>`:'';
  gres=await jogosDe(G.role,G.ranked);const a=gres.analysis,M=gres.matches;
  const fl=`<div class="topo fl_"><div class="chips">${[['lista','Partidas'],['evolui','Evolução'],['melhora','O que melhorar']].map(([k,t])=>`<button data-a="l-sub" data-v="${k}" aria-pressed="${k===sub}">${t}</button>`).join('')}</div><div class="linha"><select data-lo="grota" aria-label="Rota"><option value="">Todas as rotas</option>${RO.map(r=>`<option value="${r}" ${r===G.role?'selected':''}>${RT[r]}</option>`).join('')}</select><label class="ck"><input type="checkbox" data-lo="rank" ${G.ranked?'checked':''}>Só ranqueadas</label></div></div>`;
  if(!a.n)return(G.role||G.ranked?fl:'')+(lendo||`<p class="mute">${conn()?'Nenhuma partida com esse filtro.':'Conecte com a Riot para analisar suas partidas.'}</p>`);
  const t=M.reduce((q,m)=>[q[0]+m.k+m.a,q[1]+m.d],[0,0]),l=solo();
  const cab=`<div class="cab_">${S.goal?`<div class="mt"><small>Sua meta agora</small><b>${esc(S.goal.text)}</b><span class="linha"><span class="gd" role="img" aria-label="${S.goal.streak} de 3 seguidas">${[0,1,2].map(i=>`<i class="${i<S.goal.streak?'on':''}"></i>`).join('')}</span><button class="lk" data-a="l-meta">Trocar meta</button></span></div>`:''}<div><small>Últimas 20</small>${forma(M)}<span class="mute">${pc(M.slice(0,20).filter(x=>x.win).length,Math.min(20,M.length))} de vitória, ${num(t[0]/Math.max(1,t[1]))} de KDA</span></div>${l?`<div><small>Solo/duo</small><span class="eg">${elo(l.tier,52)}<b>${eloN(l)}</b></span></div>`:''}</div>`;
  const ln=m=>`<div class="pt_"><button data-a="l-abre" data-v="${esc(m.id)}" aria-label="Abrir ${esc(nm(m.champ))} contra ${esc(nm(m.opp))}"></button><span class="du">${pic(m.champ,54)}${pic(m.opp,26,'adv')}</span><div><b>${esc(nm(m.champ))}</b><span class="mute">contra ${esc(nm(m.opp))}, ${Math.round(m.dur/60)} min</span></div><div><div class="k">${m.k} / ${m.d} / ${m.a}</div><span class="${m.win?'v_':'d_'}">${m.win?'Vitória':'Derrota'}</span> <span class="mute">${dm(m.when)}</span></div><div class="bg_"><span>${fei(m.spells,26)}</span><span>${sac(m,30)}</span></div><span class="mute fg">${(m.flags||[]).slice(0,1).map(f=>esc(D.flags[f]?.Title||'')).join('')}</span><span class="bt" aria-hidden="true">Abrir</span></div>`;
  return cab+fl+lendo+(sub==='evolui'?evolui(gres):sub==='melhora'?melhora(gres):`<div class="pts_">${M.slice(0,most).map(ln).join('')}</div>${M.length>most?'<p style="margin-top:18px"><button class="bt" data-a="l-mais">Mostrar mais</button></p>':''}`);
}
function ouro(g){
  const W=430,H=180,l=46,b=22,mx=Math.max(500,...g.map(Math.abs)),st=mx>6000?4000:mx>3000?2000:mx>1200?1000:500,top=Math.ceil(mx/st)*st,x=i=>l+i*(W-l-8)/Math.max(1,g.length-1),y=v=>10+(H-b-10)*(1-(v+top)/(2*top));
  return`<svg viewBox="0 0 ${W} ${H}" width="100%" role="img" aria-label="Diferença de ouro por minuto contra o oponente de rota"><g font-size="11.5" fill="var(--mute)">${[top,0,-top].map(v=>`<line x1="${l}" x2="${W-8}" y1="${y(v)}" y2="${y(v)}" stroke="${v?'var(--line)':'var(--mute)'}"/><text x="${l-7}" y="${y(v)+4}" text-anchor="end">${v>0?'+':''}${int(v)}</text>`).join('')}${g.map((_,i)=>i&&i%(g.length>26?10:5)===0?`<text x="${x(i)}" y="${H-5}" text-anchor="middle">${i} min</text>`:'').join('')}</g><polyline points="${g.map((v,i)=>`${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ')}" fill="none" stroke="var(--acc)" stroke-width="2.2" stroke-linejoin="round"/>${g.map((v,i)=>`<rect x="${x(i)-6}" y="0" width="12" height="${H-b}" fill="transparent"><title>${i} min: ${v>0?'+':''}${int(v)} de ouro</title></rect>`).join('')}</svg>`;
}
const capa_=(m,h)=>`<div class="hero dlgh"><i class="arte" style="${art(m.champ,1)}"></i><div><h2>${esc(nm(m.champ))} contra ${esc(nm(m.opp))}</h2><p><span class="${m.win?'v_':'d_'}">${m.win?'Vitória':'Derrota'}</span> em ${ms(m.dur)}, ${FILA[m.queue]||'Partida'}, ${m.k} / ${m.d} / ${m.a}, ${Math.round(m.kp*100)}% dos abates</p></div>${h||''}<button class="fechar" data-a="l-fechad" aria-label="Fechar">×</button></div>`;
function partida(m){
  const dz=(m.deaths||[]).map(x=>m.blue?x:{...x,x:14870-x.x,y:14980-x.y});
  abre(`<div class="lol pd">${capa_(m)}
    <div class="tl_">${[m.champ,...(m.allies||[])].map(c=>pic(c,38)).join('')}<span class="mute">contra</span>${(m.foes||[]).map(c=>pic(c,38)).join('')}</div>
    <div class="tl_">${fei(m.spells,34)}<i></i>${sac(m,34)}<button class="bt" data-a="l-resumo" data-v="${esc(m.id)}" style="margin-left:auto">Resumo</button></div>
    <div class="bd"><section>${(m.goldDiff||[]).length>1?`<h2>Ouro contra ${esc(nm(m.opp))}</h2>${ouro(m.goldDiff)}`:'<p class="mute">A Riot não tem a linha do tempo desta partida.</p>'}
      ${m.flags?.length?`<h2>Pontos para rever</h2>${m.flags.map(f=>`<p class="nt_"><b>${esc(D.flags[f]?.Title)}.</b> ${esc(D.flags[f]?.Tip)}</p>`).join('')}`:''}
      ${m.buys?.length?`<h2>Ordem dos itens</h2><div class="odi">${m.buys.map(b=>`<span>${iti(b.item,38)}<small>${ms(b.t)}</small></span>`).join('')}</div>`:''}
      ${m.runes?`<h2>Suas runas</h2>${arvore(m.runes,30)}`:''}${nota('jogo:'+m.id,'Sua anotação','O que você faria diferente?')}</section>
    <section>${dz.length?`<h2>Onde você morreu</h2>${mapa(dz,'',1)}<div class="mrs">${dz.map(x=>`<div><b>${ms(x.t)}</b>${x.by?pic(x.by,34):'<span class="ic cp" style="--s:34px"></span>'}<span>${x.by?'Para '+esc(nm(x.by))+(x.n>1?` e mais ${x.n-1}`:''):'Para torre, tropas ou monstro'}${(x.why||[]).length?`<small>${x.why.map(w=>PQ[w]).join('. ')}</small>`:''}</span></div>`).join('')}</div>`:m.d?'':'<h2>Mortes</h2><p class="mute">Você não morreu nesta partida.</p>'}</section></div></div>`);
}
async function resumo(id,denovo){
  let j;try{j=await api('summary?id='+encodeURIComponent(id))}catch(e){if(!denovo)throw e;return}
  const m=j.match,s=j.summary,g=s.goal;
  abre(`<div class="lol pd" data-sum="${esc(id)}">${capa_(m,s.lp==null?'':`<div class="big"><b class="${s.lp>=0?'v_':'d_'}">${s.lp>0?'+':s.lp<0?'−':''}${Math.abs(s.lp)}</b><span>PdL</span></div>`)}
    ${s.won?`<p class="cx"><b>Meta cumprida 3 vezes seguidas:</b> ${esc(s.won)}. A próxima está aqui embaixo.</p>`:''}
    <div class="bd"><section><h2>${s.faults.length?'O que rever':'Partida limpa'}</h2>${s.faults.length?s.faults.map(f=>`<div class="nt_"><b>${esc(f.title)}</b>${f.why?`<p>${esc(f.why)}</p>`:''}<p class="mute">${esc(f.tip)}</p></div>`).join(''):'<p class="mute">Nenhum dos erros que o app acompanha apareceu.</p>'}</section>
    <section>${s.moments.length?`<h2>Contra ${esc(nm(m.opp))}</h2>${s.moments.map(t=>`<p class="nt_">${esc(t)}</p>`).join('')}`:''}${s.good.length?`<h2>O que foi bem</h2>${s.good.map(t=>`<p class="nt_ ok">${esc(t)}</p>`).join('')}`:''}</section></div>
    ${g?metaC(g):''}<div class="linha" style="margin-top:22px"><button class="bt p" data-a="l-abre" data-v="${esc(m.id)}">Ver a partida completa</button></div></div>`);
  /* os PdL chegam um pouco depois */
  if(s.lp==null&&!denovo&&Date.now()-m.when<72e5&&FILA[m.queue])setTimeout(()=>{if($('#dlg').open&&$('#dlg [data-sum]')?.dataset.sum===id)tenta(()=>resumo(id,true))},45000);
}

/* ---------- conta e ajustes ---------- */
const ESTI={'':'Qualquer coisa',h:'Hypercarry',p:'Proteger o time',e:'Iniciar luta',t:'Tanque',d:'Mergulhar e matar rápido',k:'Dano de longe',s:'Pressionar a lateral'};
const op=(k,t,d,on)=>`<div class="op"><div><label for="l-${k}"><b>${t}</b></label><p>${d}</p></div><input type="checkbox" id="l-${k}" data-lo="liga" data-k="${k}" ${on?'checked':''}></div>`;
async function cfg(){
  const M=S.model||{},st=S.styles||{};
  return`<div class="aj la"><h2>${conn()?'Conta da Riot':'Conecte sua conta para começar'}</h2>
  ${conn()?'':'<p class="mute" style="margin-bottom:14px">Abra o portal da Riot, entre com a sua conta e copie a chave. A de desenvolvimento vence em 24 horas; a pessoal, que você pede registrando o Tsuzuku, não vence.</p>'}
  <form id="l-conta" class="fc"><label>Chave da Riot<input name="k" type="password" autocomplete="off" placeholder="${S.hasKey?`Chave salva, termina em ${esc(S.keyEnd)}. Cole outra para trocar`:'RGAPI-...'}"></label><label>Seu Riot ID<input name="rid" value="${esc(S.riotId)}" placeholder="Nome#TAG" spellcheck="false"></label><label>Servidor<select name="pf">${Object.entries(SERV).map(([k,v])=>`<option value="${k}" ${k===S.platform?'selected':''}>${v}</option>`).join('')}</select></label>
    <div class="linha"><button class="bt p">Salvar</button><button type="button" class="bt" data-a="l-detecta">Usar a conta aberta no LoL</button><button type="button" class="lk" data-a="l-portal">Abrir o portal da Riot</button>${S.hasKey?'<button type="button" class="lk" data-a="l-esquece">Apagar a chave</button>':''}</div></form>
  <p class="mute" style="margin-top:12px">A chave fica cifrada pelo Windows neste PC e só é enviada à própria Riot.</p>
  <h2>Automático</h2>
  ${op('noLive','Reconhecer a partida','Lê uma vez os campeões, rotas, feitiços e nicks que a tela de carregamento já mostra.',!S.noLive)}
  ${op('client','Ler o cliente do LoL',`Preenche o draft sozinho e descobre qual conta está logada. A Riot não dá suporte oficial a essa leitura, então pode parar em qualquer atualização.${S.client?S.clientSt==='on'?' Cliente encontrado agora.':' O cliente não está aberto agora.':''}`,S.client)}
  ${op('noNotify','Mostrar avisos','Quando a partida for reconhecida e quando o resumo ficar pronto.',!S.noNotify)}
  <h2>Partidas do seu elo</h2><p class="mute">${int(S.eloGames)} partidas ranqueadas guardadas dos dois últimos patches. É delas que saem as runas, as builds e o draft. A coleta para enquanto você joga.</p>
  ${op('collect','Coletar partidas','Anda sozinha com o Tsuzuku aberto ou na bandeja, dentro do limite da sua chave.',S.collect)}
  <div class="els">${Object.keys(ELO).slice(0,7).map(k=>`<label><input type="checkbox" data-lo="elo" value="${k}" ${S.tiers.includes(k)?'checked':''}>${elo(k,26)}${ELO[k]}</label>`).join('')}</div>
  <h2>Seu estilo por rota</h2><p class="mute" style="margin-bottom:12px">Só ajuda a ordenar as opções do draft.</p><div class="ests">${RO.map(r=>`<label>${rot(r,22)}<span>${RT[r]}</span><select data-lo="estilo" data-k="${r}">${Object.entries(ESTI).map(([k,t])=>`<option value="${k}" ${(st[r]||'')===k?'selected':''}>${t}</option>`).join('')}<optgroup label="Um campeão principal">${D.champs.map(c=>`<option value="champ:${c.key}" ${st[r]==='champ:'+c.key?'selected':''}>${esc(c.name)}</option>`).join('')}</optgroup></select></label>`).join('')}</div>
  <h2>O que pesa no draft</h2>${M.testN?`<p class="mute">${M.learned?`Aprendido com ${int(M.games)} partidas e testado em ${int(M.testN)} que ficaram de fora: olhando só o draft, acertou o vencedor em ${p1(M.acc)}. Na sorte seria 50%.`:`Testado em ${int(M.testN)} partidas e a composição ainda não ajudou a prever o vencedor, então ela não está pontuando.`}</p><table>${M.factors.map((f,i)=>`<tr><td>${esc(f.label)}</td><td class="n">${!f.used?`<span class="mute">${i<3&&!M.learned?'Provisório':'Não pesa'}</span>`:i<3?'Varia':`<span class="${f.effect>0?'v_':'d_'}">${f.effect>0?'+':'−'}${num(Math.abs(f.effect))} pontos</span>`}${f.used?cf(f.conf):''}</td></tr>`).join('')}</table>`:`<p class="mute">Com 1.500 partidas do elo, o app mede quanto cada fator pesa e testa o próprio acerto (${int(M.games||S.eloGames)} até agora).</p>`}
  <h2>Regras da Riot</h2><p class="mute">Esta aba só lê: não escolhe, não bane, não aceita fila e não troca runas por você. Não mexe no jogo nem olha a memória dele, não tem nada por cima da tela e não acompanha tempos, ouro ou posições durante a partida. Quem joga com o nome oculto continua oculto. Os ícones vêm da Riot; os de rota e de elo, do CommunityDragon. Dados do patch ${esc(S.version)}. O Tsuzuku não é um produto da Riot Games nem tem o apoio dela.</p></div>`;
}

/* ---------- leitura de print ---------- */
let ocrW=null,lendo=false;
async function ocr(){
  if(!window.Tesseract)await new Promise((ok,no)=>{const s=document.createElement('script');s.src='ocr/tesseract.min.js';s.onload=ok;s.onerror=()=>no('Não consegui abrir o leitor de texto.');document.head.append(s)});
  const b=new URL('ocr',location.href).href;ocrW||=Tesseract.createWorker('por',1,{workerPath:b+'/worker.min.js',corePath:b+'/tesseract-core-simd-lstm.wasm.js',langPath:b,workerBlobURL:false,cacheMethod:'none',gzip:true});return ocrW;
}
async function textos(bmp,c){
  const w=await ocr();await w.setParameters({tessedit_pageseg_mode:'6'});
  const le=async(x0,x1)=>{const o=[];for(let i=0;i<5;i++){
    const cv=document.createElement('canvas'),sx=c.x+x0*c.w,sw=(x1-x0)*c.w,sy=c.y+(.105+.0634*i-.0175)*c.w,sh=.035*c.w,k=Math.max(1,96/sh);cv.width=sw*k;cv.height=sh*k;
    const g=cv.getContext('2d',{willReadFrequently:true});g.imageSmoothingQuality='high';g.drawImage(bmp,sx,sy,sw,sh,0,0,cv.width,cv.height);
    const d=g.getImageData(0,0,cv.width,cv.height),a=d.data;let lo=255,hi=0;const L=new Uint8Array(a.length/4);
    for(let p=0;p<L.length;p++){const v=Math.max(a[p*4],a[p*4+1],a[p*4+2]);L[p]=v;if(v<lo)lo=v;if(v>hi)hi=v}
    if(hi-lo<40){o.push([]);continue}
    for(let p=0;p<L.length;p++)a[p*4]=a[p*4+1]=a[p*4+2]=255-255*(L[p]-lo)/(hi-lo);
    g.putImageData(d,0,0);o.push((await w.recognize(cv)).data.text.split('\n').map(s=>s.trim()).filter(Boolean).slice(0,4))}
    return o};
  return{ally:await le(.0935,.235),foe:await le(.765,.934)};
}
async function lePrint(blob){
  if(lendo||!D)return;lendo=true;aviso('Lendo o print.');
  try{
    tb='draft';esc_=false;q='';const j=await call('lol_print',new Uint8Array(await blob.arrayBuffer())),bmp=await createImageBitmap(blob);let erro;linhas=null;
    for(const c of[j,...(j.alt||[])])if(!linhas||linhas.proof<8&&!linhas.sure){ // cada posicao possivel da janela precisa se confirmar
      let tx={ally:[],foe:[]};try{tx=await textos(bmp,c.client)}catch(e){console.warn(e)}
      try{const g=await api('rows',{allies:c.allies,foes:c.foes,allyText:tx.ally,foeText:tx.foe,sure:c.sure,whole:c.whole});if(!linhas||g.proof>linhas.proof){linhas=g;j.bans=c.bans}}catch(e){erro=e}}
    if(!linhas)throw erro;
    F.allies=linhas.allies;F.foes=linhas.foes;if(j.bans?.length)F.bans=j.bans.filter(k=>![...Object.values(F.allies),...Object.values(F.foes)].includes(k));
    if(linhas.me>=0)poeRota(linhas.rowRoles[linhas.me]);sel=['foes',F.role];foco='';
    const n=Object.keys(F.allies).length+Object.keys(F.foes).length;await render();
    aviso(`Li ${pl(n,'campeão','campeões')}${F.bans.length?` e ${pl(F.bans.length,'banimento','banimentos')}`:''}${linhas.me>=0?`. Sua rota: ${RT[F.role].toLowerCase()}`:''}. Confira antes de usar.`);
  }finally{lendo=false}
}
document.addEventListener('paste',e=>{if(pag!=='lol'||$('#dlg').open||$('#dlg2').open)return;const f=[...e.clipboardData?.items||[]].find(x=>x.type.startsWith('image/'))?.getAsFile();if(f){e.preventDefault();tenta(()=>lePrint(f))}});

/* ---------- cliques ---------- */
const copia=async(t,ok)=>{try{await navigator.clipboard.writeText(t)}catch{const a=document.createElement('textarea');a.value=t;document.body.append(a);a.select();const f=document.execCommand('copy');a.remove();if(!f)throw'O Windows não deixou copiar. Tente de novo.'}aviso(ok)};
const salva=async(c,ok)=>{await api('config',c);S=await api('state');await render();if(ok)aviso(ok)};
const D_=f=>b=>{f(b.dataset.v,b);return render()};
Object.assign(A,{
  'l-tab':b=>quero(b.dataset.v),
  'l-vaga':async b=>{const [t,r]=b.dataset.v.split(':'),ig=sel[0]===t&&sel[1]===r;esc_=!(ig&&esc_);sel=[t,r];q='';await render();if(esc_)$('[data-lo=q]').focus({preventScroll:true})},
  'l-poe':D_(poe),'l-todos':D_(()=>{todos=!todos}),'l-tira':D_(()=>{delete F[sel[0]][sel[1]];esc_=false}),'l-fecha':D_(()=>{esc_=false;q='';if(sel[0]==='bans')sel=['foes',F.role]}),
  'l-rota':D_(r=>{poeRota(r);foco=''}),'l-desban':D_(k=>{F.bans=F.bans.filter(x=>x!==k)}),'l-meu':D_(k=>{F.allies[F.role]=k;foco=k}),
  'l-foco':async b=>{foco=b.dataset.v;await render();$('.st')?.scrollIntoView({block:'nearest'})},
  'l-banir':async()=>{const on=sel[0]==='bans'&&esc_;sel=on?['foes',F.role]:['bans',''];esc_=!on;q='';await render();if(!on)$('[data-lo=q]').focus()},
  'l-limpa':D_(()=>{F.allies={};F.foes={};F.bans=[];linhas=null;esc_=false;foco='';sel=['foes',F.role]}),
  'l-sou':D_(i=>{poeRota(linhas.rowRoles[i]);linhas.me=+i}),
  'l-build':b=>{B={champ:b.dataset.v,role:b.dataset.r||F.role};if(tb==='live'&&lv?.live)F.foes=Object.fromEntries(lv.live.players.filter(p=>!p.ally).map(p=>[p.role,p.champ]));return quero('build')},
  'l-print':async()=>{try{for(const i of await navigator.clipboard.read()){const t=i.types.find(t=>t.startsWith('image/'));if(t)return lePrint(await i.getType(t))}}catch{throw'Aperte Ctrl+V para colar o print aqui.'}throw'Não há print copiado. Na janela do LoL, aperte Alt+PrtSc e volte aqui.'},
  'l-brota':D_(r=>{B.role=r}),'l-champ':D_(k=>{B.champ=k;bq='';const p=C[k].pos;if(p&&!p.includes(B.role))B.role=p[0]}),'l-src':D_(v=>{src=v;pgR=-1}),'l-pg':D_(v=>{pgR=+v}),
  'l-copia':()=>copia(JSON.stringify(conjunto()),'Conjunto copiado.'),
  'l-sub':D_(v=>{sub=v}),'l-quente':D_(v=>{quente=quente===v?'':v}),'l-mais':D_(()=>{most+=40}),
  'l-meta':async()=>{S.goal=(await api('goal',{next:true})).goal;await render();aviso('Meta trocada.')},
  'l-abre':async b=>{const g=gres||await jogosDe('',false);let m=g.matches.find(x=>x.id===b.dataset.v);if(!m)m=(await jogosDe('',false)).matches.find(x=>x.id===b.dataset.v);if(m)partida(m)},
  'l-resumo':b=>resumo(b.dataset.v),'l-fechad':()=>$('#dlg').close(),
  'l-confere':async()=>{await api('live/now',{});aviso('Conferindo com a Riot.');setTimeout(()=>{if(pag==='lol'&&tb==='live')tenta(render)},1800)},
  'l-cli':async()=>{await salva({client:true});await api('live/now',{});aviso('Ligado. Procurando a partida.')},
  'l-diag':()=>copia(`Tsuzuku, patch ${S.version}, servidor ${S.platform}\nleitura do cliente: ${S.client?S.clientSt:'desligada'}\njogadores com nome no jogo: ${lv.live.players.filter(p=>!p.hidden).length} de 10\n${(lv.log||[]).join('\n')}`,'Diagnóstico copiado. Ele não tem nomes nem a sua chave.'),
  'l-portal':()=>api('portal',{}),
  'l-detecta':async()=>{const x=await api('detect',{});S=await api('state');await render();aviso('Conta encontrada: '+x.riotId)},
  'l-esquece':()=>salva({forgetKey:true},'Chave apagada.'),
});
document.addEventListener('submit',e=>{if(e.target.id!=='l-conta')return;const t=e.target;tenta(async()=>{const c={riotId:t.rid.value,platform:t.pf.value},k=t.k.value.trim();if(k)c.key=k;const era=conn();t.k.value='';document.activeElement?.blur();await salva(c,'Salvo.');if(!era&&conn())await quero('games')})});
document.addEventListener('input',e=>{const k=e.target.dataset.lo;if(k==='q'){q=e.target.value;tenta(render)}else if(k==='bq'){bq=e.target.value;tenta(render)}});
document.addEventListener('keydown',e=>{
  const k=e.target.dataset?.lo;
  if(pag==='lol'&&e.ctrlKey&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==='f'){const c=$('[data-lo=q],[data-lo=bq]');if(c&&!$('#dlg').open){e.preventDefault();c.focus();c.select()}}
  if(k!=='q'&&k!=='bq')return;
  if(e.key==='Enter'){e.preventDefault();const c=norm(e.target.value)&&acha(e.target.value)[0];if(!c)return;tenta(async()=>{if(k==='q'){poe(c.key);await render();$('[data-lo=q]').focus()}else await A['l-champ']({dataset:{v:c.key}})})}
  else if(e.key==='Escape'){e.preventDefault();q=bq='';esc_=false;tenta(render)}
});
document.addEventListener('change',e=>{const t=e.target,k=t.dataset.lo;if(!k)return;tenta(async()=>{
  if(k==='nota'){const x=t.dataset.k;await api('note',{key:x,text:t.value});S.notes={...S.notes,[x]:t.value};t.defaultValue=t.value;aviso('Nota salva.')}
  else if(k==='grota'){G.role=t.value;quente='';most=20;await render()}else if(k==='rank'){G.ranked=t.checked;most=20;await render()}
  else if(k==='liga'){const n=t.dataset.k;await salva({[n]:/^no/.test(n)?!t.checked:t.checked,...(n==='collect'?{tiers:S.tiers}:{})},t.checked?'Ligado.':'Desligado.')}
  else if(k==='elo'){const v=$$('[data-lo=elo]').filter(x=>x.checked).map(x=>x.value);if(!v.length){t.checked=true;throw'Deixe pelo menos um elo.'}await salva({tiers:v,collect:S.collect})}
  else if(k==='estilo')await salva({styles:{...S.styles,[t.dataset.k]:t.value}},'Estilo salvo.');
})});

/* ---------- acompanha o motor so com a aba aberta ---------- */
let vT=0,vJ='',selR='',selI=0,selF='',liveI=null,olho_=null,ult=0;
const olhando=()=>{const o=pag==='lol'&&!document.hidden&&document.hasFocus();if(o!==olho_){olho_=o;call('lol_olha',{on:o}).catch(()=>{})}};
addEventListener('focus',olhando);addEventListener('blur',olhando);
function selecao(){ // o que o cliente mostra entra no draft sozinho
  const x=S.sel,k=x?x.id+':'+x.rev:'';if(!D||!x||k===selR)return false;
  const pri=x.id!==selI;selR=k;selI=x.id;linhas=null;if(pri){selF='';esc_=false;q=''}
  F.allies={...x.allies};F.foes={...x.foes};F.bans=[...x.bans];if(x.role&&x.role!==F.role){foco='';poeRota(x.role)}
  if(x.mine&&!x.locked)foco=x.mine;else if(x.locked&&selF!==x.mine){selF=foco=x.mine;B={champ:x.mine,role:F.role}}
  if(pri){tb='draft';aviso(x.role?`Seleção reconhecida. Sua rota: ${RT[x.role].toLowerCase()}.`:'Seleção reconhecida.')}
  return pri||tb==='draft';
}
async function passo(){
  vT=0;olhando();if(pag!=='lol')return;
  if(!document.hidden)try{
    const s=await api('state'),t=JSON.stringify(s),mudou=t!==vJ;vJ=t;S=s;let re=mudou;
    if(selecao())re=true;
    if(D&&liveI!==S.liveId){if(liveI!==null&&S.liveId){tb='live';aviso('Sua partida começou.')}liveI=S.liveId;re=true}
    const quer=S.nav||(S.fresh&&!S.liveId&&!S.sel?'resumo:'+S.fresh:'');
    if(D&&quer&&!$('#dlg').open){await api('seen',{});S.nav=S.fresh='';if(quer.startsWith('resumo:')){tb='games';await render();await resumo(quer.slice(7))}}
    if(tb==='live'&&(S.liveId||Date.now()-ult>15000)){const l=await api('live');if(JSON.stringify(l)!==JSON.stringify(lv)){lv=l;re=true}ult=Date.now()}
    /* escrevendo em um campo, a tela espera */
    const a=document.activeElement,escreve=a?.matches?.('main textarea,main select,main #l-conta input');
    if(re&&!escreve&&pag==='lol'&&(!(S.syncDone<S.syncTotal)||Date.now()-ult2>4000||!D)){ult2=Date.now();await render()}
  }catch(e){console.warn(e)}
  vigia();
}
let ult2=0;
function vigia(){olhando();if(!vT&&pag==='lol')vT=setTimeout(passo,!D?500:S.sel?900:S.syncDone<S.syncTotal||S.liveId?2000:3000)}
/* veio de um aviso do Windows: "lol/live", "lol/resumo:ID" */
window.lolVai=async a=>{const x=a.slice(4);await base();if(x.startsWith('resumo:')){await quero('games');await api('seen',{}).catch(()=>{});await resumo(x.slice(7))}else await quero(x in TB?x:'live')};
window.LOL_={ocr,get S(){return S},get D(){return D},get F(){return F},lePrint,get tb(){return tb}};
})();
