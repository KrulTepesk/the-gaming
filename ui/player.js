'use strict';
const $=(s,e=document)=>e.querySelector(s),$$=(s,e=document)=>[...e.querySelectorAll(s)];
const T=window.__TAURI__,call=(c,a)=>T.core.invoke(c,a),mpv=(...args)=>call('pl_cmd',{args});
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';'),n1=x=>Number(x||0).toLocaleString('pt-BR',{maximumFractionDigits:2});
const P={};/* estado do mpv */ let mini=false,F={videos:[],idx:0},pref={},painel='',carregou=false,arrasta=false;
const IC={play:'M6 3l15 9-15 9z',pause:'M5 3h5v18H5zM14 3h5v18h-5z',vol:'M3 9h4l6-5v16l-6-5H3zM16 8a5 5 0 0 1 0 8zM16 4a9 9 0 0 1 0 16v-2.500a6.500 6.500 0 0 0 0-11z',mudo:'M3 9h4l6-5v16l-6-5H3zM15 9.500l1.500-1.500 2.500 2.500L21.500 8 23 9.500 20.500 12 23 14.500 21.500 16 19 13.500 16.500 16 15 14.500 17.500 12z'};
const svg=k=>`<svg viewBox="0 0 24 24"><path d="${IC[k]}"/></svg>`;
const hm=s=>{s=Math.max(0,Math.floor(s||0));const h=Math.floor(s/3600),m=Math.floor(s%3600/60),x=String(s%60).padStart(2,'0');return h?`${h}:${String(m).padStart(2,'0')}:${x}`:`${m}:${x}`};
let avT,flT,qT;
function aviso(t){$('#av').innerHTML=`<div>${esc(t)}</div>`;clearTimeout(avT);avT=setTimeout(()=>$('#av').innerHTML='',4500)}
function flash(t){const f=$('#flash');f.textContent=t;f.classList.add('on');clearTimeout(flT);flT=setTimeout(()=>f.classList.remove('on'),900)}
const tenta=async f=>{try{return await f()}catch(e){aviso(typeof e==='string'?e:e?.message||'Algo deu errado.')}};
/* com os controles na tela, a legenda sobe para nao ficar embaixo deles */
let subiu=null;function sobeLeg(on){const v=(pref['sub-pos']??100)-(on&&!mini?Math.min(18,9000/innerHeight):0);if(carregou&&v!==subiu){subiu=v;mpv('set_property','sub-pos',Math.round(v)).catch(()=>{})}}
function acorda(){document.body.classList.remove('quieto');sobeLeg(true);clearTimeout(qT);qT=setTimeout(()=>{if(!P.pause&&!painel&&!$('#fim:not([hidden])')&&!document.activeElement?.matches('footer button:focus-visible')&&carregou){document.body.classList.add('quieto');sobeLeg(false)}},2600)}
const guarda=()=>call('set_setting',{k:'player',v:JSON.stringify(pref)}).catch(()=>{});
const ehEp=()=>F.item&&F.kind!=='filme';
const nomeV=v=>ehEp()&&v.num!=null?`${v.temp?`T${v.temp} · `:''}Episódio ${n1(v.num)}`:v.nome;

/* ---------- idiomas ---------- */
const LING={pt:'Português',por:'Português',pob:'Português (Brasil)',pb:'Português (Brasil)','pt-br':'Português (Brasil)','pt-pt':'Português (Portugal)',ja:'Japonês',jpn:'Japonês',en:'Inglês',eng:'Inglês','en-us':'Inglês',es:'Espanhol',spa:'Espanhol','es-419':'Espanhol (América Latina)',ko:'Coreano',kor:'Coreano',zh:'Chinês',chi:'Chinês',zho:'Chinês',fr:'Francês',fre:'Francês',fra:'Francês',de:'Alemão',ger:'Alemão',deu:'Alemão',it:'Italiano',ita:'Italiano',ru:'Russo',rus:'Russo',ar:'Árabe',ara:'Árabe'};
const pt=t=>/^(pt|por|pob|pb)\b/i.test(t.lang||'')||/portugu|brasil|\bpt-?br\b|dublad/i.test(t.title||t['external-filename']||'');
const faixas=t=>(P['track-list']||[]).filter(x=>x.type===t);
let nmA=[];
function nomeF(t){
  if(t.type==='audio'&&!t.title&&!t.external&&nmA.length>1){const n=nmA[faixas('audio').filter(x=>!x.external).indexOf(t)];if(n)return[n,n==='Tudo'?'Todos os sons juntos':'']}
  const l=LING[(t.lang||'').toLowerCase()]||(t.lang&&t.lang!=='und'?t.lang:'')||(pt(t)?'Português':''),arq=t.external&&(t['external-filename']||'').split(/[\\/]/).pop();
  return[l||t.title||(t.type==='sub'?'Legenda ':'Áudio ')+t.id,[l&&t.title,arq&&'Arquivo: '+arq,t.type==='audio'&&t['demux-channel-count']?({1:'Mono',2:'Estéreo',6:'5.1',8:'7.1'}[t['demux-channel-count']]||t['demux-channel-count']+' canais'):'',t.forced?'Só placas':''].filter(Boolean).join(' · ')];
}
/* repete nesta obra o que a pessoa escolheu da ultima vez */
let aplicou=false;
function aplica(){
  if(aplicou||!carregou||!P['track-list']?.length)return;aplicou=true;
  const e=pref.obras?.[F.item],acha=(l,q)=>q&&(l.find(t=>(t.lang||'')===q[0]&&(t.title||'')===q[1])||l.find(t=>q[0]&&t.lang===q[0]));
  const au=faixas('audio'),su=faixas('sub');
  const a=acha(au,e?.a)||(!e?.a&&pref.dub==='pt'?au.find(pt):!e?.a&&pref.dub==='orig'?au.find(t=>/^(ja|jpn|ko|kor|zh|chi|zho)/i.test(t.lang||'')):null);
  if(a&&!a.selected)mpv('set_property','aid',a.id).catch(()=>{});
  const s=e?.s==='no'?'no':acha(su,e?.s)?.id;
  if(s!=null)mpv('set_property','sid',s).catch(()=>{});
  else if(!e?.s&&!su.some(t=>t.selected)&&!(a&&pt(a))){const p=su.find(pt);if(p)mpv('set_property','sid',p.id).catch(()=>{})}
}
function lembra(k,t){if(!F.item)return;pref.obras??={};const o=pref.obras[F.item]??={};o[k]=t==='no'?'no':[t.lang||'',t.title||''];const ks=Object.keys(pref.obras);if(ks.length>300)delete pref.obras[ks[0]];guarda()}

/* ---------- tela ---------- */
function topo(){
  const v=F.videos[F.idx]||{};$('#tit').textContent=F.titulo||v.nome||'';$('#sub').textContent=ehEp()?nomeV(v):F.titulo!==v.nome?v.nome||'':'';
  const varios=F.videos.length>1;$('#bep').hidden=$('#bant').hidden=$('#bprox').hidden=!varios;$('#bco').hidden=F.kind!=='clipe';$('#bep').textContent=F.kind==='clipe'?'Clipes':ehEp()?'Episódios':'Vídeos';$('#bant').disabled=F.idx<=0;$('#bprox').disabled=F.idx>=F.videos.length-1;
}
function barra(){
  const d=P.duration||0,t=P['time-pos']||0;if(!arrasta){$('#tp').style.width=d?t/d*100+'%':0;$('#ti').value=d?t/d*1000:0}
  $('#ti').setAttribute('aria-valuetext',hm(t));$('#tempo').textContent=`${hm(t)} / ${hm(d)}`;
  const c=(P['chapter-list']||[]),i=c.findLastIndex(x=>x.time<=t+.1),a=c[i],f=c[i+1]?.time;
  const op=a&&/^(op\b|opening|abertura|intro)/i.test(a.title||''),ed=a&&/^(ed\b|ending|encerramento|credits|créditos)/i.test(a.title||'');
  const s=ab?.de!=null&&t>=ab.de-.3&&ab.ate-t>3?ab.ate:null,pc=(op||ed)&&f&&f-a.time<200&&f-t>4,ate=pc?f:s;
  /* pulou sozinho uma vez: se a pessoa voltar para ver, fica */
  if((op&&pc||s!=null)&&pref.pulaAb&&!pulouAb&&carregou&&!P.pause){pulouAb=true;mpv('seek',ate+.05,'absolute+exact');flash('Abertura pulada');return}
  $('#pular').hidden=ate==null||!$('#fim').hidden||!!painel;$('#pular').textContent=pc&&!op?'Pular encerramento':'Pular abertura';$('#pular').onclick=()=>{mpv('seek',ate+.05,'absolute+exact');acorda()};
  if(nt&&!ntAb&&(ed&&t-a.time>1||d&&d-t<20))mostraNota();
}
const V={
  pause(){$('#bplay').innerHTML=svg(P.pause?'play':'pause');acorda()},
  volume(){$('#vol').value=P.volume;V.mute()},mute(){$('#bvol').innerHTML=svg(P.mute||!P.volume?'mudo':'vol')},
  'chapter-list'(){const d=P.duration;$('#tcap').innerHTML=d?(P['chapter-list']||[]).filter(c=>c.time>1).map(c=>`<i style="left:${c.time/d*100}%"></i>`).join(''):''},
  duration(){V['chapter-list']();barra();pintaMom();if(painel==='co'){if(!co.mexeu)co.ate=0;marcas();numeros()}},'time-pos'(){barra();if(painel==='co')previa()},'track-list'(){aplica();if(painel&&painel!=='co')abrePainel(painel)},
  'paused-for-cache'(){if(carregou)espera(P['paused-for-cache']?'':null)},
  'eof-reached'(){if(P['eof-reached'])acabou();else $('#fim').hidden=true}
};
for(const k of['sid','aid','sub-delay','audio-delay','sub-scale','sub-pos','speed','panscan','af','sub-ass-override','video-params','hwdec-current'])V[k]=()=>{if(painel&&painel!=='ep'&&painel!=='co')abrePainel(painel)};
/* ---------- abertura ---------- */
let ab=null,pulouAb=false,abDe=null,abTxt='';
async function buscaAb(){ab=null;abDe=null;abTxt='';pulouAb=false;if(!ehEp())return;const v=F.videos[F.idx],r=await call('pl_abertura').catch(()=>null);if(r&&r.path===F.videos[F.idx]?.path&&r.path===v.path){ab=r;barra();if(painel==='aj')abrePainel('aj')}}
function aberH(){
  if(!ehEp())return'';const t=ab?.de!=null,cap=(P['chapter-list']||[]).some(x=>/^(op\b|opening|abertura|intro)/i.test(x.title||''));
  return`<h2>Abertura</h2>${cap?'<p class="tot">Este arquivo já diz onde a abertura fica.</p>':abDe!=null?`<p class="tot">Começa em ${hm(abDe)}. Vá até onde ela termina.</p><button class="b txt" data-ab="fim">Termina aqui</button><button class="b txt" data-ab="nao">Cancelar</button>`
    :`<p class="tot">${abTxt||(t?`De ${hm(ab.de)} a ${hm(ab.ate)}.`:ab?.tem?'Não achei a abertura neste episódio.':'Marque uma vez, e o app acha a mesma música nos outros episódios.')}</p><button class="b txt" data-ab="ini">${ab?.tem?'Marcar de novo: começa aqui':'Começa aqui'}</button>${ab?.tem?'<button class="b txt" data-ab="tira">Esquecer as aberturas</button>':''}`}
    ${cap||ab?.tem?op('data-ab="auto"',pref.pulaAb,'Pular sozinho'):''}`;
}
async function abAcao(k){
  if(k==='auto'){pref.pulaAb=!pref.pulaAb;guarda();if(!pref.pulaAb)pulouAb=false}
  else if(k==='ini'){abDe=P['time-pos']||0;abTxt=''}
  else if(k==='nao')abDe=null;
  else if(k==='tira'){await call('pl_abertura_tira');ab=null;abTxt='Esquecidas.'}
  else{const de=abDe,ate=P['time-pos']||0;abTxt='Ouvindo o trecho…';abDe=null;abrePainel('aj');try{ab=await call('pl_abertura_marca',{de,ate});pulouAb=true;abTxt=F.videos.length>1?'Marcada. Procurando nos outros episódios…':'Marcada.'}catch(e){abTxt=String(e)}}
  abrePainel('aj');
}
/* ---------- nota do episodio ---------- */
let nt=null,ntAb=false,ntT;
function mostraNota(ate){
  if(!nt)return;ntAb=true;const e=$('#nota');clearTimeout(ntT);
  e.innerHTML=`<p>${nt.kind==='filme'?'Que nota você dá para o filme?':`Que nota você dá para o episódio ${n1(nt.num)}?`}</p><div>${[1,2,3,4,5,6,7,8,9,10].map(n=>`<button data-nt="${n}" aria-label="Nota ${n}">${n}</button>`).join('')}</div><button class="lk" data-nt="">Agora não</button>`;e.hidden=false;
  if(ate)ntT=setTimeout(()=>{if(!e.matches(':hover'))escNota();else mostraNota(ate)},ate);
}
function escNota(){$('#nota').hidden=true;ntAb=false;nt=null}
async function daNota(n){const v=nt;escNota();if(!v)return;if(!n)return call('nota_nao');await call('nota_da',{id:v.id,temp:v.temp,num:v.num,nota:+n});flash(`Nota ${n}`)}
/* null = some; '' = so a rodinha */
function espera(t,p='',erro=false){const e=$('#espera');e.hidden=t===null;if(t===null)return;e.classList.toggle('carrega',!t);$('#et').textContent=t;$('#ep').textContent=p;$('.roda').hidden=erro;$('#er').hidden=!erro;$('#eb').classList.remove('on')}
let fimT;
function acabou(){
  acorda();if(nt)mostraNota();const v=F.videos[F.idx+1];if(!v||F.kind==='clipe'||pref.seguir===false)return;
  const e=$('#fim');$('b',e).textContent=nomeV(v);e.hidden=false;let n=nt?20:8;clearInterval(fimT);const b=$('#fja');b.textContent=`Assistir agora (${n})`;
  fimT=setInterval(()=>{if(e.hidden)return clearInterval(fimT);b.textContent=`Assistir agora (${--n})`;if(n<=0){clearInterval(fimT);vai(F.idx+1)}},1000);
}
async function vai(i){if(i<0||i>=F.videos.length)return;clearInterval(fimT);$('#fim').hidden=true;carregou=aplicou=false;espera('');await tenta(()=>call('pl_vai',{idx:i}))}

/* ---------- paineis ---------- */
const aj=(r,v,k,p)=>`<div class="aj"><span>${r}</span><button class="b" data-aj="${k}" data-d="${-p}" aria-label="Diminuir: ${r}">−</button><output>${v}</output><button class="b" data-aj="${k}" data-d="${p}" aria-label="Aumentar: ${r}">+</button></div>`;
const op=(d,on,t,s='')=>`<button class="op" ${d} aria-pressed="${!!on}"><span>${esc(t)}${s?`<small>${esc(s)}</small>`:''}</span></button>`;
const atr=x=>`${x>0?'+':''}${n1(x||0)} s`;
const PN={
  ep:()=>`<h2>${$('#bep').textContent}</h2>${F.videos.map((v,i)=>op(`data-ep="${i}"`,i===F.idx,nomeV(v),[ehEp()&&v.num!=null?v.nome:'',v.visto?'Visto':v.pos>15?'Parou em '+hm(v.pos):''].filter(Boolean).join(' · '))).join('')}`,
  leg:()=>{const l=faixas('sub'),g=l.some(t=>t.selected);return`<h2>Legenda</h2>${op('data-sid="no"',!g,'Sem legenda')}${l.map(t=>op(`data-sid="${t.id}"`,t.selected,...nomeF(t))).join('')}<button class="b txt" data-junta="1">Abrir arquivo de legenda…</button>
    ${g?`<h2>Ajustar</h2>${aj('Atraso',atr(P['sub-delay']),'sub-delay',.1)}${aj('Tamanho',Math.round((P['sub-scale']||1)*100)+'%','sub-scale',.1)}${aj('Altura',n1(100-(pref['sub-pos']??100)),'sub-pos',-5)}${op('data-estilo',P['sub-ass-override']==='force','Trocar o estilo da legenda','Use se a letra do arquivo for difícil de ler')}`:''}`},
  aud:()=>{const l=faixas('audio');return`<h2>Áudio</h2>${l.map(t=>op(`data-aid="${t.id}"`,t.selected,...nomeF(t))).join('')||'<p style="padding:0 11px;color:var(--mute)">Este vídeo não tem som.</p>'}<button class="b txt" data-junta="0">Abrir arquivo de dublagem…</button>
    <h2>Preferir</h2>${[['','O padrão do arquivo'],['pt','Dublado em português'],['orig','Som original']].map(([k,t])=>op(`data-dub="${k}"`,(pref.dub||'')===k,t)).join('')}
    <h2>Ajustar</h2>${aj('Atraso',atr(P['audio-delay']),'audio-delay',.1)}${op('data-nivel',(P.af||[]).length,'Nivelar o volume','Aumenta as falas baixas e segura as explosões')}`},
  co:()=>corteH(),
  aj:()=>{const v=P['video-params']||{};return`<h2>Vídeo</h2>${aj('Velocidade',n1(P.speed||1)+'×','speed',.1)}${op('data-zoom',P.panscan>0,'Preencher a tela','Corta as bordas pretas')}${op('data-seguir',pref.seguir!==false,'Ir para o próximo sozinho')}
    <button class="b txt" data-a="foto">Tirar foto da cena</button>${aberH()}<h2>Teclado</h2><div class="tec"><b>Espaço</b>pausar<b>← →</b>5 segundos<b>J L</b>10 segundos<b>↑ ↓</b>volume<b>F</b>tela cheia<b>I</b>janelinha<b>C</b>legenda<b>A</b>áudio<b>Z X</b>atraso da legenda<b>, .</b>quadro a quadro<b>S</b>foto<b>O</b>pular 1:25${F.kind==='clipe'?'<b>T</b>cortar<b>G</b>próximo momento barulhento':''}</div>
    ${v.w?`<p style="padding:14px 11px 0;color:var(--mute)">${v.w}×${v.h}${P['hwdec-current']&&P['hwdec-current']!=='no'?' · pela placa de vídeo':''}</p>`:''}`}
};
function abrePainel(k){const e=$('#painel'),y=painel===k?e.scrollTop:0;if(painel==='co'&&k!=='co')fechaCorte();painel=k;e.hidden=!k;$$('[data-p]').forEach(b=>b.setAttribute('aria-expanded',b.dataset.p===k));if(k){e.innerHTML=PN[k]();e.scrollTop=y;if(k==='co')abriuCorte();if(k==='ep'&&!y)$('[aria-pressed=true]',e)?.scrollIntoView({block:'center'})}acorda()}

/* ---------- momentos mais barulhentos ---------- */
let mom=[],momP='';
async function buscaMom(){const v=F.videos[F.idx];mom=[];pintaMom();if(F.kind!=='clipe'||!v)return;momP=v.path;const l=await call('momentos',{path:v.path}).catch(()=>[]);if(momP!==v.path)return;mom=l;pintaMom();if(painel==='co')abrePainel('co')}
function pintaMom(){const d=P.duration||0;$('#tmom').innerHTML=d?mom.map(([t,f])=>`<button data-mom="${t}" style="left:${t/d*100}%;opacity:${.55+f*.45}" title="Momento barulhento, ${hm(t)}" aria-label="Ir para ${hm(t)}, momento barulhento"></button>`).join(''):''}
function pulaMom(){if(!mom.length)return flash('Nenhum momento em destaque');const t=P['time-pos']||0,x=mom.find(m=>m[0]-3>t+.5)||mom[0];mpv('seek',Math.max(0,x[0]-3),'absolute+exact');flash('Momento barulhento')}
/* ---------- cortar ---------- */
const FX=()=>({pe:pref.cortePe||'',x:.5,texto:'',lugar:'cima',quando:'todo',lon:false,lde:0,late:0,lv:.5});
const CO0=()=>({de:0,ate:0,mexeu:false,nome:'',fez:null,on:false,pct:0,erro:'',fx:FX()});
let co=CO0(),velC=1;
const TAM=[['20','Discord grátis','Até 20 MB'],['50','Nitro Basic','Até 50 MB'],['0','Boa qualidade','Sem limite de tamanho']];
const h1=s=>{s=Math.max(0,s||0);return`${hm(s)},${Math.floor(s*10+.001)%10}`};
const coFim=()=>co.ate||P.duration||0;
/* sem nome, usa o do clipe; se o clipe tambem nao tem, a hora */
const coNome=()=>{const n=F.videos[F.idx]?.nome||'',d=new Date();return n&&!/, \d\d:\d\d$/.test(n)?n:`Corte ${d.toLocaleDateString('pt-BR').replace(/\//g,'-')} ${String(d.getHours()).padStart(2,'0')}h${String(d.getMinutes()).padStart(2,'0')}`};
const PE=[['','Deitado','Como foi gravado'],['corta','Em pé, uma parte da tela','Para TikTok, Shorts e Reels'],['inteiro','Em pé, a tela toda','Com o fundo desfocado em cima e embaixo']];
const seg3=(k,o,v)=>`<div class="s3">${o.map(([a,t])=>`<button data-fx="${k}" data-v="${a}" aria-pressed="${String(v)===String(a)}">${t}</button>`).join('')}</div>`;
/* as faixas de som do clipe, para escolher quais vao no corte */
const NAU={Microfone:'Meu microfone',PC:'PC (música, navegador)'};
function audP(){
  const au=faixas('audio').filter(t=>!t.external);if(au.length<2)return au.map(t=>({k:'Som',n:'Som do clipe',id:t.id}));
  const l=au.map((t,i)=>{const k=nmA[i]||t.title||`Faixa ${i+1}`;return{k,n:NAU[k]||k,id:t.id}});
  return nmA[0]==='Tudo'?l.filter(x=>!x.k.startsWith('Tudo')):l;
}
const audL=k=>!(pref.corteSem||[]).includes(k);
/* os números das faixas que vão no corte. Com tudo ligado, vale a que já junta tudo: ela tem até o que não ganhou faixa própria */
function audN(){
  const p=audP(),on=p.filter(x=>audL(x.k)),t=nmA[0]==='Tudo'?faixas('audio').filter(t=>!t.external):null;
  if(t&&on.length&&on.length===p.length)return[t[0].id];
  if(t&&p.some(x=>x.k==='Microfone')&&on.length===p.length-1&&!audL('Microfone')){const i=nmA.indexOf('Tudo sem o microfone');if(i>0&&t[i])return[t[i].id]}
  return on.map(x=>x.id);
}
function audH(){
  const p=audP();if(!p.length)return'';const on=p.filter(x=>audL(x.k)),j=l=>l.length>1?l.slice(0,-1).join(', ')+' e '+l[l.length-1]:l[0];
  const fora=nmA[0]==='Tudo'&&on.length&&audN().length&&!nmA[faixas('audio').findIndex(t=>t.id===audN()[0])]?.startsWith('Tudo')&&!nmA.includes('PC');
  return`<h2>Áudio</h2>${p.map(x=>`<button class="fxa" data-au="${esc(x.k)}" aria-pressed="${audL(x.k)}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 6v4h3l4 3V3L5 6z"/>${audL(x.k)?'<path class="l" d="M11 5.5a3.5 3.5 0 0 1 0 5M12.8 3.5a6.5 6.5 0 0 1 0 9"/>':'<path class="l" d="m11.5 6 3.5 4m0-4-3.5 4"/>'}</svg><span>${esc(x.n)}</span><small>${audL(x.k)?'Vai no corte':'Fica de fora'}</small></button>`).join('')}
  <p class="tot">${on.length?p.length>1?`O corte sai com: ${esc(j(on.map(x=>x.k==='Microfone'?'microfone':x.k==='Jogo'?'jogo':x.k)))}.`:'':'O corte sai sem som.'}${fora?' Este clipe não tem a faixa PC: se tocava música, ela fica de fora.':''}</p>`;
}
/* toca no player do jeito que vai sair. `aA`: a faixa que tocava antes de abrir o painel */
let aA=null,aT='';
function audT(){
  if(!faixas('audio').length)return;const n=audN(),k=n.join();if(k===aT)return;
  if(aA==null)aA=P.aid||'auto';aT=k;mpv('faixas',n).catch(()=>{});
}
function audV(){if(aA==null)return;const a=aA;aA=null;aT='';mpv('faixas',[]).then(()=>mpv('set_property','aid',a)).catch(()=>{})}
function corteH(){
  const q=String(pref.corte??'20'),x=co.fx,m=(t,k)=>`<div class="mk"><span>${t}<output id="o${k}"></output></span><button class="b" data-ck="${k}" data-d="-0.1" aria-label="${t}: voltar um pouco">−</button><button class="b" data-ck="${k}" data-d="0.1" aria-label="${t}: avançar um pouco">+</button><button class="b txt" data-cm="${k}">Marcar aqui</button></div>`;
  return`<h2>Cortar</h2>${mom.length?`<button class="b txt" data-cmom>Usar o momento mais barulhento</button>`:''}${m('Começo','de')}${m('Fim','ate')}<p class="tot" id="ctot"></p>
  <h2>Câmera lenta</h2>${seg3('lv',[['0','Não'],['0.5','Metade'],['0.25','Um quarto']],x.lon?x.lv:0)}${x.lon?`${m('Lenta de','lde')}${m('Lenta até','late')}`:''}
  <h2>Formato</h2>${PE.map(([k,t,s])=>op(`data-pe="${k}"`,x.pe===k,t,s)).join('')}${x.pe==='corta'?`<label class="cx"><span>Parte da tela</span><input id="cxr" type="range" min="0" max="1000" value="${Math.round(x.x*1000)}"></label><p class="tot">Ou arraste o quadro em cima do vídeo.</p>`:''}
  <h2>Texto</h2><textarea id="ctx" rows="2" maxlength="160" placeholder="Escreva algo em cima do vídeo" aria-label="Texto em cima do vídeo">${esc(x.texto)}</textarea><div id="ctxo" ${x.texto.trim()?'':'hidden'}>${seg3('lugar',[['cima','Em cima'],['meio','No meio'],['baixo','Embaixo']],x.lugar)}${seg3('quando',[['todo','O vídeo todo'],['comeco','Só no começo'],...(x.lon?[['lenta','Na lenta']]:[])],x.quando)}</div>
  ${audH()}<h2>Tamanho</h2>${TAM.map(([k,t,s])=>op(`data-ct="${k}"`,q===k,t,s)).join('')}
  <input id="cnome" type="text" maxlength="90" placeholder="Nome: ${esc(coNome())}" aria-label="Nome do vídeo" value="${esc(co.nome)}"><div id="cfim"></div>`;
}
/* parte lenta dentro do corte: [de, ate] ou null */
function lento(){const x=co.fx;if(!x.lon)return null;const a=Math.max(co.de,x.lde),b=Math.min(coFim(),x.late);return b-a>=.1?[a,b]:null}
const coTotal=()=>{const l=lento();return coFim()-co.de+(l?(l[1]-l[0])*(1/co.fx.lv-1):0)};
/* mostra em cima do video como vai ficar */
function previa(){
  const e=$('#prev'),x=co.fx,on=painel==='co',v=P['video-params']||{},vw=v.dw||v.w||1920,vh=v.dh||v.h||1080;
  const t=P['time-pos']||0,l=lento(),sp=on&&!co.on&&l&&t>=l[0]&&t<l[1]?x.lv:1;if(sp!==velC){velC=sp;mpv('set_property','speed',sp).catch(()=>{})}
  if(!on||!x.pe&&!x.texto.trim()){e.hidden=true;e.dataset.k='';return}
  const k=Math.min(innerWidth/vw,innerHeight/vh),W=vw*k,H=vh*k,X=(innerWidth-W)/2,Y=(innerHeight-H)/2;
  const ve=x.quando==='todo'||x.quando==='comeco'&&t-co.de<3||x.quando==='lenta'&&(!l||sp!==1),tx=x.texto.trim()&&ve;
  /* o quadro que vai sair: na tela, ou desenhado ao lado quando e a tela toda em pe */
  const fw=x.pe==='corta'?Math.min(W,H*9/16):x.pe?Math.min(150,innerWidth/6):W,fh=x.pe==='inteiro'?fw*16/9:H,fx=x.pe==='corta'?X+(W-fw)*x.x:x.pe?Math.max(24,X+24):X,fy=x.pe==='inteiro'?(innerHeight-fh)/2:Y;
  const key=[x.pe,x.texto,x.lugar,tx,Math.round(fw),Math.round(fx),innerHeight].join('|');if(e.dataset.k===key&&!e.hidden)return;e.dataset.k=key;e.hidden=false;
  const pe=x.pe!=='',mg={cima:`top:${pe?12:6}%`,meio:'top:50%;transform:translateY(-50%)',baixo:`bottom:${pe?16:8}%`}[x.lugar],m=Math.min(fw,fh);
  e.innerHTML=`<div class="fat ${x.pe||'nada'}" style="left:${fx}px;top:${fy}px;width:${fw}px;height:${fh}px">${x.pe==='inteiro'?'<i></i>':''}${tx?`<p style="${mg};font-size:${m*.1}px;-webkit-text-stroke-width:${m*.016}px">${esc(x.texto.trim()).replace(/\n/g,'<br>')}</p>`:''}</div>`;
}
let arr=null;
$('#prev').addEventListener('pointerdown',e=>{if(!e.target.closest('.corta'))return;arr={x:e.clientX,v:co.fx.x};$('#prev').setPointerCapture(e.pointerId)});
$('#prev').addEventListener('pointermove',e=>{if(!arr)return;const v=P['video-params']||{},vw=v.dw||v.w||1920,vh=v.dh||v.h||1080,k=Math.min(innerWidth/vw,innerHeight/vh),s=vw*k-Math.min(vw*k,vh*k*9/16);if(s<1)return;co.fx.x=Math.max(0,Math.min(1,arr.v+(e.clientX-arr.x)/s));if($('#cxr'))$('#cxr').value=co.fx.x*1000;mudou()});
for(const ev of['pointerup','pointercancel'])$('#prev').addEventListener(ev,()=>arr=null);
addEventListener('resize',()=>{if(painel==='co')previa()});
/* mexeu depois de pronto: o resultado antigo nao vale mais */
function mudou(){co.erro='';if(co.fez){co.fez=null;coBaixo()}previa()}
function numeros(){if(painel!=='co')return;$('#ode').textContent=h1(co.de);$('#oate').textContent=h1(coFim());if($('#olde')){$('#olde').textContent=h1(co.fx.lde);$('#olate').textContent=h1(co.fx.late)}$('#ctot').textContent=`O vídeo fica com ${n1(Math.round(coTotal()*10)/10)} segundos.`}
function marcas(){const d=P.duration||0,e=$('#tcort');e.hidden=painel!=='co'||!d;if(d){e.style.left=co.de/d*100+'%';e.style.width=(coFim()-co.de)/d*100+'%'}const z=$('#tlen'),l=lento();z.hidden=e.hidden||!l;if(l){z.style.left=l[0]/d*100+'%';z.style.width=(l[1]-l[0])/d*100+'%'}previa()}
function coBaixo(){
  const e=$('#cfim');if(!e)return;const f=co.fez;
  e.innerHTML=co.on?`<div class="prog"><i><u style="width:${co.pct}%"></u></i><span>${co.txt||'Começando…'}</span></div><button class="b txt" data-cp>Cancelar</button>`
    :`${co.erro?`<p class="cerr">${esc(co.erro)}</p>`:''}${f?`<p class="cok"><b>Pronto, ${(f.tam/1e6).toLocaleString('pt-BR',{maximumFractionDigits:1})} MB.</b> ${f.copiou?'Já copiei: é só dar Ctrl+V na conversa do Discord.':'Está na pasta dos cortes.'}</p><button class="b txt" data-cv="1">Copiar de novo</button><button class="b txt" data-cv="0">Mostrar na pasta</button>`:''}<button class="b txt p" data-cj>${f?'Cortar de novo':'Cortar'}</button>`;
}
function abriuCorte(){audT();numeros();marcas();coBaixo();laco()}
function laco(){if(co.mexeu){mpv('set_property','ab-loop-a',co.de).catch(()=>{});mpv('set_property','ab-loop-b',coFim()).catch(()=>{})}}
function fechaCorte(){audV();for(const k of['ab-loop-a','ab-loop-b'])mpv('set_property',k,'no').catch(()=>{});$('#tcort').hidden=$('#tlen').hidden=$('#prev').hidden=true;$('#prev').dataset.k='';if(velC!==1){velC=1;mpv('set_property','speed',1).catch(()=>{})}}
function marcaC(k,t){
  const d=P.duration||0;t=Math.max(0,Math.min(d,Math.round(t*100)/100));
  if(k==='lde'||k==='late'){const x=co.fx;if(k==='lde'){x.lde=Math.min(t,d-.2);if(x.late-x.lde<.2)x.late=Math.min(d,x.lde+1)}else{x.late=Math.max(t,.2);if(x.late-x.lde<.2)x.lde=Math.max(0,x.late-1)}co.fez=null;co.erro='';numeros();marcas();coBaixo();return}
  if(k==='de'){co.de=Math.min(t,d-.5);if(coFim()-co.de<.5)co.ate=0}else{co.ate=Math.max(t,.5);if(co.ate-co.de<.5)co.de=0}
  co.mexeu=true;co.fez=null;co.erro='';numeros();marcas();coBaixo();laco();
}
const marcaAqui=async k=>{const t=await mpv('get_property','time-pos');marcaC(k,t);flash({de:'Começo marcado',ate:'Fim marcado',lde:'Lenta daqui',late:'Lenta até aqui'}[k])};
async function fazCorte(){
  const v=F.videos[F.idx],x=co.fx,l=lento();co.on=true;co.pct=0;co.txt='';co.erro='';co.fez=null;coBaixo();
  try{co.fez=await call('corta',{partes:[{path:v.path,de:co.de,ate:co.ate}],limite:+(pref.corte??20),mudo:false,faixas:faixas('audio').length?audN():null,fx:{pe:x.pe,x:x.x,texto:x.texto.trim(),lugar:x.lugar,quando:x.quando==='lenta'&&!l?'todo':x.quando,lenta:l?[l[0],l[1],x.lv]:null},nome:co.nome.trim()||coNome(),jogo:F.titulo&&F.titulo!==v.nome?F.titulo:'Vídeos'})}
  catch(e){co.erro=String(e)==='Cancelado.'?'':String(e)}finally{co.on=false;coBaixo();$('#cfim')?.scrollIntoView({block:'nearest'})}
}
async function abreCorte(){if(await call('pl_cortar',{abrir:false})&&F.kind==='clipe')abrePainel('co')}

/* ---------- acoes ---------- */
const soma=(k,d)=>{if(k==='sub-pos'){pref[k]=Math.min(150,Math.max(40,(pref[k]??100)+d));guarda();subiu=null;sobeLeg(true);abrePainel('leg');return}const L={'sub-scale':[.4,3],'sub-pos':[40,150],speed:[.25,3]}[k]||[-600,600],v=Math.min(L[1],Math.max(L[0],Math.round(((P[k]??(k==='sub-pos'?100:k==='sub-scale'||k==='speed'?1:0))+d)*100)/100));if(k==='sub-scale'||k==='sub-pos'){pref[k]=v;guarda()}return mpv('set_property',k,v)};
const pula=s=>{mpv('seek',s,'relative+exact');flash(`${s>0?'+':'−'}${Math.abs(s)} s`)};
function volume(d){const v=Math.max(0,Math.min(150,Math.round((P.volume??100)+d)));mpv('set_property','volume',v);if(P.mute)mpv('set_property','mute',false);pref.volume=v;guarda();flash(`Volume ${v}%`)}
function gira(t){const l=faixas(t),k=t==='sub'?'sid':'aid',o=t==='sub'?['no',...l.map(x=>x.id)]:l.map(x=>x.id);if(o.length<2)return flash(t==='sub'?'Sem legendas neste vídeo':'Só tem um áudio');const a=l.find(x=>x.selected)?.id??'no',v=o[(o.indexOf(a)+1)%o.length],f=l.find(x=>x.id===v);mpv('set_property',k,v);lembra(t==='sub'?'s':'a',f||'no');flash(f?nomeF(f)[0]:'Sem legenda')}
const A={
  play:()=>P['eof-reached']?mpv('seek',0,'absolute').then(()=>mpv('set_property','pause',false)):mpv('set_property','pause',!P.pause),
  ant:()=>vai(F.idx-1),prox:()=>vai(F.idx+1),menos:()=>pula(-10),mais:()=>pula(10),mudo:()=>mpv('set_property','mute',!P.mute),
  cheia:async()=>{const c=await call('pl_janela',{});if(mini){mini=false;await call('pl_janela',{mini:false})}await call('pl_janela',{cheia:!c})},
  mini:async()=>{mini=!mini;abrePainel('');await call('pl_janela',{mini})},
  foto:async()=>{await mpv('screenshot');flash('Foto salva em Imagens, na pasta Tsuzuku')}
};
document.addEventListener('click',e=>{
  const b=e.target.closest('button');if(!b){return}const D=b.dataset;
  tenta(async()=>{
    if(D.p)abrePainel(painel===D.p?'':D.p);
    else if(D.a)await A[D.a]();
    else if(D.ep!=null){abrePainel('');await vai(+D.ep)}
    else if(D.sid){await mpv('set_property','sid',D.sid==='no'?'no':+D.sid);lembra('s',D.sid==='no'?'no':faixas('sub').find(t=>t.id==D.sid))}
    else if(D.aid){await mpv('set_property','aid',+D.aid);lembra('a',faixas('audio').find(t=>t.id==D.aid))}
    else if(D.junta){if(await call('pl_junta',{legenda:D.junta==='1'}))flash(D.junta==='1'?'Legenda aberta':'Dublagem aberta')}
    else if(D.aj)await soma(D.aj,+D.d);
    else if(D.cm)await marcaAqui(D.cm);
    else if(D.ck){const V={de:()=>co.de,ate:coFim,lde:()=>co.fx.lde,late:()=>co.fx.late}[D.ck];marcaC(D.ck,V()+ +D.d);await mpv('seek',D.ck==='ate'?Math.max(co.de,coFim()-.05):V(),'absolute+exact')}
    else if(D.pe!=null){co.fx.pe=pref.cortePe=D.pe;guarda();mudou();abrePainel('co')}
    else if(D.fx){const x=co.fx;if(D.fx==='lv'){const t=P['time-pos']||0;x.lon=D.v!=='0';if(x.lon){x.lv=+D.v;if(!lento()){x.lde=Math.max(co.de,Math.min(t,coFim()-1));x.late=Math.min(coFim(),x.lde+1.5)}}else if(x.quando==='lenta')x.quando='todo'}else x[D.fx]=D.v;mudou();abrePainel('co')}
    else if(D.ct!=null){pref.corte=D.ct;guarda();abrePainel('co')}
    else if(D.mom!=null){await mpv('seek',Math.max(0,+D.mom-3),'absolute+exact')}
    else if('cmom'in D){const x=[...mom].sort((a,b)=>b[1]-a[1])[0];marcaC('de',Math.max(0,x[0]-8));marcaC('ate',Math.min(P.duration,x[0]+5));await mpv('seek',co.de,'absolute+exact')}
    else if(D.au!=null){const l=pref.corteSem||[];pref.corteSem=l.includes(D.au)?l.filter(x=>x!==D.au):[...l,D.au];guarda();mudou();abrePainel('co')}
    else if('cj'in D)await fazCorte();else if('cp'in D)await call('corta_para');
    else if(D.cv!=null){await call('arquivo',{path:co.fez.path,copiar:D.cv==='1'});if(D.cv==='1')flash('Copiado')}
    else if(D.dub!=null){pref.dub=D.dub;guarda();if(F.item&&pref.obras?.[F.item])delete pref.obras[F.item].a;aplicou=false;aplica();abrePainel('aud')}
    else if('estilo'in D){const on=P['sub-ass-override']!=='force';pref.estilo=on;guarda();await mpv('set_property','sub-ass-override',on?'force':'scale')}
    else if('nivel'in D){const on=!(P.af||[]).length;pref.nivel=on;guarda();await mpv('set_property','af',on?'dynaudnorm=g=5:f=250:r=0.9:p=0.5':'')}
    else if('zoom'in D)await mpv('set_property','panscan',P.panscan>0?0:1);
    else if('seguir'in D){pref.seguir=pref.seguir===false;guarda();abrePainel('aj')}
    else if(b.dataset.ab)await abAcao(b.dataset.ab);else if(b.dataset.nt!=null)await daNota(b.dataset.nt);
    else if(b.id==='fja')await vai(F.idx+1);else if(b.id==='fnao'){clearInterval(fimT);$('#fim').hidden=true}
    else if(b.id==='er')comeca();
  });
  if(e.detail)b.blur();
});
/* um clique pausa, dois vao para a tela cheia */
let cl;$('#tela').addEventListener('click',()=>{if(painel&&painel!=='co')return abrePainel('');clearTimeout(cl);cl=setTimeout(()=>tenta(A.play),220)});
$('#tela').addEventListener('dblclick',()=>{clearTimeout(cl);tenta(A.cheia)});
document.addEventListener('wheel',e=>{if(!e.target.closest('#painel'))volume(e.deltaY<0?5:-5)},{passive:true});
document.addEventListener('mousemove',acorda);document.addEventListener('mouseleave',()=>{if(carregou&&!P.pause&&!painel){document.body.classList.add('quieto');sobeLeg(false)}});
const TI=$('#ti'),posT=x=>Math.max(0,Math.min(1,x))*(P.duration||0);
TI.addEventListener('input',()=>{arrasta=true;$('#tp').style.width=TI.value/10+'%';mpv('seek',posT(TI.value/1000),'absolute+keyframes').catch(()=>{})});
TI.addEventListener('change',()=>{arrasta=false;mpv('seek',posT(TI.value/1000),'absolute+exact').catch(()=>{});TI.blur()});
$('#tl').addEventListener('mousemove',e=>{const r=$('#tl').getBoundingClientRect(),x=(e.clientX-r.left)/r.width,t=posT(x),c=(P['chapter-list']||[]).findLast(c=>c.time<=t)?.title;$('#tt').textContent=hm(t)+(c?' · '+c:'');$('#tt').style.left=Math.max(40,Math.min(r.width-40,x*r.width))+'px'});
$('#vol').addEventListener('input',e=>{const v=+e.target.value;mpv('set_property','volume',v);if(P.mute)mpv('set_property','mute',false);pref.volume=v;guarda()});$('#vol').addEventListener('change',e=>e.target.blur());
document.addEventListener('keydown',e=>{
  if(e.target.matches('input[type=text],textarea')){if(e.key==='Escape')e.target.blur();return}
  if(e.ctrlKey||e.altKey||e.metaKey||e.target.matches('button:focus-visible')&&(e.key===' '||e.key==='Enter'))return;
  const k=e.key.toLowerCase(),M={' ':A.play,k:A.play,arrowleft:()=>pula(-5),arrowright:()=>pula(5),j:A.menos,l:A.mais,o:()=>pula(85),arrowup:()=>volume(5),arrowdown:()=>volume(-5),m:A.mudo,f:A.cheia,enter:A.cheia,i:A.mini,c:()=>gira('sub'),a:()=>gira('audio'),s:A.foto,
    z:()=>soma('sub-delay',-.1).then(()=>flash('Legenda '+atr(P['sub-delay']))),x:()=>soma('sub-delay',.1).then(()=>flash('Legenda '+atr(P['sub-delay']))),',':()=>mpv('frame-back-step'),'.':()=>mpv('frame-step'),
    t:F.kind==='clipe'&&(()=>abrePainel(painel==='co'?'':'co')),b:painel==='co'&&(()=>marcaAqui('de')),e:painel==='co'&&(()=>marcaAqui('ate')),
    g:F.kind==='clipe'&&pulaMom,
    n:e.shiftKey&&A.prox,p:e.shiftKey&&A.ant,home:()=>mpv('seek',0,'absolute'),escape:async()=>{if(painel)abrePainel('');else if(await call('pl_janela',{}))A.cheia()}};
  if(/^[1-9]$/.test(k))M[k]=()=>mpv('seek',P.duration*k/10,'absolute');
  if(M[k]){e.preventDefault();acorda();tenta(M[k])}
});

/* ---------- comeco ---------- */
document.addEventListener('input',e=>{const t=e.target;if(t.id==='cnome')co.nome=t.value;else if(t.id==='ctx'){co.fx.texto=t.value;$('#ctxo').hidden=!t.value.trim();mudou()}else if(t.id==='cxr'){co.fx.x=t.value/1000;mudou()}});
async function lefila(){const n0=nt;carregou=aplicou=false;if(!co.on)co=CO0();if(painel==='co'){fechaCorte();abrePainel('')}F=await call('pl_estado');$('#fim').hidden=true;topo();if(painel)abrePainel(painel);if(n0){nt=n0;mostraNota(25000)}buscaAb()}
async function comeca(){
  espera('Abrindo…');await lefila();
  try{pref=JSON.parse((await call('settings')).player||'{}')||{}}catch{pref={}}
  try{
    await call('pl_inicia');abreCorte();
    for(const[k,v]of[['volume',pref.volume],['sub-scale',pref['sub-scale']],['sub-ass-override',pref.estilo?'force':'scale'],['af',pref.nivel?'dynaudnorm=g=5:f=250:r=0.9:p=0.5':'']])if(v!=null)mpv('set_property',k,v).catch(()=>{});
  }catch(e){espera('Não deu para abrir o vídeo',String(e),true)}
}
(async()=>{
  const L=T.event.listen;
  await L('pl_pct',e=>{if(carregou)return;espera('Preparando o player','Só na primeira vez: são 44 MB, e depois ele abre na hora.');$('#eb').classList.add('on');$('#eb u').style.width=e.payload+'%'});
  await L('pl',e=>{const{n,v}=e.payload;
    if(n==='file-loaded'){carregou=true;subiu=null;espera(null);aplica();acorda();buscaMom();nmA=[];{const p=F.videos[F.idx]?.path;if(p&&F.kind==='clipe')call('faixas_nome',{path:p}).then(l=>{if(F.videos[F.idx]?.path===p){nmA=l;if(painel==='co')abrePainel('co')}}).catch(()=>{})}return}
    if(n==='end-file'){if(v==='error')espera('Não deu para abrir o vídeo','O arquivo pode estar incompleto ou corrompido.',true);return}
    if(n==='fechou'){carregou=false;espera('O player fechou','Clique para abrir de novo.',true);return}
    P[n]=v;V[n]?.()});
  await L('pl_nota',e=>{nt=e.payload;ntAb=false;barra()});
  await L('pl_ab',e=>{const{feitos,de,achou}=e.payload;abTxt=feitos<de?`Procurando nos outros episódios: ${feitos} de ${de}`:`Marcada. Achei em ${achou} de ${de} ${de===1?'outro episódio':'outros episódios'}.`;if(painel==='aj'&&abDe==null)abrePainel('aj')});
  await L('pl_fila',async()=>{await lefila();abreCorte()});
  await L('corte',e=>{if(!co.on)return;co.pct=e.payload.pct;co.txt=`${e.payload.de_novo?'Ajustando o tamanho':'Gravando'}, ${co.pct}%`;coBaixo()});
  await L('marquei',e=>{const m=e.payload;if(m.title===F.titulo){flash(m.kind==='filme'?'Marcado como visto':`Episódio ${n1(m.num)} marcado`);const x=F.videos[F.idx];if(x)x.visto=true}});
  $('#bvol').innerHTML=svg('vol');$('#bplay').innerHTML=svg('pause');comeca();
})();
