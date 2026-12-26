'use strict';
const $=(s,e=document)=>e.querySelector(s), $$=(s,e=document)=>[...e.querySelectorAll(s)];
const call=(c,a)=>window.__TAURI__.core.invoke(c,a);
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const KIND={anime:'Anime',manga:'Mangá',manhua:'Manhua',manhwa:'Manhwa',serie:'Série',filme:'Filme',jogo:'Jogo'};
const KINDS={anime:'Animes',manga:'Mangás',manhua:'Manhuas',manhwa:'Manhwas',serie:'Séries',filme:'Filmes',jogo:'Jogos'};
const ST={andamento:'Em andamento',quero:'Na fila',pausado:'Pausado',completo:'Completo',largado:'Larguei'};
const LER=['manga','manhua','manhwa'];
const GEN={Action:'Ação',Adventure:'Aventura',Comedy:'Comédia',Drama:'Drama',Ecchi:'Ecchi',Fantasy:'Fantasia',Horror:'Terror','Mahou Shoujo':'Garotas mágicas',Mecha:'Mecha',Music:'Música',Mystery:'Mistério',Psychological:'Psicológico',Romance:'Romance','Sci-Fi':'Ficção científica','Science-Fiction':'Ficção científica','Slice of Life':'Cotidiano',Sports:'Esportes',Supernatural:'Sobrenatural',Thriller:'Suspense',Crime:'Crime',Family:'Família',War:'Guerra',Medical:'Médico'};
const gen=g=>GEN[g]||g;
const n1=x=>Number(x||0).toLocaleString('pt-BR',{maximumFractionDigits:1});
const pl=(n,s,p)=>`${n1(n)} ${Number(n)===1?s:p}`;
const seg=()=>Math.floor(Date.now()/1000);
function dur(s){s=Math.round(s||0);const h=Math.floor(s/3600),m=Math.floor(s%3600/60);return h>=10?`${n1(h)} h`:h?`${h} h${m?` ${m} min`:''}`:`${m} min`}
const cap=s=>s.charAt(0).toUpperCase()+s.slice(1);
const genres=i=>{try{return JSON.parse(i.genres||'[]')||[]}catch{return[]}};
const seasons=i=>{try{return JSON.parse(i.seasons||'{}')||{}}catch{return{}}};
const read=i=>LER.includes(i.kind);
/* quantos ja sairam e ainda nao foram vistos; null = nao da pra saber */
function faltam(i){
  if(i.kind==='jogo'||i.kind==='filme')return null;
  if(i.kind==='serie'){
    const s=seasons(i);if(i.latest_s==null)return null;
    let n=0;for(const k in s){const t=+k;if(t<i.season||t>i.latest_s)continue;n+=(t===i.latest_s?i.latest:s[k])-(t===i.season?i.progress:0)}
    return Math.max(0,n);
  }
  if(i.latest!=null)return Math.max(0,Math.floor(i.latest)-Math.floor(i.progress));
  return null;
}
/* o que falta para terminar: episodios ou capitulos, e o tempo em segundos */
function resta(i){
  if(i.kind==='jogo'||i.status==='completo')return null;
  if(i.kind==='filme')return i.progress>=1?null:{n:1,s:(i.minutes||110)*60};
  let n=null;
  if(i.kind==='serie'){const s=seasons(i),k=Object.keys(s);if(k.length)n=k.reduce((a,t)=>+t<i.season?a:a+s[t],0)-i.progress}
  else if(i.total)n=i.total-i.progress;else n=faltam(i);
  return n==null?null:{n:Math.max(0,Math.ceil(n)),s:Math.max(0,n)*60*(read(i)?5:i.minutes||(i.kind==='serie'?45:24))};
}
/* proximo passo: {season,progress,amount,status} ou null se ja esta no fim */
function proximo(i){
  let {season,progress,status}=i;
  if(i.kind==='filme')return progress>=1?null:{season,progress:1,amount:1,status:'completo'};
  if(status==='quero'||status==='pausado')status='andamento';
  let p=Math.floor(progress)+1;
  if(i.kind==='serie'){
    const s=seasons(i);
    if(s[season]&&p>s[season]){if(!s[season+1])return null;season++;p=1}
  }else if(i.total){
    if(progress>=i.total)return null;
    if(p>=i.total){p=i.total;status='completo'}
  }
  return{season,progress:p,amount:i.kind==='serie'&&season!==i.season?1:p-progress,status};
}
function onde(i){
  if(i.kind==='jogo')return i.played>=60?dur(i.played):'Sem horas';
  if(i.kind==='filme')return i.progress>=1?'Visto':'Não visto';
  if(i.kind==='serie')return`T${i.season} · Ep. ${n1(i.progress)}`;
  return`${read(i)?'Cap.':'Ep.'} ${n1(i.progress)}${i.total?` de ${n1(i.total)}`:''}`;
}
function extra(i){
  if(i.kind==='jogo')return i.status==='andamento'?'Jogando':ST[i.status];
  const f=faltam(i);
  const r=resta(i);
  /* ja saiu tudo: nao sao novos, sao os que faltam */
  if(i.status==='andamento'&&i.kind!=='filme'&&r?.n&&(f==null||i.total&&i.latest>=i.total))return`${r.n===1?'Falta':'Faltam'} ${n1(r.n)}`;
  if(i.status==='andamento'&&f)return pl(f,'novo','novos');
  if(i.status==='andamento'&&f===0&&i.next_at)return'Sai '+quando(i.next_at);
  if(i.status==='andamento'&&f===0)return'Em dia';
  return ST[i.status];
}
function quando(t){
  const d=new Date(t*1000),h=new Date();h.setHours(0,0,0,0);
  const n=Math.floor((new Date(d).setHours(0,0,0,0)-h)/864e5+.5),hr=d.toLocaleTimeString('pt-BR',{hour:'2-digit',minute:'2-digit'});
  return n===0?`hoje, ${hr}`:n===1?`amanhã, ${hr}`:n<7?d.toLocaleDateString('pt-BR',{weekday:'long'}).replace('-feira',''):d.toLocaleDateString('pt-BR',{day:'2-digit',month:'2-digit'});
}
/* inicio do periodo atual da rotina (dia/semana), conforme a hora do reset */
function periodo(p,hora,diaSem,ref=new Date()){
  const d=new Date(ref);d.setHours(hora,0,0,0);if(d>ref)d.setDate(d.getDate()-1);
  if(p==='semana')d.setDate(d.getDate()-((d.getDay()-diaSem+7)%7));
  return d;
}
const GLIFO={anime:'M3 4h18v13H3zM8 19h8v2H8zM10 7.5v6l5-3z',filme:'M3 4h18v16H3zM5 6v2h2V6zM5 11v2h2v-2zM5 16v2h2v-2zM17 6v2h2V6zM17 11v2h2v-2zM17 16v2h2v-2z',manga:'M2 5c4-1 7-1 9 1v14c-2-2-5-2-9-1zM22 5c-4-1-7-1-9 1v14c2-2 5-2 9-1z',jogo:'M7 7h10a5 5 0 0 1 5 5v2a4 4 0 0 1-7.5 2h-5A4 4 0 0 1 2 14v-2a5 5 0 0 1 5-5zM7 10v1.5H5.5v2H7V15h2v-1.5h1.5v-2H9V10zM15 11v2h2v-2zM17.5 13v2h2v-2z',musica:'M9 4l11-2v13.5a3.5 3 0 1 1-2-2.700V7l-7 1.300v9.200a3.5 3 0 1 1-2-2.700z'};
GLIFO.serie=GLIFO.anime;GLIFO.manhua=GLIFO.manhwa=GLIFO.manga;
const glifo=(k,c='')=>`<svg class="${c}" viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="${GLIFO[k]||GLIFO.musica}"/></svg>`;
function capa(i){return`<span class="nome">${esc(i.title)}</span>${i.icon?`<img class="icone" src="${esc(i.icon)}" alt="">`:glifo(i.kind,'glifo')}${i.cover?`<img src="${esc(i.cover)}" alt="" loading="lazy" data-img>`:''}`}
/* quadradinho das listas; com `ed`, clicar troca a imagem */
function mini(x,k='musica',ed=''){
  const im=x.cover?`<img src="${esc(x.cover)}" alt="" loading="lazy" data-k="${k}">`:'',sem=`<span class="semimg">${glifo(k)}</span>`;
  return ed?`<button class="im" data-a="img" ${ed} aria-label="Trocar imagem">${im||sem}</button>`:`<span class="im" style="pointer-events:none">${im||sem}</span>`;
}
document.addEventListener('load',e=>{const t=e.target;if(t.matches?.('[data-img]')&&t.naturalWidth>t.naturalHeight*.95)t.classList.add('largo')},true);
/* capa que nao carrega some e deixa o titulo no lugar */
document.addEventListener('error',e=>{const t=e.target;if(!t.matches?.('img')||t.closest('.ic'))return;const b=t.closest('.im');if(b)b.innerHTML=`<span class="semimg">${glifo(t.dataset.k)}</span>`;else if(t.closest('.imgs'))t.closest('button').remove();else t.remove()},true);
let avT;const AV=$('#avisos');
const topo=()=>$('#dlg2').open?$('#dlg2'):$('#dlg').open?$('#dlg'):document.body;
for(const d of['#dlg','#dlg2'])$(d).addEventListener('close',()=>topo().append(AV));
function aviso(t,rot,fn,rot2,fn2){
  const a=AV;a.innerHTML=`<div class="av"><span>${esc(t)}</span>${rot2?`<button>${esc(rot2)}</button>`:''}${rot?`<button>${esc(rot)}</button>`:''}</div>`;
  const bs=$$('button',a);if(rot)bs.at(-1).onclick=()=>{a.innerHTML='';fn()};if(rot2)bs[0].onclick=()=>{a.innerHTML='';fn2()};
  topo().append(a);
  clearTimeout(avT);avT=setTimeout(()=>a.innerHTML='',rot?6500:4000);
}
const tenta=async f=>{try{return await f()}catch(e){aviso(typeof e==='string'?e:'Algo deu errado: '+(e?.message||e))}};
