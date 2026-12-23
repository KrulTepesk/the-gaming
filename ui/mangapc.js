'use strict';
const $=s=>document.querySelector(s),T=window.__TAURI__,call=(c,a)=>T.core.invoke(c,a),esc=s=>String(s??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';'),n1=x=>Number(x).toLocaleString('pt-BR',{maximumFractionDigits:1});
const M=$('#m');let E={caps:[]},idx=0,n=0,pg=0,cfg={},ger=0,rolando=0;
const url=(i,c=idx)=>T.core.convertFileSrc(`${c}/${i}/${E.item||0}`,'paginas').replaceAll('%2F','/');
/* imagens ja abertas, deste capitulo e do seguinte: virar a pagina nao espera */
let img=new Map(),prox=null;
function pega(i,c=idx){const k=c+'/'+i;let x=img.get(k);if(!x){x=new Image();x.alt=`Página ${i+1}`;x.src=url(i,c);img.set(k,x);if(img.size>40)for(const y of img.keys()){const[a,b]=y.split('/').map(Number);if(a!==idx&&a!==idx+1||a===idx&&Math.abs(b-pg)>8){img.delete(y);if(img.size<=24)break}}}return x}
const paginado=()=>cfg.modo!=='rola',larga=x=>x.naturalWidth>x.naturalHeight*1.05;
/* o comeco do proximo capitulo, assim que faltam 5 paginas */
async function adianta(){if(prox===idx+1||idx+1>=E.caps.length||n-pg>5)return;const p=prox=idx+1;const t=await call('cap_adianta',{idx:p}).catch(()=>0);if(prox===p&&p===idx+1)for(let i=0;i<Math.min(t,3);i++)pega(i,p)}
const guarda=()=>{const k=E.kind==='manga'?'manga':'longo';call('settings').then(s=>{let o={};try{o=JSON.parse(s.leitorpc||'{}')}catch{}o[k]=cfg;call('set_setting',{k:'leitorpc',v:JSON.stringify(o)})}).catch(()=>{})};
const nome=c=>c.num!=null?`Capítulo ${n1(c.num)}${c.visto?' ✓':''}`:c.nome;
let sT;function salva(){clearTimeout(sT);const a={idx,pag:ult()>=n-1?n-1:pg,total:n};sT=setTimeout(()=>call('cap_pagina',a),350)}
const ult=()=>pg+(cfg.modo==='dupla'?par:1)-1;
function conta(){const u=ult();$('#pg').textContent=n?`${u>pg?`${pg+1} e ${u+1}`:pg+1} de ${n}`:'';$('#pro u').style.width=n?(u+1)/n*100+'%':0}
function barra(){
  $('#modo').value=cfg.modo;$('#lado').hidden=!paginado();$('#lado').textContent=cfg.dir?'Direita para esquerda':'Esquerda para direita';$('#auto').hidden=paginado();
  $('#ant').disabled=idx<=0;$('#prox').disabled=idx>=E.caps.length-1;$('#cap').innerHTML=E.caps.map((c,i)=>`<option value="${i}" ${i===idx?'selected':''}>${esc(nome(c))}</option>`).join('');
}
const fim=()=>`<div class="fim"><p>Fim do ${esc(nome(E.caps[idx]).replace(' ✓','').toLowerCase())}</p>${idx<E.caps.length-1?`<button class="b" data-v="1">Próximo: ${esc(nome(E.caps[idx+1]))}</button>`:'<p>Era o último que está no PC.</p>'}</div>`;
function desenha(){
  M.className=paginado()?'pag':'rola';M.style.setProperty('--l',(cfg.larg||760)+'px');M.style.setProperty('--z',cfg.zoom||1);
  if(paginado()){pagina();return}
  M.innerHTML=[...Array(n)].map((_,i)=>`<img data-i="${i}" src="${url(i)}" alt="Página ${i+1}" loading="${Math.abs(i-pg)<3?'eager':'lazy'}">`).join('')+fim();
  M.querySelectorAll('img').forEach(im=>{im.onload=()=>{im.classList.add('ok');if(volta!=null){const a=M.querySelector(`[data-i="${volta}"]`);if(a)M.scrollTop=a.offsetTop-M.offsetTop}}});
  if(pg)volta=pg;else{volta=null;M.scrollTop=0}conta();
}
let volta=null;for(const ev of['wheel','pointerdown','keydown'])addEventListener(ev,()=>volta=null,{passive:true});
let par=1;
/* duas lado a lado: a capa e as paginas largas, que ja sao duas, ficam sozinhas */
async function pagina(){
  if(pg>=n){M.innerHTML=fim();par=1;$('#pg').textContent='';adianta();return}
  const eu=pg,g=ger,c=cfg.modo,l=[pega(pg)];
  if(c==='dupla'&&pg>0&&pg+1<n){const b=pega(pg+1);await Promise.all([l[0],b].map(x=>x.decode().catch(()=>{})));if(eu!==pg||g!==ger||c!==cfg.modo)return;if(!larga(l[0])&&!larga(b))l.push(b)}
  par=l.length;M.replaceChildren(Object.assign(document.createElement('div'),{className:'fol'+(cfg.dir?' dir':'')+(par>1?' dois':'')}));M.firstChild.append(...l);M.scrollTop=0;
  for(let i=1;i<4;i++)if(pg+par-1+i<n)pega(pg+par-1+i);conta();salva();adianta();
}
/* para tras em duas paginas: ve se as duas anteriores formam um par */
async function volta1(){
  if(cfg.modo!=='dupla'||pg<3)return Math.max(0,pg-1);const a=pega(pg-1),b=pega(pg-2);await Promise.all([a,b].map(x=>x.decode().catch(()=>{})));return larga(a)||larga(b)?pg-1:pg-2;
}
async function abre(i,p){
  if(i<0||i>=E.caps.length)return;const g=++ger;idx=i;barra();M.className='';M.innerHTML='<div class="fim"><p>Abrindo…</p></div>';para();
  try{const r=await call('cap_abre',{idx:i});if(g!==ger)return;n=r.n;par=1;prox=null;pg=p??Math.min(r.pos||0,n-1);desenha();barra();M.focus();salva()}
  catch(e){n=0;conta();M.innerHTML=`<div class="fim"><p class="erro">${esc(e)}</p></div>`}
}
const anda=async d=>{if(!paginado())return M.scrollBy({top:d*M.clientHeight*.86,behavior:'smooth'});if(d>0&&pg>=n)return abre(idx+1,0);if(d<0&&pg<=0)return abre(idx-1);const g=ger,p=pg,v=d>0?Math.min(n,pg+(pg>=n?1:par)):await volta1();if(g!==ger||p!==pg)return;pg=v;pagina()};
M.addEventListener('scroll',()=>{if(paginado()||!n||volta!=null)return;const y=M.scrollTop+M.clientHeight*.6+M.offsetTop;let a=pg;for(const im of M.querySelectorAll('img')){if(im.offsetTop<=y)a=+im.dataset.i;else break}if(M.scrollTop+M.clientHeight>=M.scrollHeight-200)a=n-1;if(a!==pg){pg=a;conta();salva();adianta()}});
M.addEventListener('click',e=>{if(e.target.closest('[data-v]'))return abre(idx+1,0);if(!paginado())return;const r=M.getBoundingClientRect(),dir=(e.clientX-r.left)/r.width>.5;anda(dir!==!!cfg.dir?1:-1)});
function para(){cancelAnimationFrame(rolando);rolando=0;$('#auto').setAttribute('aria-pressed',false)}
$('#auto').onclick=()=>{if(rolando)return para();$('#auto').setAttribute('aria-pressed',true);let t=performance.now(),y=M.scrollTop;const f=u=>{y=Math.abs(y-M.scrollTop)>60?M.scrollTop:y;y+=(u-t)/1000*(cfg.vel||70);t=u;M.scrollTop=y;if(M.scrollTop+M.clientHeight>=M.scrollHeight-2)return para();rolando=requestAnimationFrame(f)};rolando=requestAnimationFrame(f)};
$('#ant').onclick=()=>abre(idx-1);$('#prox').onclick=()=>abre(idx+1,0);$('#cap').onchange=e=>abre(+e.target.value);
$('#modo').onchange=e=>{cfg.modo=e.target.value;e.target.blur();pg=Math.min(pg,n-1);guarda();para();barra();desenha()};$('#lado').onclick=()=>{cfg.dir=!cfg.dir;guarda();barra();if(paginado())pagina()};
const tam=d=>{if(paginado())cfg.zoom=Math.max(1,Math.min(3,(cfg.zoom||1)+d*.25));else cfg.larg=Math.max(360,Math.min(1600,(cfg.larg||760)+d*90));guarda();const p=pg;M.style.setProperty('--l',(cfg.larg||760)+'px');M.style.setProperty('--z',cfg.zoom||1);if(!paginado()){const a=M.querySelector(`[data-i="${p}"]`);if(a)M.scrollTop=a.offsetTop-M.offsetTop}};
$('#men').onclick=()=>tam(-1);$('#mai').onclick=()=>tam(1);
const cheia=()=>{if(document.fullscreenElement)document.exitFullscreen();else document.documentElement.requestFullscreen().catch(()=>{})};$('#cheia').onclick=cheia;document.addEventListener('fullscreenchange',()=>document.body.classList.toggle('cheia',!!document.fullscreenElement));
document.addEventListener('keydown',e=>{if(e.ctrlKey||e.altKey||e.target.matches('select')||e.target.matches('button')&&(e.key===' '||e.key==='Enter'))return;const s=paginado()&&cfg.dir?-1:1,K={ArrowRight:()=>paginado()?anda(s):abre(idx+1,0),ArrowLeft:()=>paginado()?anda(-s):abre(idx-1),' ':()=>anda(e.shiftKey?-1:1),PageDown:()=>anda(1),PageUp:()=>anda(-1),f:cheia,'+':()=>tam(1),'-':()=>tam(-1)}[e.key];if(K){e.preventDefault();K()}});
async function comeca(){img.clear();prox=null;E=await call('cap_estado');let o={};try{o=JSON.parse((await call('settings')).leitorpc||'{}')}catch{}cfg=o[E.kind==='manga'?'manga':'longo']||(E.kind==='manga'?{modo:'pag',dir:true}:{modo:'rola'});abre(E.idx||0)}
T.event.listen('abrir',comeca);comeca();
