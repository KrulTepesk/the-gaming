'use strict';
const $=s=>document.querySelector(s),T=window.__TAURI__,call=(c,a)=>T.core.invoke(c,a),esc=s=>String(s??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt(0)+';'),n1=x=>Number(x).toLocaleString('pt-BR',{maximumFractionDigits:1});
const M=$('#m');let E={caps:[]},idx=0,n=0,pg=0,cfg={},ger=0,rolando=0;
const url=i=>T.core.convertFileSrc(`${i}/${ger}`,'paginas').replace('%2F','/');
const guarda=()=>{const k=E.kind==='manga'?'manga':'longo';call('settings').then(s=>{let o={};try{o=JSON.parse(s.leitorpc||'{}')}catch{}o[k]=cfg;call('set_setting',{k:'leitorpc',v:JSON.stringify(o)})}).catch(()=>{})};
const nome=c=>c.num!=null?`Capítulo ${n1(c.num)}${c.visto?' ✓':''}`:c.nome;
let sT;function salva(){clearTimeout(sT);const a={idx,pag:pg,total:n};sT=setTimeout(()=>call('cap_pagina',a),350)}
function conta(){$('#pg').textContent=n?`${pg+1} de ${n}`:'';$('#pro u').style.width=n?(pg+1)/n*100+'%':0}
function barra(){
  $('#modo').textContent=cfg.modo==='pag'?'Uma página por vez':'Rolagem';$('#lado').hidden=cfg.modo!=='pag';$('#lado').textContent=cfg.dir?'Direita para esquerda':'Esquerda para direita';$('#auto').hidden=cfg.modo==='pag';
  $('#ant').disabled=idx<=0;$('#prox').disabled=idx>=E.caps.length-1;$('#cap').innerHTML=E.caps.map((c,i)=>`<option value="${i}" ${i===idx?'selected':''}>${esc(nome(c))}</option>`).join('');
}
const fim=()=>`<div class="fim"><p>Fim do ${esc(nome(E.caps[idx]).replace(' ✓','').toLowerCase())}</p>${idx<E.caps.length-1?`<button class="b" data-v="1">Próximo: ${esc(nome(E.caps[idx+1]))}</button>`:'<p>Era o último que está no PC.</p>'}</div>`;
function desenha(){
  M.className=cfg.modo==='pag'?'pag':'rola';M.style.setProperty('--l',(cfg.larg||760)+'px');M.style.setProperty('--z',cfg.zoom||1);
  if(cfg.modo==='pag'){pagina();return}
  M.innerHTML=[...Array(n)].map((_,i)=>`<img data-i="${i}" src="${url(i)}" alt="Página ${i+1}" loading="${Math.abs(i-pg)<3?'eager':'lazy'}">`).join('')+fim();
  M.querySelectorAll('img').forEach(im=>{im.onload=()=>{im.classList.add('ok');if(volta!=null){const a=M.querySelector(`[data-i="${volta}"]`);if(a)M.scrollTop=a.offsetTop-M.offsetTop}}});
  if(pg)volta=pg;else{volta=null;M.scrollTop=0}conta();
}
let volta=null;for(const ev of['wheel','pointerdown','keydown'])addEventListener(ev,()=>volta=null,{passive:true});
function pagina(){if(pg>=n){M.innerHTML=fim();return}M.innerHTML=`<img src="${url(pg)}" alt="Página ${pg+1}">`;M.scrollTop=0;if(pg+1<n)new Image().src=url(pg+1);conta();salva()}
async function abre(i,p){
  if(i<0||i>=E.caps.length)return;const g=++ger;idx=i;barra();M.className='';M.innerHTML='<div class="fim"><p>Abrindo…</p></div>';para();
  try{const r=await call('cap_abre',{idx:i});if(g!==ger)return;n=r.n;pg=p??Math.min(r.pos||0,n-1);desenha();barra();M.focus();salva()}
  catch(e){n=0;conta();M.innerHTML=`<div class="fim"><p class="erro">${esc(e)}</p></div>`}
}
const anda=d=>{if(cfg.modo!=='pag')return M.scrollBy({top:d*M.clientHeight*.86,behavior:'smooth'});if(d>0&&pg>=n)return abre(idx+1,0);if(d<0&&pg<=0)return abre(idx-1);pg=Math.max(0,Math.min(n,pg+d));pagina()};
M.addEventListener('scroll',()=>{if(cfg.modo==='pag'||!n||volta!=null)return;const y=M.scrollTop+M.clientHeight*.6+M.offsetTop;let a=pg;for(const im of M.querySelectorAll('img')){if(im.offsetTop<=y)a=+im.dataset.i;else break}if(M.scrollTop+M.clientHeight>=M.scrollHeight-200)a=n-1;if(a!==pg){pg=a;conta();salva()}});
M.addEventListener('click',e=>{if(e.target.closest('[data-v]'))return abre(idx+1,0);if(cfg.modo!=='pag')return;const r=M.getBoundingClientRect(),dir=(e.clientX-r.left)/r.width>.5;anda(dir!==!!cfg.dir?1:-1)});
function para(){cancelAnimationFrame(rolando);rolando=0;$('#auto').setAttribute('aria-pressed',false)}
$('#auto').onclick=()=>{if(rolando)return para();$('#auto').setAttribute('aria-pressed',true);let t=performance.now(),y=M.scrollTop;const f=u=>{y=Math.abs(y-M.scrollTop)>60?M.scrollTop:y;y+=(u-t)/1000*(cfg.vel||70);t=u;M.scrollTop=y;if(M.scrollTop+M.clientHeight>=M.scrollHeight-2)return para();rolando=requestAnimationFrame(f)};rolando=requestAnimationFrame(f)};
$('#ant').onclick=()=>abre(idx-1);$('#prox').onclick=()=>abre(idx+1,0);$('#cap').onchange=e=>abre(+e.target.value);
$('#modo').onclick=()=>{cfg.modo=cfg.modo==='pag'?'rola':'pag';pg=Math.min(pg,n-1);guarda();para();barra();desenha()};$('#lado').onclick=()=>{cfg.dir=!cfg.dir;guarda();barra()};
const tam=d=>{if(cfg.modo==='pag')cfg.zoom=Math.max(1,Math.min(3,(cfg.zoom||1)+d*.25));else cfg.larg=Math.max(360,Math.min(1600,(cfg.larg||760)+d*90));guarda();const p=pg;M.style.setProperty('--l',(cfg.larg||760)+'px');M.style.setProperty('--z',cfg.zoom||1);if(cfg.modo!=='pag'){const a=M.querySelector(`[data-i="${p}"]`);if(a)M.scrollTop=a.offsetTop-M.offsetTop}};
$('#men').onclick=()=>tam(-1);$('#mai').onclick=()=>tam(1);
const cheia=()=>{if(document.fullscreenElement)document.exitFullscreen();else document.documentElement.requestFullscreen().catch(()=>{})};$('#cheia').onclick=cheia;document.addEventListener('fullscreenchange',()=>document.body.classList.toggle('cheia',!!document.fullscreenElement));
document.addEventListener('keydown',e=>{if(e.ctrlKey||e.altKey||e.target.matches('select')||e.target.matches('button')&&(e.key===' '||e.key==='Enter'))return;const s=cfg.modo==='pag'&&cfg.dir?-1:1,K={ArrowRight:()=>cfg.modo==='pag'?anda(s):abre(idx+1,0),ArrowLeft:()=>cfg.modo==='pag'?anda(-s):abre(idx-1),' ':()=>anda(e.shiftKey?-1:1),PageDown:()=>anda(1),PageUp:()=>anda(-1),f:cheia,'+':()=>tam(1),'-':()=>tam(-1)}[e.key];if(K){e.preventDefault();K()}});
async function comeca(){E=await call('cap_estado');let o={};try{o=JSON.parse((await call('settings')).leitorpc||'{}')}catch{}cfg=o[E.kind==='manga'?'manga':'longo']||(E.kind==='manga'?{modo:'pag',dir:true}:{modo:'rola'});abre(E.idx||0)}
T.event.listen('abrir',comeca);comeca();
