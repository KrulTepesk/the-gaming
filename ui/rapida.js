'use strict';
let its=[],vis=[],sel=0;
const lp=t=>(t||'').toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g,'');
function filtra(){
  const q=lp($('#q').value.trim()),P={andamento:0,quero:1,pausado:2,completo:3,largado:4};
  const n=i=>{const t=lp(i.title);return t.startsWith(q)?0:t.split(/\s+/).some(w=>w.startsWith(q))?1:2};
  vis=its.filter(i=>q?lp(i.title+' '+(i.alt||'')).includes(q):i.status==='andamento').sort((a,b)=>(q?n(a)-n(b):0)||P[a.status]-P[b.status]||b.updated-a.updated).slice(0,30);
  sel=Math.min(sel,Math.max(0,vis.length-1));pinta();
}
function pinta(){
  $('#l').innerHTML=vis.map((i,n)=>`<li role="option" data-n="${n}" aria-selected="${n===sel}"><span class="im">${i.cover||i.icon?`<img src="${esc(i.cover||i.icon)}" alt="">`:glifo(i.kind)}</span><div><b>${esc(i.title)}</b><span class="mute">${KIND[i.kind]} · ${esc(onde(i))}</span></div><span class="mute">${esc(extra(i))}</span></li>`).join('')||'<li style="cursor:default"><span></span><span class="mute">Nada com esse nome na estante.</span></li>';
  $('[aria-selected=true]')?.scrollIntoView({block:'nearest'});
}
const fecha=()=>call('fecha_rapida');
async function abre(i){
  if(i.kind==='jogo'&&(i.link||i.abre))await call('jogar',{id:i.id});else if(i.local)await call('assistir',{id:i.id,path:null});else if(LER.includes(i.kind)&&/^https?:/i.test(i.link||''))await call('ler',{id:i.id});else if(i.link)await call('open_url',{url:i.link});else await call('abre_ficha',{id:i.id});
  fecha();
}
async function mais(i){const p=proximo(i);if(!p||i.kind==='jogo')return;await call('bump',{id:i.id,...p});its=await call('items');vis=vis.map(x=>its.find(y=>y.id===x.id)).filter(Boolean);pinta();aviso(`${i.title}: ${onde({...i,...p}).toLowerCase()}`)}
document.addEventListener('keydown',e=>{const i=vis[sel];
  if(e.key==='Escape')fecha();
  else if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();sel=(sel+(e.key==='ArrowDown'?1:-1)+vis.length)%(vis.length||1);pinta()}
  else if(e.key==='Enter'&&i)tenta(()=>e.ctrlKey?call('abre_ficha',{id:i.id}).then(fecha):abre(i));
  else if(e.key==='Tab'){e.preventDefault();if(i)tenta(()=>mais(i))}
});
$('#q').addEventListener('input',()=>{sel=0;filtra()});
$('#l').addEventListener('click',e=>{const l=e.target.closest('[data-n]');if(l)tenta(()=>abre(vis[+l.dataset.n]))});
(async()=>{
  const c=await call('settings');document.documentElement.dataset.tema=c.tema==='img'?'':c.tema||'';
  if(c.cores)try{const o=JSON.parse(c.cores);for(const k in o)if(k!=='claro')document.documentElement.style.setProperty('--'+k,o[k])}catch{}
  its=await call('items');filtra();$('#q').focus();
})();
