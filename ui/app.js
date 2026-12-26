'use strict';
let recL=[],dk='';let itens=[],conf={},pag='hoje',tocando=null,syncing=false;
const f={kind:'',st:{},q:'',ord:'recente'},so={t:40,m:'tanto'};let per='semana',ano=new Date().getFullYear(),met='ep';
const ATALHOS=['Ctrl+Alt+G','Ctrl+Shift+Space','Alt+Space','Ctrl+Alt+F',''];
const PAG={hoje:'Hoje',animes:'Animes',series:'Séries',filmes:'Filmes',mangas:'Mangás',jogos:'Jogos',lol:'LoL',descobrir:'Descobrir',clipes:'Clipes',listas:'Listas',musicas:'Músicas',rotina:'Rotina',retro:'Retrospectiva',ajustes:'Ajustes'};
const TEMA={'':'Noite',papel:'Papel',neon:'Neon',lua:'Lua de sangue',mata:'Floresta'};
const hora=()=>+(conf.hora??5),diaS=()=>+(conf.dia??3);
const item=id=>itens.find(x=>x.id===+id);
const loadItens=async()=>{itens=await call('items')};

const abrivel=i=>i.link||i.abre;
function livro(i){
  const b=i.kind==='jogo'?`<button data-a="ir" data-id="${i.id}" aria-label="Jogar ${esc(i.title)}" title="Jogar"><svg viewBox="0 0 16 16"><path d="M3 1l11 7-11 7z"/></svg></button>`
    :proximo(i)?`<button data-a="mais" data-id="${i.id}" aria-label="Mais um em ${esc(i.title)}" title="Marcar mais um">+</button>`:'';
  return`<article class="livro k-${i.kind}"><div class="capabox"><button class="capa" data-a="${i.kind==='jogo'?'pjogo':'ficha'}" data-id="${i.id}" aria-label="${esc(i.title)}">${capa(i)}</button>
  <div class="obi"><div><b class="num">${esc(onde(i))}</b><small>${esc(extra(i))}</small></div>${i.kind==='jogo'&&!abrivel(i)?'':b}</div></div>
  <button class="tit" data-a="${i.kind==='jogo'?'pjogo':'ficha'}" data-id="${i.id}" tabindex="-1">${esc(i.title)}</button></article>`;
}
/* o que esta baixado: o botao abre direto no player ou no leitor */
function livroPc(p){
  const i=item(p.id);if(!i)return'';const t=read(i)?'Cap.':'Ep.',nv=p.chegou>seg()-172800;
  return`<article class="livro k-${i.kind}"><div class="capabox"><button class="capa" data-a="ficha" data-id="${i.id}" aria-label="${esc(i.title)}">${capa(i)}</button><div class="obi"><div><b class="num">${i.kind==='filme'?'Filme':p.num!=null?`${i.kind==='serie'&&p.temp?`T${p.temp} · `:''}${t} ${n1(p.num)}`:'No PC'}</b><small>${nv?'Chegou agora':p.n>1?`${n1(p.n)} no PC`:'No PC'}</small></div><button data-a="tocar" data-id="${i.id}" data-v="${esc(p.path)}" aria-label="${read(i)?'Ler':'Assistir'} ${esc(i.title)}" title="${read(i)?'Ler':'Assistir'}"><svg viewBox="0 0 16 16"><path d="M3 1l11 7-11 7z"/></svg></button></div></div><button class="tit" data-a="ficha" data-id="${i.id}" tabindex="-1">${esc(i.title)}</button></article>`;
}
const chips=(o,v,a)=>`<div class="chips">${Object.entries(o).map(([k,t])=>`<button data-a="${a}" data-v="${k}" aria-pressed="${String(k)===String(v)}">${t}</button>`).join('')}</div>`;

/* ---------- a estante, uma aba por tipo ---------- */
const ABA={animes:['anime'],series:['serie'],filmes:['filme'],mangas:LER,jogos:['jogo']};
const STA={filmes:{andamento:'Vendo',quero:'Para ver',completo:'Vistos'},jogos:{andamento:'Jogando',completo:'Zerados'},animes:{completo:'Completos',pausado:'Pausados'},series:{completo:'Completas',pausado:'Pausadas'},mangas:{andamento:'Lendo',completo:'Completos',pausado:'Pausados'}};
const daAba=a=>itens.filter(i=>ABA[a].includes(i.kind)&&(a!=='mangas'||!f.kind||i.kind===f.kind));
const abaDe=k=>Object.keys(ABA).find(a=>ABA[a].includes(k));
/* ---------- a busca de cada aba: o que ja esta na estante e o que da para adicionar, so do tipo da aba ---------- */
const BQP={animes:'Procurar anime',series:'Procurar série',filmes:'Procurar filme',mangas:'Procurar mangá, manhua ou manhwa',jogos:'Procurar jogo'};
const palavras=t=>semAc(t||'').replace(/[^\p{L}\p{N}]+/gu,' ').trim();
/* quantas letras de diferença entre a palavra e o começo de outra; trocar duas vizinhas conta uma */
function difere(a,b,max){
  let p2=[],p=[...Array(b.length+1).keys()];
  for(let i=1;i<=a.length;i++){const l=[i];for(let j=1;j<=b.length;j++){l[j]=Math.min(p[j]+1,l[j-1]+1,p[j-1]+(a[i-1]!==b[j-1]));if(i>1&&j>1&&a[i-1]===b[j-2]&&a[i-2]===b[j-1])l[j]=Math.min(l[j],p2[j-2]+1)}
    if(Math.min(...l)>max)return 99;p2=p;p=l}
  return Math.min(...p.slice(Math.max(1,a.length-max)));
}
function achaEst(l,q){
  const p=palavras(q),ts=p.split(' ').filter(Boolean),j=p.replace(/ /g,'');if(!j)return[];
  const n=l.map(i=>({i,t:palavras(i.title),x:palavras(i.title+' '+(i.alt||''))})),ord=v=>v.sort((a,b)=>b.t.startsWith(p)-a.t.startsWith(p)||b.x.includes(p)-a.x.includes(p)||b.i.updated-a.i.updated).map(x=>x.i);
  const c=n.filter(({x})=>ts.every(t=>x.includes(t))||j.length>2&&x.replace(/ /g,'').includes(j));
  /* só aceita letra trocada quando nada bateu certinho */
  return ord(c.length?c:n.filter(({x})=>ts.every(t=>x.includes(t)||t.length>3&&x.split(' ').some(w=>difere(t,w,t.length>6?2:1)<=(t.length>6?2:1)))));
}
let bq={k:'',l:null,erro:''},bqT=0,bqPc=null,bqPcT=0;const bqC=new Map();
const bqK=()=>`${pag}|${f.kind}|${palavras(f.q)}`,naEst=x=>itens.find(i=>i.source===x.source&&i.source_id===x.source_id)||(x.kind==='jogo'?limpo(x.title)&&itens.find(i=>i.kind==='jogo'&&limpo(i.title)===limpo(x.title)):x.mal_id&&itens.find(i=>i.kind===x.kind&&i.mal_id===x.mal_id));
/* tudo o que veio de fora, sem o que é de outro tipo */
function bqFora(){
  const ts=pag==='mangas'&&f.kind?[f.kind]:ABA[pag],pc=pag==='jogos'&&bqPc?achaEst(bqPc,f.q):[],v=[...pc,...(bq.k===bqK()&&bq.l||[])].filter(x=>ts.includes(x.kind)),ja=new Set;
  return v.filter(x=>{const c=x.kind==='jogo'?limpo(x.title)||x.source_id:x.source+x.source_id;return!ja.has(c)&&ja.add(c)});
}
function bqV(){
  const fora=bqFora(),est=achaEst(daAba(pag),f.q),fim=bq.k===bqK()&&(bq.l||bq.erro),curto=palavras(f.q).length<2;
  /* o catálogo conhece outros nomes da mesma obra: se ela já é sua, aparece em cima */
  for(const x of fora.slice(0,8)){const i=naEst(x);if(i&&ABA[pag].includes(i.kind)&&!est.includes(i))est.push(i)}
  const nv=fora.filter(x=>!naEst(x)).slice(0,24);
  return`${est.length?`<h2>Na sua estante</h2><div class="estante">${est.map(livro).join('')}</div>`:''}
  <h2 ${est.length?'style="margin-top:34px"':''}>Para adicionar</h2>${nv.length?`<div class="res bqr">${nv.map(x=>`<div class="k-${x.kind}"><div class="capa">${capa(x)}</div><div class="tit">${esc(x.title)}${(x.kind==='serie'||x.source==='imdb')&&x.alt?` (${esc(x.alt)})`:''}</div>${x.loja?`<small class="mute">No seu PC, ${esc(x.loja)}</small>`:''}<button class="bt" data-a="bqadd" data-s="${esc(x.source)}" data-id="${esc(x.source_id)}" aria-label="Adicionar ${esc(x.title)}">Adicionar</button></div>`).join('')}</div>`:''}
  ${bq.erro&&fim?`<p class="erro">${esc(bq.erro)}</p>`:curto?'<p class="mute">Escreva mais uma letra para procurar fora da sua estante.</p>':!fim?`<p class="mute" ${nv.length?'style="margin-top:18px"':''}>Procurando…</p>`:nv.length?'':`<p class="mute">${est.length?'Não achei mais nada com esse nome.':`Não achei nada com esse nome. ${pag==='animes'||pag==='mangas'?'Tente o título em inglês ou japonês (romaji).':'Tente o título original.'}`}</p>`}`;
}
function bqD(){const q=f.q.trim(),g=$('#grade');if(!g)return;
  /* a primeira letra e a última apagada trocam a tela toda; no meio, só os resultados */
  if(!q||$('#bqf')&&!$('#bqf').hidden||pag==='mangas'&&!$('#bqk').firstChild)return render();
  casa(g,Object.assign(document.createElement('div'),{innerHTML:bqV()}))}
function busca(ja){
  clearTimeout(bqT);const k=bqK(),q=f.q.trim(),p=pag;
  if(p==='jogos'&&q&&Date.now()-bqPcT>12e4){bqPcT=Date.now();call('pc_games').then(l=>{bqPc=l;if(pag==='jogos'&&f.q.trim())bqD()}).catch(()=>{})}
  if(palavras(q).length>1&&bq.k!==k){
    if(bqC.has(k))bq={k,l:bqC.get(k),erro:''};
    else bqT=setTimeout(async()=>{let r;try{r={k,l:await call('search',{kind:p==='mangas'?f.kind||'ler':ABA[p][0],q}),erro:''};if(bqC.size>60)bqC.clear();bqC.set(k,r.l)}catch(e){r={k,l:null,erro:String(e)}}
      if(pag===p&&bqK()===k){bq=r;bqD()}},ja?0:450);
  }
  bqD();
}
function aba(a){
  const l=daAba(a),n=k=>l.filter(i=>i.status===k).length,ts=ABA.mangas.filter(k=>itens.some(i=>i.kind===k));
  if(l.length&&(f.st[a]==null||f.st[a]&&!n(f.st[a])))f.st[a]=n('andamento')?'andamento':'';
  const cs=Object.fromEntries([...Object.entries(ST).filter(([k])=>n(k)).map(([k,t])=>[k,`${STA[a][k]||t} <span class="num">${n1(n(k))}</span>`]),['',`Todos <span class="num">${n1(l.length)}</span>`].map((x,i)=>i&&a==='series'?x.replace('Todos','Todas'):x)]);
  const bxb=a==='jogos'?'<button class="bt" data-a="area">Da Área de Trabalho</button>':'<button class="bt" data-a="baixados">Pasta dos baixados</button>',mal=a==='animes'||a==='mangas'?`<button class="bt" data-a="malu">${conf.mal_user?'Atualizar do MyAnimeList':'Trazer do MyAnimeList'}</button>`:'',vz=!itens.some(i=>ABA[a].includes(i.kind));
  const q=f.q.trim(),kd=a==='mangas'&&(ts.length>1||q||f.kind)?`<div class="filtros sf">${chips({'':'Todos',...Object.fromEntries((q||f.kind?ABA.mangas:ts).map(k=>[k,KINDS[k]]))},f.kind,'f-kind')}</div>`:'';
  return`<div class="topo"><h1>${PAG[a]}</h1><div class="linha">${a==='animes'?'<button class="bt" data-a="pag" data-v="temporada">Da temporada</button>':''}${bxb}${mal}<button class="bt p" data-a="add" data-k="${ABA[a][0]}">Adicionar</button></div></div>
  <div class="bq"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M7 2a5 5 0 1 0 0 10A5 5 0 0 0 7 2zM10.7 10.7 14.5 14.5"/></svg><input id="f-q" type="search" autocomplete="off" spellcheck="false" placeholder="${BQP[a]}" aria-label="${BQP[a]}" value="${esc(f.q)}"></div>
  <div id="bqk">${kd}</div>${vz?'':`<div class="filtros sf" id="bqf" ${q?'hidden':''}>${chips(cs,f.st[a],'f-st')}<select id="f-ord" aria-label="Ordem">${Object.entries({recente:'Mexi por último',...(a==='filmes'||a==='jogos'?{}:{novos:'Mais novidades'}),...(a==='jogos'?{}:{resta:'Falta menos'}),...(a==='jogos'?{horas:'Mais horas'}:{}),nota:'Maior nota',nome:'Nome'}).map(([k,t])=>`<option value="${k}" ${f.ord===k?'selected':''}>${t}</option>`).join('')}</select></div>`}<div id="grade">${q?bqV():vz?`<div class="vazio"><h2 style="margin:0">${{animes:'Nenhum anime ainda',series:'Nenhuma série ainda',filmes:'Nenhum filme ainda',mangas:'Nenhum mangá ainda',jogos:'Nenhum jogo ainda'}[a]}</h2><p>${{animes:'Procure pelo nome ali em cima ou traga a sua lista do MyAnimeList.',series:'Procure pelo nome ali em cima. O app avisa quando sair episódio.',filmes:'Procure pelo nome ali em cima, para ver depois ou para guardar os que já viu.',mangas:'Mangás, manhuas e manhwas ficam aqui. Procure pelo nome ali em cima ou traga a sua lista do MyAnimeList.',jogos:'Procure pelo nome ali em cima e o app conta as horas sozinho. Os instalados no PC também aparecem.'}[a]}</p></div>`:grade()}</div>`;
}

/* ---------- pagina de um jogo ---------- */
let jg=null;
const haQ=t=>{if(!t)return'Nunca';const n=Math.floor((new Date().setHours(0,0,0,0)-new Date(t*1000).setHours(0,0,0,0))/864e5+.5);return n<=0?'Hoje':n===1?'Ontem':n<30?`Há ${n} dias`:new Date(t*1000).toLocaleDateString('pt-BR',{day:'numeric',month:'long',year:'numeric'})};
function semanas(l){/* horas por semana, das ultimas 12, comecando na segunda */
  const d=new Date();d.setHours(0,0,0,0);d.setDate(d.getDate()-(d.getDay()+6)%7);
  return[...Array(12)].map((_,k)=>{const a=new Date(d);a.setDate(a.getDate()-(11-k)*7);const b=new Date(a);b.setDate(b.getDate()+7);return{a,s:l.filter(x=>x.ts*1000>=a&&x.ts*1000<b).reduce((t,x)=>t+x.seconds,0)}});
}
async function pjogo(){
  const i=item(jg);if(!i||i.kind!=='jogo'){pag='jogos';navega();return aba('jogos')}
  const[d,tk,c,mt_]=await Promise.all([call('jogo_dados',{id:i.id}),call('tasks'),call('clipes').catch(()=>null),call('metas')]),li=mt_.find(m=>m.item===i.id&&m.tipo==='limite'&&m.periodo==='dia');if(c)cl=c;
  const sm=semanas(d.sessoes),mx=Math.max(3600,...sm.map(x=>x.s)),jt=JSON.parse(i.junto||'[]'),mt=tk.filter(t=>t.item===i.id),cs_=cl.clipes.map((x,n)=>[x,n]).filter(x=>x[0].jogo===i.title),ss=d.sessoes[0];
  return`<p><button class="lk" data-a="pag" data-v="jogos">Jogos</button></p>
  <div class="pj k-jogo"><div class="capa">${capa(i)}</div><div><h1>${esc(i.title)}</h1><p class="mute" style="margin-top:6px">${[STA.jogos[i.status]||ST[i.status],i.score!=null?`Nota ${n1(i.score)}`:'',genres(i).slice(0,3).map(gen).join(', ')].filter(Boolean).map(esc).join(' · ')}</p>
    <div class="linha" style="margin-top:16px">${abrivel(i)?`<button class="bt p" data-a="ir" data-id="${i.id}">${irPara(i)}</button>`:`<button class="bt p" data-a="area" data-id="${i.id}">Escolher como abrir</button>`}<button class="bt" data-a="ficha" data-id="${i.id}">Editar</button></div>
    <div class="grandes"><div><b>${i.played>=60?dur(i.played):'0 h'}</b><span>no total</span></div><div><b>${dur(sm[11].s)}</b><span>nesta semana</span></div><div><b>${haQ(d.vezes.ultima)}</b><span>${ss?`última vez, por ${dur(ss.seconds)}`:'última vez'}</span></div></div></div></div>
  ${d.sessoes.length?`<h2>Horas por semana</h2><div class="barras">${sm.map((x,n)=>`<div title="Semana de ${x.a.toLocaleDateString('pt-BR',{day:'numeric',month:'long'})}: ${dur(x.s)}">${x.s>=60?`<span class="num">${dur(x.s)}</span>`:''}<i style="height:${x.s/mx*76}%;${x.s?'':'opacity:.25'}"></i>${n===11?'Agora':x.a.toLocaleDateString('pt-BR',{day:'2-digit',month:'2-digit'})}</div>`).join('')}</div>`:`<h2>Horas por semana</h2><p class="mute">${i.exe||i.source==='steam'?'Ainda não tem sessão registrada. Jogue com o Tsuzuku aberto, mesmo que na bandeja.':'Para contar as horas, abra o jogo e escolha o programa dele em Editar.'}</p>`}
  ${cs_.length?`<div class="topo" style="align-items:center;margin-top:36px"><h2 style="margin:0">Clipes</h2><button class="lk" data-a="verclipes" data-v="${esc(i.title)}">${cs_.length>4?`Ver os ${n1(cs_.length)}`:'Abrir em Clipes'}</button></div><div class="clips um" style="margin-top:14px">${cs_.slice(0,4).map(x=>clip(...x)).join('')}</div>`:''}
  <div class="duas pjd"><section><h2>Rotina</h2>${mt.map(tarefa).join('')||'<p class="mute">Diárias e semanais deste jogo aparecem aqui e em Rotina.</p>'}
    <form id="ntj" class="linha" style="margin-top:12px"><input name="n" required maxlength="80" placeholder="Nova tarefa" aria-label="Nova tarefa" style="flex:1;min-width:150px"><select name="p" aria-label="Repetição" style="width:auto"><option value="dia">Todo dia</option><option value="semana">Toda semana</option></select><button class="bt">Criar</button></form>
    <h2>Limite por dia</h2><form id="flim" class="linha"><select name="h" aria-label="Horas por dia" style="width:auto">${[0,.5,1,1.5,2,3,4,5,6,8].concat(li&&![0,.5,1,1.5,2,3,4,5,6,8].includes(li.valor)?[li.valor]:[]).map(h=>`<option value="${h}" ${(li?.valor||0)===h?'selected':''}>${h?dur(h*3600):'Sem limite'}</option>`).join('')}</select><button class="bt">Salvar</button></form>${li?`<div class="meta ${li.feito>=li.valor?'passou':''}" style="margin-top:10px"><span class="mute">Hoje: ${dur(li.feito*3600)} de ${dur(li.valor*3600)}</span><i><u style="width:${Math.min(100,li.feito/li.valor*100)}%"></u></i></div>`:''}
    ${i.notes?`<h2>Anotações</h2><p style="white-space:pre-wrap;overflow-wrap:anywhere">${esc(i.notes)}</p>`:''}</section>
  <section><h2>Abre junto</h2><p class="mute">${jt.length?'Quando o jogo abre, o app abre também:':'Escolha programas para abrir com o jogo, como o Discord ou o Spotify.'}</p>
    ${jt.length?`<div class="arl jt">${jt.map((x,n)=>`<div><span class="im">${x.icone?`<img src="${esc(x.icone)}" alt="">`:`<span class="semimg">${glifo(x.path==='spotify:'?'musica':'jogo')}</span>`}</span><b>${esc(x.nome)}</b><button class="lk" data-a="jttira" data-n="${n}">Tirar</button></div>`).join('')}</div>`:''}<p style="margin-top:12px"><button class="bt" data-a="jtmais">Adicionar programa</button></p>
    ${d.musicas.length?`<h2>O que tocou jogando</h2><div class="lista">${d.musicas.map((x,n)=>`<div class="li"><span class="pos num">${n+1}</span>${mini(x,'musica',edT(x))}<div><b>${esc(x.title)}</b><span class="mute">${esc(x.artist)}</span></div><span class="num mute">${n1(x.plays)}×</span></div>`).join('')}</div>`:''}</section></div>`;
}
const tarefa=t=>{const ok=t.done*1000>=+periodo(t.period,hora(),diaS());return`<div class="tarefa ${ok?'feita':''}"><label><input type="checkbox" data-t="${t.id}" ${ok?'checked':''}><span>${esc(t.name)}</span></label><span class="mute">${t.period==='dia'?'Diária':'Semanal'}</span><button class="lk" data-a="deltask" data-id="${t.id}">Apagar</button></div>`};
/* programas que abrem junto */
let pgL=[];const icP=new Map();
async function jtJan(){
  const i=item(jg);abre(`${cab('Abrir junto')}<p class="mute">Quando você clicar em Jogar, ${esc(i.title)} abre com o que você escolher. O que já estiver aberto fica como está.</p><input id="pgq" type="search" placeholder="Procurar programa" aria-label="Procurar programa" style="margin-top:14px;width:100%"><div id="pgl"><p class="mute" style="margin-top:18px">Procurando os programas…</p></div><p style="margin-top:18px"><button class="lk" data-a="jtarq">Não está aqui? Escolha o arquivo do programa</button></p>`);
  pgL=await call('programas');$('#pgq')?.focus();pgD();
}
function pgD(){
  const e=$('#pgl');if(!e)return;const q=semAc($('#pgq').value.trim()),ja=JSON.parse(item(jg).junto||'[]').map(x=>x.nome),pr=['Discord','Spotify','OBS Studio'];
  const l=pgL.filter(x=>x.nome!==item(jg).title&&semAc(x.nome).includes(q)).sort((a,b)=>q?0:pr.includes(b.nome)-pr.includes(a.nome)).slice(0,40);
  e.innerHTML=l.length?`<div class="arl">${l.map(x=>`<div><span class="im" data-ic="${esc(x.path)}">${icP.get(x.path)?`<img src="${icP.get(x.path)}" alt="">`:`<span class="semimg">${glifo(x.path==='spotify:'?'musica':'jogo')}</span>`}</span><b title="${esc(x.nome)}">${esc(x.nome)}</b>${ja.includes(x.nome)?'<button class="bt" disabled>Já abre junto</button>':`<button class="bt" data-a="jtpoe" data-v="${esc(x.path)}">Adicionar</button>`}</div>`).join('')}</div>`:'<p style="margin-top:18px">Nenhum programa com esse nome.</p>';
  pgIc();
}
let pgV=0;
async function pgIc(){const v=++pgV;for(const e of $$('#pgl [data-ic]')){if(v!==pgV)return;const p=e.dataset.ic;if(icP.has(p))continue;const u=await call('icone',{path:p}).catch(()=>null);icP.set(p,u);if(u&&e.isConnected)e.innerHTML=`<img src="${u}" alt="">`}}

/* ---------- continuacoes e temporada ---------- */
let coL=[],coN=6;
const estreia=x=>{if(x.estado==='RELEASING')return'Está saindo agora';if(x.estado==='FINISHED')return x.quando?`Saiu em ${new Date(x.quando*1000).getFullYear()}`:'Já saiu';if(!x.quando||!x.dia)return'Anunciado, sem data';const d=new Date(x.quando*1000),a=d.getFullYear()!==new Date().getFullYear();
  return x.dia===3?`Estreia em ${d.toLocaleDateString('pt-BR',{day:'numeric',month:'long',...(a?{year:'numeric'}:{})})}`:x.dia===2?`Estreia em ${d.toLocaleDateString('pt-BR',{month:'long',...(a?{year:'numeric'}:{})})}`:`Estreia em ${d.getFullYear()}`};
const conti=x=>`<div class="k-${x.kind}"><div class="capa">${capa(x)}</div><div class="tit">${esc(x.title)}</div><small class="mute">${x.volta?`<b>Temporada ${x.temp}</b>. ${estreia(x)}`:`${estreia(x)}. Continua ${esc(x.de.length>40?x.de.slice(0,38).trim()+'…':x.de)}`}</small><div class="linha" style="flex-wrap:nowrap"><button class="bt" data-a="copega" data-id="${x.source_id}">${x.volta?'Voltar a ver':'Adicionar'}</button><button class="bt" style="width:auto;padding:4px 10px" data-a="cono" data-id="${x.source_id}" aria-label="Não quero ${esc(x.title)}" title="Não quero">×</button></div></div>`;
const EST=['WINTER','SPRING','SUMMER','FALL'],ESTN=['janeiro','abril','julho','outubro'];let teL=[],te={d:0,ord:'pop',tipo:''};
const temQ=d=>{const h=new Date(),n=h.getFullYear()*4+Math.floor(h.getMonth()/3)+d;return{ano:Math.floor(n/4),e:n%4}};
const temN=d=>{const q=temQ(d);return`${cap(ESTN[q.e])} de ${q.ano}`};
const TIPOS={'':'Todos',TV:'Séries',MOVIE:'Filmes',novo:'Sem os que continuam'};
function temG(){
  const visto=x=>itens.find(i=>i.source==='anilist'&&x.antes.includes(i.source_id)),l=teL.filter(x=>!te.tipo||(te.tipo==='TV'?['TV','TV_SHORT','ONA'].includes(x.formato):te.tipo==='novo'?!x.antes.length:x.formato===te.tipo));
  const card=x=>{const t=igual(x),v=visto(x),n=x.prox?.at;return`<div class="k-${x.kind}"><div class="capa">${capa(x)}${x.nota?`<span class="nt num">${n1(x.nota/10)}</span>`:''}</div><div class="tit">${esc(x.title)}</div><small class="mute">${n?`Ep. ${n1(x.prox.num)} ${quando(n)}`:estreia(x)}${v?`. <b>Continua ${esc(v.title.length>30?v.title.slice(0,28).trim()+'…':v.title)}</b>`:''}</small>${t?`<button class="bt" data-a="ficha" data-id="${t.id}">Na estante</button>`:`<button class="bt" data-a="tepega" data-id="${x.source_id}">Adicionar</button>`}</div>`};
  if(!l.length)return'<p class="mute">Nenhum anime com esse filtro.</p>';
  if(te.ord==='dia'){
    const g=new Map(),h=new Date();h.setHours(0,0,0,0);for(let k=0;k<7;k++){const d=new Date(h);d.setDate(d.getDate()+k);g.set(d.getDay(),[k===0?'Hoje':k===1?'Amanhã':cap(d.toLocaleDateString('pt-BR',{weekday:'long'})),[]])}
    const sem=[];for(const x of l)x.prox?.at?g.get(new Date(x.prox.at*1000).getDay())[1].push(x):sem.push(x);
    return[...g.values()].filter(x=>x[1].length).map(([t,v])=>`<h2>${t}</h2><div class="res">${v.sort((a,b)=>(new Date(a.prox.at*1000).getHours()*60+new Date(a.prox.at*1000).getMinutes())-(new Date(b.prox.at*1000).getHours()*60+new Date(b.prox.at*1000).getMinutes())).map(card).join('')}</div>`).join('')+(sem.length?`<h2>Sem dia certo</h2><div class="res">${sem.map(card).join('')}</div>`:'');
  }
  return`<div class="res">${(te.ord==='nota'?[...l].sort((a,b)=>(b.nota||0)-(a.nota||0)):l).slice(0,te.n||60).map(card).join('')}</div>${l.length>(te.n||60)?'<p style="margin-top:22px"><button class="bt" data-a="temais">Mostrar mais</button></p>':''}`;
}
async function temporada(){
  const q=temQ(te.d);let er='';try{teL=await call('animes_da_temporada',{ano:q.ano,estacao:EST[q.e]})}catch(e){er=String(e);teL=[]}
  return`<p><button class="lk" data-a="pag" data-v="animes">Animes</button></p><div class="topo" style="margin-top:10px"><h1>Animes da temporada</h1>${chips({m1:temN(-1),p0:temN(0),p1:temN(1)},te.d<0?'m1':te.d?'p1':'p0','ted')}</div>
  ${er?`<p class="erro" style="margin-top:20px">${esc(er)}</p><p style="margin-top:12px"><button class="bt" data-a="pag" data-v="temporada">Tentar de novo</button></p>`:`<div class="filtros">${chips(TIPOS,te.tipo,'tet')}<select id="teo" aria-label="Ordem">${Object.entries({pop:'Mais populares',dia:'Por dia da semana',nota:'Maior nota'}).map(([k,t])=>`<option value="${k}" ${te.ord===k?'selected':''}>${t}</option>`).join('')}</select></div><div id="teg">${temG()}</div>`}`;
}
/* ---------- extensao do navegador ---------- */
let exE=null,exQ='',exV=null,exD=null;
const NOSITE=s=>`${['Prime Video','Disney+'].includes(s)?'no':'na'} ${esc(s)}`;
const exNome=x=>`<b>${esc(x.nome)}</b>${x.temp>1&&x.site==='Crunchyroll'?` (temporada ${x.temp})`:''}`;
async function extJan(){exE=await call('ext_ver');exD_()}
function exD_(){
  const e=exE,ok=e.on&&e.vista>0;
  abre(`${cab('Extensão do navegador')}<div id="exj">${ok?`<p class="feito" style="margin-top:0"><b>A extensão está ligada.</b> ${haQ(e.vista)==='Hoje'?'Ela falou com o app hoje.':`Última vez: ${haQ(e.vista).toLowerCase()}.`} Abra um episódio, e no fim a pergunta aparece em cima do vídeo.</p>`
    :`<p>Funciona no Chrome, Edge, Brave e Opera. São uns 2 minutos, uma vez só.</p><ol class="passos">
    <li>Abra uma aba e vá em <code>chrome://extensions</code> <button class="lk" data-a="copia" data-v="chrome://extensions">Copiar</button>. No Edge é <code>edge://extensions</code>.</li>
    <li>Ligue o <b>Modo do desenvolvedor</b>, no canto da página.</li>
    <li>Clique em <b>Carregar sem compactação</b>. O nome muda um pouco de um navegador para o outro.</li>
    <li>Na janela que abrir, cole este endereço, aperte Enter e confirme a pasta:<br><code>${esc(e.pasta)}</code> <button class="lk" data-a="copia" data-v="${esc(e.pasta)}">Copiar</button></li></ol>
    <p id="exs" class="mute">Esperando a extensão. Quando ela ligar, esta tela muda sozinha.</p>`}
  ${e.falta.length?`<h2 style="margin-top:26px">Não achei na sua estante</h2><p class="mute" style="margin-bottom:6px">O nome no site é diferente, ou você ainda não adicionou. Escolha uma vez, e o app lembra.</p>${e.falta.map((x,n)=>`<div class="bxs"><div>${exNome(x)}<small class="mute">${esc(x.site)}</small></div><button class="bt p" data-a="exadd" data-n="${n}">Adicionar à estante</button><button class="bt" data-a="exliga" data-n="${n}">É outra da estante</button><button class="lk" data-a="exnao" data-n="${n}">Ignorar</button></div>`).join('')}`:''}
  <p class="mute" style="margin-top:22px;font-size:14px">A extensão lê só o nome, o episódio e o tempo do vídeo nesses cinco sites, e conta só para o Tsuzuku deste PC. Ela não vê as suas senhas.</p><p style="margin-top:12px"><button class="lk" data-a="extoff">Desligar</button></p></div>`);
}
/* escolher na estante a obra com outro nome */
function exLigaJ(x){exV=x;exQ='';abre(`${cab('Qual é a obra?')}<p>${exNome(x)}, ${NOSITE(x.site)}, é qual destas?</p><input id="exq" type="search" placeholder="Procurar na estante" aria-label="Procurar na estante" style="width:100%;margin-top:14px"><div id="exr"></div>`);exR();$('#exq').focus()}
function exR(){const e=$('#exr');if(!e)return;const q=semAc(exQ.trim()),v=itens.filter(i=>['anime','serie','filme'].includes(i.kind)&&(!q||semAc(i.title+' '+(i.alt||'')).includes(q))).slice(0,40);
  e.innerHTML=v.length?`<div class="arl">${v.map(i=>`<div class="k-${i.kind}"><span class="im">${i.cover?`<img src="${esc(i.cover)}" alt="">`:`<span class="semimg">${glifo(i.kind)}</span>`}</span><b title="${esc(i.title)}">${esc(i.title)}</b><button class="bt" data-a="exesta" data-id="${i.id}">É esta</button></div>`).join('')}</div>`:'<p style="margin-top:18px">Nada na estante com esse nome.</p>'}
/* ---------- ajustes: um assunto por vez, ou a busca em todos ---------- */
let ajS='aparencia',ajQ='';
function ajF(){
  const q=semAc(ajQ.trim());let n=0;if(!$('#ajc'))return;$('#ajc').hidden=!!q;
  for(const s of $$('[data-aj]')){let tem=0;for(const o of s.children){if(o.tagName==='H2'){o.hidden=!q;continue}const ok=!q||o.classList.contains('op')&&semAc(o.textContent+' '+s.children[0].textContent).includes(q);o.hidden=!ok;tem+=ok}s.hidden=q?!tem:s.dataset.aj!==ajS;n+=!s.hidden}
  $('#ajn').hidden=n>0;
}
/* ---------- minhas listas ---------- */
let lsL=[],lsI=null;
const colagem=l=>{const c=l.map(item).filter(Boolean).slice(0,4);return`<span class="colag">${[0,1,2,3].map(n=>c[n]?`<span class="k-${c[n].kind}">${c[n].cover?`<img src="${esc(c[n].cover)}" alt="" loading="lazy">`:glifo(c[n].kind)}</span>`:'<span></span>').join('')}</span>`};
async function listas_(){
  lsL=await call('listas');const l=lsL.find(x=>x.id===lsI);
  if(!l){lsI=null;return`<div class="topo"><h1>Listas</h1><form id="nls" class="linha"><input name="n" required maxlength="60" placeholder="Nome da lista nova" aria-label="Nome da lista nova" style="width:230px"><button class="bt p">Criar lista</button></form></div>
    ${lsL.length?`<div class="lss">${lsL.map(x=>`<button data-a="lsabre" data-id="${x.id}">${colagem(x.itens)}<b>${esc(x.nome)}</b><small class="mute">${x.itens.length?pl(x.itens.length,'obra','obras'):'Vazia'}</small></button>`).join('')}</div>`:'<div class="vazio" style="margin-top:26px"><h2 style="margin:0">Monte as suas listas</h2><p>Junte o que quiser: “para ver no fim de semana”, “os melhores que já vi”, “jogos para zerar”. Vale misturar anime, série, filme, mangá e jogo.</p></div>'}`}
  const it=l.itens.map(item).filter(Boolean);
  return`<p><button class="lk" data-a="lsabre">Listas</button></p><div class="topo" style="margin-top:10px"><h1>${esc(l.nome)}</h1><div class="linha"><button class="bt" data-a="lsnome">Mudar o nome</button><button class="bt" data-a="lsdel">Apagar a lista</button><button class="bt p" data-a="lsmais">Colocar obras</button></div></div>
  ${it.length?`<div class="estante lse" style="margin-top:26px">${it.map(i=>livro(i).replace('</article>',`<button class="lk lsx" data-a="lstira" data-id="${i.id}">Tirar da lista</button></article>`)).join('')}</div>`:'<p class="mute" style="margin-top:22px">Ainda não tem nada aqui. Clique em Colocar obras, ou abra a ficha de qualquer obra.</p>'}`;
}
let lsQ='';
function lsJan(){abre(`${cab('Colocar obras')}<input id="lsq" type="search" placeholder="Procurar na estante" aria-label="Procurar na estante" style="width:100%"><div id="lsr"></div>`);lsQ='';lsD();$('#lsq').focus()}
function lsD(){
  const e=$('#lsr'),l=lsL.find(x=>x.id===lsI);if(!e||!l)return;const q=semAc(lsQ.trim()),v=itens.filter(i=>!q||semAc(i.title+' '+(i.alt||'')).includes(q)).slice(0,40);
  e.innerHTML=v.length?`<div class="arl">${v.map(i=>`<div class="k-${i.kind}"><span class="im">${i.cover||i.icon?`<img src="${esc(i.cover||i.icon)}" alt="">`:`<span class="semimg">${glifo(i.kind)}</span>`}</span><b title="${esc(i.title)}">${esc(i.title)}</b><button class="bt" data-a="lspoe" data-id="${i.id}" aria-pressed="${l.itens.includes(i.id)}">${l.itens.includes(i.id)?'Está na lista':'Colocar'}</button></div>`).join('')}</div>`:'<p style="margin-top:18px">Nada na estante com esse nome.</p>';
}
/* ---------- historico ---------- */
async function historico_(){
  const h=await call('historico'),g=new Map();
  for(const x of h){const d=haQ(x.ts);if(!g.has(d))g.set(d,[]);g.get(d).push(x)}
  const em=(x,v)=>onde({...(item(x.item)||x),...v,played:0});
  return`<p><button class="lk" data-a="pag" data-v="hoje">Hoje</button></p><div class="topo" style="margin-top:10px"><h1>Histórico</h1></div>
  ${h.length?`<p class="mute" style="margin-top:10px">Marcou errado? Volte a obra para como estava. As marcas dela feitas depois saem junto.</p>${[...g].map(([d,l])=>`<h2>${d}</h2><div class="lista">${l.map(x=>`<div class="li hi"><span class="mute num">${new Date(x.ts*1000).toLocaleTimeString('pt-BR',{hour:'2-digit',minute:'2-digit'})}</span>${mini(x,x.kind)}<div><b>${esc(x.title)}</b><span class="mute">${esc(em(x,x.antes))} → ${esc(em(x,x.depois))}</span></div><button class="bt" data-a="volta" data-id="${x.item}" data-ev="${x.id}">Voltar para ${esc(em(x,x.antes))}</button></div>`).join('')}</div>`).join('')}`
  :'<p class="mute" style="margin-top:14px">As marcas que você fizer a partir de agora aparecem aqui, com um botão para voltar atrás.</p>'}`;
}
const V={
jogo:pjogo,temporada,listas:listas_,historico:historico_,
async hoje(){
  const d0=new Date();d0.setHours(0,0,0,0);const dias=[...Array(8)].map((_,n)=>{const d=new Date(d0);d.setDate(d.getDate()+n);return d});
  const [ag,tk,of,pr,cf_]=await Promise.all([call('agenda',{from:dias[0]/1000,to:dias[7]/1000}),call('tasks'),call('ofertas'),call('prontos'),call('settings')]),ss=JSON.parse(cf_.sessao||'null'),gr=of.filter(o=>o.tipo==='gratis');
  const and=itens.filter(i=>i.status==='andamento').sort((a,b)=>(faltam(b)>0)-(faltam(a)>0)||b.updated-a.updated).slice(0,14);
  const pend=tk.filter(t=>t.done*1000<+periodo(t.period,hora(),diaS()));
  const data=cap(d0.toLocaleDateString('pt-BR',{weekday:'long',day:'numeric',month:'long'}));
  if(!itens.length)return`<h1>${data}</h1><div class="vazio" style="margin-top:28px"><h2 style="margin:0">Sua estante está vazia</h2>
    <p>Adicione o que você está vendo, lendo e jogando. O Tsuzuku guarda onde você parou e avisa quando sai coisa nova.</p>
    <div class="linha"><button class="bt p" data-a="add">Adicionar o primeiro</button><button class="bt" data-a="malu">Trazer minha lista do MyAnimeList</button></div></div>${semana(dias,ag)}`;
  return`<div class="topo"><h1>${data}</h1><button class="bt p" data-a="add">Adicionar</button></div>
  ${pend.length?`<p style="margin-top:10px"><button class="lk" data-a="pag" data-v="rotina">${pl(pend.length,'tarefa da rotina pendente','tarefas da rotina pendentes')}</button></p>`:''}
  ${gr.length?`<p style="margin-top:${pend.length?4:10}px"><button class="lk" data-a="pag" data-v="descobrir">${esc(gr[0].title)} de graça na Epic Games, até ${quando(gr[0].fim)}</button></p>`:''}
  ${ss?.clipes&&ss.fim>seg()-43200?`<p style="margin-top:${pend.length||gr.length?4:10}px"><button class="lk" data-a="sessao">${pl(ss.clipes,'clipe novo','clipes novos')} de ${esc(ss.titulo)}, da última sessão</button></p>`:''}
  ${pr.length?`<h2>Baixado para ver</h2><div class="fila">${pr.map(livroPc).join('')}</div>`:''}
  <div class="topo" style="align-items:center;margin-top:36px"><h2 style="margin:0">Continuar</h2><button class="lk" data-a="pag" data-v="historico">Histórico</button></div>${and.length?`<div class="fila" style="margin-top:14px">${and.map(livro).join('')}</div>`:'<p class="mute">Nada em andamento. Abra algo da estante e marque o primeiro episódio ou capítulo.</p>'}
  ${semana(dias,ag)}
  <section class="sorteio"><div><h2>O que eu faço agora?</h2>${chips({20:'20 min',40:'40 min',60:'1 hora',120:'2 horas ou mais'},so.t,'so-t')}
    ${chips({leve:'Algo leve',acao:'Ação',historia:'História boa',tanto:'Tanto faz'},so.m,'so-m')}
    <button class="bt p" data-a="sortear" style="margin-top:8px">Escolher por mim</button></div><div id="esc"><p class="mute">Escolho só da sua estante, no tempo que você tem.</p></div></section>`;
},
...Object.fromEntries(Object.keys(ABA).map(a=>[a,()=>aba(a)])),
async descobrir(){
  const [of,rc,ct]=await Promise.all([call('ofertas'),call('recs',{novo:false}).catch(e=>({erro:e})),call('continuacoes')]);coL=ct;recL=Array.isArray(rc)?rc:[];
  const g=of.filter(o=>o.tipo==='gratis'),p=of.filter(o=>o.tipo==='promo');
  const oc=o=>`<div class="k-jogo"><button class="capa" data-a="url" data-v="${esc(o.url)}" aria-label="${esc(o.title)}">${capa({kind:'jogo',title:o.title,cover:o.img})}</button><div class="tit">${esc(o.title)}</div><small class="mute">${o.fim?'Até '+quando(o.fim):esc(o.texto)}</small></div>`;
  const vis=recL.filter(x=>!itens.some(i=>i.source===x.source&&i.source_id===x.source_id)&&(!dk||(dk==='ler')===read(x)));
  return`<div class="topo"><h1>Descobrir</h1><button class="bt" data-a="pag" data-v="temporada">Animes da temporada</button></div>
  ${ct.length?`<h2>Continuações do que você viu</h2><div class="res" id="cos">${ct.slice(0,coN).map(conti).join('')}</div>${ct.length>coN?`<p style="margin-top:18px"><button class="lk" data-a="comais">Ver as ${n1(ct.length)}</button></p>`:''}`:''}
  ${g.length?`<h2>De graça na Epic Games</h2><div class="res">${g.map(oc).join('')}</div>`:''}
  ${p.length?`<h2>Da sua fila, em promoção</h2><div class="res">${p.map(oc).join('')}</div>`:''}
  <div class="topo" style="align-items:center;margin-top:36px"><h2 style="margin:0">Para você</h2>${recL.length?chips({'':'Tudo',ver:'Para ver',ler:'Para ler'},dk,'dk'):''}</div>
  ${rc.erro?`<p class="erro">${esc(rc.erro)}</p>`:vis.length?`<div class="res">${vis.slice(0,24).map(x=>`<div class="k-${x.kind}"><div class="capa">${capa(x)}</div><div class="tit">${esc(x.title)}</div><small class="mute">Porque você curtiu ${esc(x.por.length>40?x.por.slice(0,38).trim()+'…':x.por)}</small><div class="linha" style="flex-wrap:nowrap"><button class="bt" data-a="recpega" data-id="${x.source_id}">Adicionar</button><button class="bt" style="width:auto;padding:4px 10px" data-a="recno" data-id="${x.source_id}" aria-label="Não quero ${esc(x.title)}" title="Não quero">×</button></div></div>`).join('')}</div><p style="margin-top:20px"><button class="lk" data-a="recnovo">Procurar de novo</button></p>`
  :`<p class="mute" style="margin-top:14px">${recL.length?'Nada desse tipo agora.':'Dê nota 7 ou mais aos animes e mangás que você gostou. As sugestões saem deles.'}</p>`}`;
},
async clipes(){
  [cl,gr]=await Promise.all([call('clipes'),call('grava_estado')]);const tot=cl.clipes.length,ntv=cl.clipes.filter(c=>c.tipo==='talvez'&&(!cj||c.jogo===cj)).length;if(cf==='talvez'&&!ntv)cf='';
  if(cj&&!cl.clipes.some(c=>c.jogo===cj))cj='';if(cs&&!cl.clipes.some(noDia))cs=null;for(const p of esco)if(!cl.clipes.some(c=>c.path===p))esco.delete(p);
  if(!tot)return`<div class="topo"><h1>Clipes</h1><div class="linha"><button class="bt" data-a="pastas">Pastas</button><button class="bt" data-a="abrevideo">Abrir um vídeo</button></div></div><div id="grv">${gravF()}</div><div class="vazio" style="margin-top:26px"><h2 style="margin:0">Nenhum clipe por enquanto</h2><p>${cl.fontes.some(x=>x.existe)?'As pastas estão ligadas, mas ainda não têm vídeos. Confira se são as certas.':'Diga onde o NVIDIA App e o Discord salvam os seus clipes.'}</p><button class="bt p" data-a="pastas">Escolher as pastas</button></div>`;
  const fs=cl.fontes.filter(x=>cl.clipes.some(c=>c.fonte===x.id)),nf=cl.clipes.filter(c=>c.fav&&(!cj||c.jogo===cj)).length;if(cf==='fav'&&!nf)cf='';
  const fc=chips({'':'Todos',...(nf?{fav:`Favoritos <span class="num">${n1(nf)}</span>`}:{}),...(ntv?{talvez:`Talvez <span class="num">${n1(ntv)}</span>`}:{}),...(fs.length>1?Object.fromEntries(fs.map(x=>[x.id,esc(x.nome)])):{})},cf,'cf');
  return`${cj||cs?`<p><button class="lk" data-a="cj" data-v="">Todos os jogos</button></p>`:''}<div class="topo" ${cj||cs?'style="margin-top:10px"':''}><h1>${cs?`Última sessão`:cj?esc(cj):'Clipes'}</h1><div class="linha"><button class="bt" data-a="escolher" aria-pressed="${escm}">Escolher vários</button><button class="bt" data-a="espaco">Liberar espaço</button><button class="bt" data-a="pastas">Pastas</button><button class="bt" data-a="abrevideo">Abrir um vídeo</button></div></div>
  ${cj||cs?'':`<div id="grv">${gravF()}</div>`}${cs?`<div class="filtros"><span>Você jogou ${esc(cs.titulo)} por ${dur(cs.seg)}.</span></div>`:`<div class="filtros">${fc}<input id="c-q" type="search" placeholder="Procurar clipe" aria-label="Procurar clipe pelo nome, jogo ou dia" value="${esc(cq)}">${cj?'<button class="lk" data-a="cjnome">Mudar o nome da sessão</button>':''}</div>`}
  <div id="cg">${clipsG()}</div><div id="barra"></div>`;
},
async musicas(){
  const [a,b]=faixa(per);const [t,h]=await Promise.all([call('top',{from:a,to:b}),call('history')]);
  const s=t.sum;
  return`<div class="topo"><h1>Músicas</h1>${chips({semana:'7 dias',mes:'30 dias',ano:'Este ano',tudo:'Tudo'},per,'per')}</div>
  ${s.plays?`<div class="grandes"><div><b>${dur(s.seconds)}</b><span>ouvindo</span></div><div><b>${n1(s.plays)}</b><span>${s.plays===1?'música tocada':'músicas tocadas'}</span></div><div><b>${n1(s.artists)}</b><span>${s.artists===1?'artista':'artistas'}</span></div></div>
  <div class="duas"><section><h2>Mais ouvidas</h2><div class="lista">${t.tracks.slice(0,25).map((x,n)=>faixaLi(x,n+1)).join('')}</div></section>
  <section><h2>Artistas</h2><div class="lista">${t.artists.slice(0,10).map((x,n)=>`<div class="li"><span class="pos num">${n+1}</span>${mini(x,'musica',`data-t="artista" data-q="${esc(x.artist)}"`)}<div><b>${esc(x.artist)}</b><span class="mute">${dur(x.seconds)}</span></div><span class="num mute">${n1(x.plays)}×</span></div>`).join('')}</div>
  ${t.albums.length?`<h2>Álbuns</h2><div class="lista">${t.albums.slice(0,6).map((x,n)=>`<div class="li"><span class="pos num">${n+1}</span>${mini(x,'musica',`data-t="album" data-q="${esc(x.album)}" data-ar="${esc(x.artist)}"`)}<div><b>${esc(x.album)}</b><span class="mute">${esc(x.artist)}</span></div><span class="num mute">${n1(x.plays)}×</span></div>`).join('')}</div>`:''}</section></div>
  <h2>Últimas que tocaram</h2><div class="lista">${h.slice(0,30).map(x=>`<div class="li"><span></span>${mini(x,'musica',edT({...x,id:x.track}))}<div><b>${esc(x.title)}</b><span class="mute">${esc(x.artist)}${x.game?` · jogando ${esc(x.game)}`:''}</span></div><span class="mute num">${new Date(x.ts*1000).toLocaleString('pt-BR',{day:'2-digit',month:'2-digit',hour:'2-digit',minute:'2-digit'})}</span><button class="x" data-a="ocultar" data-id="${x.track}">Não é música</button></div>`).join('')}</div>`
  :`<div class="vazio" style="margin-top:26px"><h2 style="margin:0">${h.length?'Nada tocou nesse período':'Dê play em qualquer música'}</h2><p>O Tsuzuku vê o que toca no Windows (Spotify e outros players) e conta depois de 30 segundos. ${conf.navegador==='1'?'':'O que toca no navegador fica de fora, e você muda isso em Ajustes.'} Só conta enquanto ela estiver aberta, mesmo que na bandeja.</p>${conf.autostart?'':'<button class="bt" data-a="auto">Abrir junto com o Windows</button>'}</div>`}`;
},
async rotina(){
  const [tk,mt]=await Promise.all([call('tasks'),call('metas')]),g={};for(const t of tk)(g[t.game||'Geral']??=[]).push(t);
  const jogos=itens.filter(i=>i.kind==='jogo');
  const prox=p=>{const d=periodo(p,hora(),diaS());d.setDate(d.getDate()+(p==='dia'?1:7));return dur((d-Date.now())/1000)};
  return`<div class="topo"><h1>Rotina</h1><p class="mute">Diárias zeram em ${prox('dia')}. Semanais, em ${dias(prox('semana'))}.</p></div>
  <form id="nt" class="linha" style="margin-top:22px"><input name="n" required maxlength="80" placeholder="Nova tarefa, ex.: masmorra diária" aria-label="Nova tarefa" style="flex:1;min-width:220px">
  <select name="g" aria-label="Jogo" style="width:auto"><option value="">Geral</option>${jogos.map(j=>`<option value="${j.id}">${esc(j.title)}</option>`).join('')}</select>
  <select name="p" aria-label="Repetição" style="width:auto"><option value="dia">Todo dia</option><option value="semana">Toda semana</option></select><button class="bt p">Criar tarefa</button></form>
  ${tk.length?Object.entries(g).map(([n,l])=>`<section class="jogo"><h3>${(j=>j&&(j.icon||j.cover)?`<img src="${esc(j.icon||j.cover)}" alt="">`:'')(item(l[0].item))}${esc(n)}</h3>${l.map(tarefa).join('')}</section>`).join('')
  :'<p class="mute" style="margin-top:26px">Crie as diárias e semanais dos seus jogos. Elas desmarcam sozinhas na hora do reset, que você muda em Ajustes.</p>'}
  <h2>Metas</h2>${mt.map(m=>{const l=m.tipo==='limite',r=m.feito/m.valor,u=m.valor===1,qu={mes:'no mês',dia:'por dia'}[m.periodo]||'na semana',q={ep:u?'episódio':'episódios',cap:u?'capítulo':'capítulos',jogo:u?'hora de jogo':'horas de jogo',limite:m.jogo?`${u?'hora':'horas'} de ${esc(m.jogo)}`:u?'hora de jogo':'horas de jogo'}[m.tipo];return`<div class="meta ${l&&r>=1?'passou':''}"><div class="linha" style="justify-content:space-between"><b>${l?'No máximo ':''}${n1(m.valor)} ${q} ${qu}</b><span class="mute num">${n1(Math.floor(m.feito*10)/10)} de ${n1(m.valor)} <button class="lk" data-a="delmeta" data-id="${m.id}">Apagar</button></span></div><i><u style="width:${Math.min(100,r*100)}%"></u></i></div>`}).join('')}
  <form id="nmeta" class="linha" style="margin-top:14px"><input name="v" type="number" min="1" step="1" required placeholder="100" aria-label="Quanto" style="width:100px"><select name="t" aria-label="O quê" style="width:auto"><option value="cap">capítulos</option><option value="ep">episódios</option><option value="jogo">horas de jogo</option><option value="limite">horas de jogo no máximo</option></select><select name="j" aria-label="Jogo" style="width:auto"><option value="">qualquer jogo</option>${jogos.map(j=>`<option value="${j.id}">${esc(j.title)}</option>`).join('')}</select><select name="p" aria-label="Período" style="width:auto"><option value="semana">na semana</option><option value="mes">no mês</option><option value="dia">por dia</option></select><button class="bt">Criar meta</button></form>`;
},
async retro(){
  const cq=await call('conquistas');const s=retS=await call('stats',{from:+new Date(ano,0,1)/1000,to:+new Date(ano+1,0,1)/1000});
  const soma=l=>l.reduce((a,x)=>a+x.n,0),vid=s.items.filter(x=>!LER.includes(x.kind)),ler=s.items.filter(read);
  const jg=s.games.reduce((a,x)=>a+x.seconds,0),gs={};
  for(const x of s.items)for(const g of genres(x))gs[gen(g)]=(gs[gen(g)]||0)+x.n*(read(x)?5:x.minutes||24);
  const tg=Object.entries(gs).sort((a,b)=>b[1]-a[1]).slice(0,5),tot=s.items.length+s.games.length+s.music.sum.plays;
  const M={ep:'Episódios',cap:'Capítulos',jogo:'Jogo',musica:'Música'},mx=Math.max(1,...s.months.map(m=>m[met]));
  const top=(t,l,v)=>l.length?`<section><h2>${t}</h2><div class="lista">${l.slice(0,5).map((x,n)=>`<div class="li"><span class="pos num">${n+1}</span>${mini(x,x.kind||(x.plays!=null?'musica':'jogo'))}<div><b>${esc(x.title)}</b></div><span class="mute num">${v(x)}</span></div>`).join('')}</div></section>`:'';
  return`<div class="topo"><h1>Seu ${ano}</h1><div class="linha">${tot?'<button class="bt p" data-a="cartao">Fazer imagem</button>':''}<button class="bt" data-a="ano" data-v="-1">${ano-1}</button>${ano<new Date().getFullYear()?`<button class="bt" data-a="ano" data-v="1">${ano+1}</button>`:''}</div></div>
  ${!tot?`<p class="mute" style="margin-top:20px">Ainda não tem nada registrado em ${ano}. Conforme você marca episódios, joga e ouve música, o resumo vai se montando aqui.</p>`:`
  <div class="grandes"><div><b>${n1(soma(vid))}</b><span>episódios e filmes</span></div><div><b>${n1(soma(ler))}</b><span>capítulos</span></div><div><b>${dur(jg)}</b><span>jogando</span></div><div><b>${dur(s.music.sum.seconds)}</b><span>de música</span></div><div><b>${n1(s.finished.length)}</b><span>${s.finished.length===1?'obra terminada':'obras terminadas'}</span></div></div>
  <div class="topo" style="align-items:center;margin-top:36px"><h2 style="margin:0">Mês a mês</h2>${chips(M,met,'met')}</div>
  <div class="barras">${[...Array(12)].map((_,i)=>{const m=s.months.find(x=>x.m===`${ano}-${String(i+1).padStart(2,'0')}`),v=m?m[met]:0;return`<div>${v?`<span class="num">${met==='jogo'||met==='musica'?dur(v):n1(v)}</span>`:''}<i style="height:${v/mx*76}%;${v?'':'opacity:.25'}"></i>${new Date(2020,i).toLocaleDateString('pt-BR',{month:'short'}).replace('.','')}</div>`}).join('')}</div>
  <div class="duas" style="grid-template-columns:repeat(auto-fit,minmax(310px,1fr))">${top('Mais assistidos',vid,x=>pl(x.n,'ep.','eps.'))}${top('Mais lidos',ler,x=>pl(x.n,'cap.','caps.'))}${top('Mais jogados',s.games,x=>dur(x.seconds))}${top('Mais ouvidas',s.music.tracks,x=>n1(x.plays)+'×')}
  ${tg.length?`<section><h2>Seus gêneros</h2><div class="lista">${tg.map(([g],n)=>`<div class="li" style="grid-template-columns:30px 1fr"><span class="pos num">${n+1}</span><b>${esc(g)}</b></div>`).join('')}</div></section>`:''}
  ${s.game_music.length?`<section><h2>Trilha dos seus jogos</h2><div class="lista">${s.game_music.slice(0,5).map(x=>`<div class="li" style="grid-template-columns:1fr auto"><div><b>${esc(x.artist)}</b><span class="mute">jogando ${esc(x.game)}</span></div><span class="mute num">${n1(x.plays)}×</span></div>`).join('')}</div></section>`:''}</div>`}
  ${conq(cq)}`;
},
async ajustes(){
  conf=await call('settings');const [pl_,hd]=await Promise.all([call('players'),call('hidden_tracks')]);
  const ig=(conf.ignored||'').split('\n').filter(Boolean),apps=[...new Set([...pl_.map(x=>x.app),...ig,...(tocando?.app?[tocando.app]:[])])];
  const ck=(k,on)=>`<input type="checkbox" data-c="${k}" aria-label="${k}" ${on?'checked':''}>`;
  const op=(t,p,c)=>`<div class="op"><div><b>${t}</b>${p?`<p>${p}</p>`:''}</div>${c}</div>`;
  const sem=['Domingo','Segunda','Terça','Quarta','Quinta','Sexta','Sábado'];
  const S={aparencia:['Aparência',`${chips({...TEMA,...(fundo?{img:'Minha imagem'}:{})},conf.tema||'','tema')}
  <div class="fundoop">${bgl.map(x=>`<span class="bgm"><button data-a="bgsel" data-v="${x.key}" aria-pressed="${x.key===bgk}" aria-label="Usar esta imagem"><img src="${x.mini}" alt=""></button><button class="bgx" data-a="bgdel" data-v="${x.key}" aria-label="Tirar esta imagem">×</button></span>`).join('')}
  <label class="bt ${bgl.length?'':'p'}" style="cursor:pointer">${bgl.length?'Mais uma imagem':'Fazer um tema com uma imagem'}<input type="file" id="ffundo" accept="image/*" style="position:absolute;opacity:0;width:1px;height:1px;min-height:0;padding:0"></label></div>
  ${bgl.length?`<div class="linha" style="margin-top:14px;gap:18px"><label class="linha"><input type="checkbox" data-c="comfundo" ${conf.comfundo!=='0'?'checked':''}> Mostrar no fundo</label><label class="linha">Força <input type="range" id="forca" min="10" max="95" value="${+(conf.forca??55)}"></label>${bgl.length>1?`<label class="linha">Trocar <select data-s="fundomodo" style="width:auto">${Object.entries({fixo:'Só quando eu quiser',dia:'Todo dia',hora:'Manhã, tarde, noite e madrugada'}).map(([k,t])=>`<option value="${k}" ${(conf.fundomodo||'fixo')===k?'selected':''}>${t}</option>`).join('')}</select></label>`:''}</div>`:'<p class="mute" style="margin-top:8px;font-size:14px">A imagem vira o fundo e as cores do app saem dela. Também dá para copiar uma imagem e apertar Ctrl+V nesta tela.</p>'}`],
  geral:['Geral',`${op('Abrir junto com o Windows','Fica na bandeja, contando música e tempo de jogo.',ck('autostart',conf.autostart))}${op('Busca rápida','Abre por cima de qualquer programa, com um atalho do teclado.',`<select id="atalho" style="width:auto">${ATALHOS.map(k=>`<option value="${k}" ${(conf.atalho??'Ctrl+Alt+G')===k?'selected':''}>${k||'Desligada'}</option>`).join('')}</select>`)}<div class="op"><div><b>Estante no celular</b><p>Abre no navegador do celular, no mesmo Wi-Fi, com este PC ligado. Se o Windows perguntar, permita em redes privadas.</p></div><input type="checkbox" id="tel" aria-label="Estante no celular" ${conf.tel==='1'?'checked':''}></div><div id="telqr"></div>${op('Hora do reset diário','',`<select data-s="hora" style="width:auto">${[...Array(24)].map((_,h)=>`<option value="${h}" ${h===hora()?'selected':''}>${h}h</option>`).join('')}</select>`)}${op('Dia do reset semanal','',`<select data-s="dia" style="width:auto">${sem.map((d,n)=>`<option value="${n}" ${n===diaS()?'selected':''}>${d}</option>`).join('')}</select>`)}`],
  ver:['Assistir e ler',`${op('Extensão do navegador','Na Netflix, Prime Video, HBO Max, Disney+ e Crunchyroll, o app fica sabendo o episódio certo e pergunta a nota em cima do vídeo.',`<button class="bt ${conf.ext==='1'?'':'p'}" data-a="extj">${conf.ext==='1'?'Abrir':'Instalar'}</button>`)}${op('Marcar o que eu vejo','Reconhece o episódio ou capítulo pelo título da janela do navegador. Os títulos não são guardados.',`<select data-s="auto" style="width:auto">${Object.entries({perguntar:'Perguntar antes',sozinho:'Marcar sozinho',nao:'Desligado'}).map(([k,t])=>`<option value="${k}" ${(conf.auto||'perguntar')===k?'selected':''}>${t}</option>`).join('')}</select>`)}${op('Perguntar a nota de cada episódio','Aparece no fim do episódio. As notas ficam na ficha da obra.',ck('nota_ep',conf.nota_ep!=='0'))}${op('Mostrar no Discord o que eu vejo e leio','O nome, o episódio e a capa aparecem no seu perfil.',conf.discord==='1'?'<button class="bt" data-a="discoff">Desligar</button>':'<button class="bt" data-a="discon">Ligar</button>')}${op('Pasta dos baixados','Liga sozinho os animes, séries, filmes e mangás que você tem no PC.','<button class="bt" data-a="baixados">Abrir</button>')}${op('Crunchyroll','Animes que estão lá já vêm com o botão Assistir na Crunchyroll.','')}`],
  jogos:['Jogos e clipes',`${op('Jogos deste PC','Acha o que está instalado pela Steam, Epic Games e Battle.net.','<button class="bt" data-a="jogospc">Procurar jogos</button>')}${op('Gravar meus jogos','Clipes automáticos no LoL e um atalho para guardar o que acabou de acontecer.',`<button class="bt ${conf.grava==='1'?'':'p'}" data-a="grav">${conf.grava==='1'?'Opções':'Ligar'}</button>`)}${op('Abrir junto mesmo sem usar o Jogar','Os programas que você escolheu na página do jogo abrem também quando o jogo é aberto por fora.',ck('junto_fora',conf.junto_fora!=='0'))}${op('Resumo ao fechar um jogo','Mostra quanto tempo você jogou e quantos clipes gravou.',ck('resumo',conf.resumo!=='0'))}${op('Cortar com a placa NVIDIA','Deixa os cortes bem mais rápidos. Desligue se a imagem sair pior.',ck('placa',conf.placa!=='0'))}`],
  avisos:['Avisos',`${op('Avisar quando sair episódio ou capítulo','Só do que está em andamento.',ck('avisos',conf.avisos!=='0'))}${op('Avisar de continuações','Quando anunciarem ou estrear a continuação de um anime ou uma temporada nova de uma série que você terminou.',ck('av_continua',conf.av_continua!=='0'))}${op('Avisar quando chegar um arquivo','Episódio ou capítulo novo na pasta dos baixados.',ck('av_baixado',conf.av_baixado!=='0'))}${op('Avisar de jogos de graça e promoções','Epic Games, e o que está na sua fila na Steam.',ck('ofertas',conf.ofertas!=='0'))}`],
  musicas:['Músicas',`${op('Contar o que toca no navegador','Desligado, vídeos do YouTube e de outros sites não entram nas músicas.',ck('navegador',conf.navegador==='1'))}${conf.navegador==='1'?op('Contar vídeos longos também','Desligado, ignora lives e vídeos com mais de 15 minutos.',ck('long',conf.long==='1')):''}
  ${apps.map(a=>op(esc(appNome(a)),'Contar o que toca neste programa.',`<input type="checkbox" data-app="${esc(a)}" aria-label="Contar ${esc(appNome(a))}" ${ig.includes(a)?'':'checked'}>`)).join('')}
  ${hd.length?op('Marcadas como “não é música”',hd.slice(0,8).map(x=>esc(x.title)).join(', ')+(hd.length>8?'…':''),'<button class="bt" data-a="desocultar">Voltar a contar todas</button>'):''}`],
  listas:['MyAnimeList e AniList',`<div class="op" id="anil"><div><b>Trazer minha lista do MyAnimeList</b><p>${conf.mal_user?`Usuário ${esc(conf.mal_user)}. O que mudar lá entra aqui sozinho. <button class="lk" data-a="malpara">Parar de acompanhar</button>`:'A lista precisa estar pública. Depois, o que você adicionar lá entra aqui sozinho.'}</p></div><form class="linha" data-l="mal"><input name="u" required value="${esc(conf.mal_user||'')}" placeholder="Seu usuário" aria-label="Usuário do MyAnimeList" style="width:150px"><button class="bt">Trazer</button></form></div>
  <div class="op"><div><b>Lista do MyAnimeList por arquivo</b><p>Para lista privada: <button class="lk" data-a="malexp">exporte no site</button> (anime e mangá, um de cada vez) e escolha o arquivo aqui.</p></div><label class="bt" style="cursor:pointer" id="fmalb">Escolher arquivo<input type="file" id="fmal" accept=".xml,.gz" multiple style="position:absolute;opacity:0;width:1px;height:1px;min-height:0;padding:0"></label></div>
  <div class="op"><div><b>Mandar meu progresso para o MyAnimeList</b><p>${conf.mal_nome?`Ligado à conta ${esc(conf.mal_nome)}. O que você marca aqui aparece lá em até um minuto.`:'O que você marcar aqui muda lá também. Precisa de um cadastro rápido no site.'}</p></div>${conf.mal_nome?'<button class="bt" data-a="maloff">Desligar</button>':'<button class="bt" data-a="malon">Ligar</button>'}</div>
  <div class="op"><div><b>Trazer minha lista do AniList</b><p>Também precisa estar pública.</p></div><form class="linha" data-l="anilist"><input name="u" required placeholder="Seu usuário" aria-label="Usuário do AniList" style="width:150px"><button class="bt">Trazer</button></form></div>`],
  dados:['Seus dados',`${op('Cópia de segurança','Salva tudo num arquivo na pasta Downloads.','<button class="bt" data-a="exportar">Salvar cópia</button>')}${op('Restaurar uma cópia','Troca tudo o que está aqui pelo que está no arquivo.','<label class="bt" style="cursor:pointer">Escolher arquivo<input type="file" id="fi" accept=".json" style="position:absolute;opacity:0;width:1px;height:1px;min-height:0;padding:0"></label>')}${op('Agenda e novidades',syncing?'Atualizando agora…':conf.sync_at?`Atualizada ${new Date(conf.sync_at*1000).toLocaleString('pt-BR',{dateStyle:'short',timeStyle:'short'})}.${conf.sync_err?' '+esc(conf.sync_err):''}`:'Ainda não atualizou.',`<button class="bt" data-a="sync" ${syncing?'disabled':''}>Atualizar agora</button>`)}<p class="mute" style="margin-top:34px;font-size:13px">Dados de AniList, MyAnimeList, TVmaze (CC BY-SA), MangaDex, Steam, Epic Games, Cinemeta, Deezer e Wikipédia. O player de vídeo é o mpv, e a letra dos cortes é a Anton (licença OFL). Seus registros ficam só neste computador.</p>`],
  versao:['Versão',`<p style="margin-bottom:14px">Você está na versão <b>${esc(conf.version)}</b>.</p>${op('Atualizações',up?.new?`A ${esc(up.new.versao)} já está disponível.`:up?.err?esc(up.err):`Procuro versão nova a cada 5 minutos.${up?.checked?` Última vez: ${new Date(up.checked*1000).toLocaleTimeString('pt-BR',{timeStyle:'short'})}.`:''}`,up?.new?'<button class="bt p" data-a="atualizar">Atualizar agora</button>':'<button class="bt" data-a="procurar">Procurar atualização</button>')}${op('Novidades','O que mudou em cada versão.','<button class="bt" data-a="novidades">Ver novidades</button>')}${op('Atualizar sozinho','Quando sai uma versão nova e o app está só na bandeja, sem jogo aberto, ele troca sem perguntar.',ck('att_sozinho',conf.att_sozinho!=='0'))}`]};
  if(!S[ajS])ajS='aparencia';
  return`<div class="topo"><h1>Ajustes</h1><input id="aj-q" type="search" placeholder="Procurar nos ajustes" aria-label="Procurar nos ajustes" value="${esc(ajQ)}" style="width:250px"></div>
  <div class="filtros" id="ajc">${chips(Object.fromEntries(Object.entries(S).map(([k,x])=>[k,x[0]])),ajS,'ajs')}</div><div class="aj">${Object.entries(S).map(([k,x])=>`<section data-aj="${k}"><h2>${x[0]}</h2>${x[1]}</section>`).join('')}<p class="mute" id="ajn" hidden>Nenhum ajuste com esse nome.</p></div>`;
}};
const dias=s=>{const h=parseInt(s.replace('.',''));return s.includes(' h')&&h>=48?pl(Math.round(h/24),'dia','dias'):s};
const ONDE=[['crunchyroll.com','Assistir na Crunchyroll'],['com.epicgames.launcher:','Jogar pela Epic Games'],['battlenet:','Jogar pela Battle.net'],['steam:','Jogar pela Steam'],['netflix.com','Assistir na Netflix'],['primevideo.com','Assistir no Prime Video']];
const irPara=i=>i.abre?'Jogar':ONDE.find(([k])=>(i.link||'').toLowerCase().includes(k))?.[1]||(i.kind==='jogo'?'Jogar':'Continuar');
const appNome=a=>{const l=a.toLowerCase();for(const[k,n]of[['spotify','Spotify'],['chrome','Chrome'],['msedge','Edge'],['firefox','Firefox'],['308046b0af4a39cb','Firefox'],['opera','Opera'],['brave','Brave'],['zunemusic','Media Player'],['deezer','Deezer'],['vlc','VLC']])if(l.includes(k))return n;return a.replace(/\.exe$/i,'').split('!')[0]};
const edT=x=>`data-t="musica" data-id="${x.id??x.track}" data-q="${esc(x.title)}" data-ar="${esc(x.artist)}"`;
const faixaLi=(x,n)=>`<div class="li"><span class="pos num">${n}</span>${mini(x,'musica',edT(x))}<div><b>${esc(x.title)}</b><span class="mute">${esc(x.artist||'Artista não informado')}</span></div><span class="num mute">${n1(x.plays)}×</span><button class="x" data-a="ocultar" data-id="${x.id}">Não é música</button></div>`;
function faixa(p){const t=seg()+60;return p==='semana'?[t-7*86400,t]:p==='mes'?[t-30*86400,t]:p==='ano'?[+new Date(new Date().getFullYear(),0,1)/1000,t]:[0,t]}
function semana(ds,ag){
  return`<h2>Próximos 7 dias</h2><div class="semana">${ds.slice(0,7).map((d,n)=>`<div class="dia"><b>${n===0?'Hoje':n===1?'Amanhã':cap(d.toLocaleDateString('pt-BR',{weekday:'short'}).replace('.',''))+' '+d.getDate()}</b>${ag.filter(e=>e.at*1000>=d&&e.at*1000<ds[n+1]).map(e=>{
    const v=e.kind==='serie'?e.season<e.cur_s||e.season===e.cur_s&&e.num<=e.progress:e.num<=e.progress;
    return`<button class="ep k-${e.kind} ${v?'visto':''}" data-a="ficha" data-id="${e.item}"><em>${esc(e.title)}</em><span class="num">${new Date(e.at*1000).toLocaleTimeString('pt-BR',{hour:'2-digit',minute:'2-digit'})} · ${e.kind==='serie'?`T${e.season} ep.`:LER.includes(e.kind)?'cap.':'ep.'} ${n1(e.num)}</span></button>`}).join('')}</div>`).join('')}</div>`;
}
/* "Faltam 6 episódios, umas 2 h 24 min" */
function faltaT(i){const r=resta(i);if(!r||!r.n||i.status==='largado')return'';if(i.kind==='filme')return i.minutes?`Dura ${dur(i.minutes*60)}`:'';return`${r.n===1?'Falta':'Faltam'} ${pl(r.n,read(i)?'capítulo':'episódio',read(i)?'capítulos':'episódios')}, ${dur(r.s)}`}
function grade(){
  const st=f.st[pag],l=(ABA[pag]?daAba(pag):itens).filter(i=>!st||i.status===st);
  const o={recente:(a,b)=>b.updated-a.updated,novos:(a,b)=>(faltam(b)||0)-(faltam(a)||0),nota:(a,b)=>(b.score||0)-(a.score||0),resta:(a,b)=>(resta(a)?.s||1e12)-(resta(b)?.s||1e12),horas:(a,b)=>b.played-a.played,nome:(a,b)=>a.title.localeCompare(b.title)}[f.ord];
  const tt=['animes','series','filmes'].includes(pag)&&l.reduce((a,i)=>a+(i.status==='largado'?0:resta(i)?.s||0),0);
  return l.length?`${tt>3600?`<p class="mute" style="margin-bottom:20px">Para terminar ${l.length===1?'este':'estes'}, faltam ${dur(tt)}.</p>`:''}<div class="estante">${l.sort(o).map(livro).join('')}</div>`:`<p class="mute">${itens.length?'Nada aqui.':'A estante está vazia. Use Adicionar para começar.'}</p>`;
}
function sortear(){
  const T=+so.t,G={leve:['Comedy','Slice of Life','Romance','Music','Sports','Family'],acao:['Action','Adventure','Mecha','Thriller','MOBA'],historia:['Drama','Mystery','Psychological','Fantasy','Sci-Fi','Science-Fiction','Supernatural','Horror','Crime']}[so.m];
  const c=[];
  for(const i of itens){
    if(!['andamento','quero'].includes(i.status)||i.status==='andamento'&&i.kind!=='jogo'&&(faltam(i)===0||!proximo(i)))continue;
    const m=i.kind==='jogo'?30:read(i)?5:i.minutes||(i.kind==='filme'?110:i.kind==='serie'?45:24);
    if(m>T+5)continue;
    if(G&&!(i.kind==='jogo'&&!genres(i).length&&so.m==='acao')&&!genres(i).some(g=>G.includes(g)))continue;
    let n=i.kind==='jogo'||i.kind==='filme'?1:Math.max(1,Math.floor((T+5)/m));const fa=faltam(i);if(fa)n=Math.min(n,fa);if(i.total)n=Math.min(n,Math.max(1,i.total-i.progress));
    c.push({i,n,m,p:i.status==='andamento'?3:1});
  }
  const e=$('#esc');
  if(!c.length){e.innerHTML='<p>Nada da estante cabe nisso. Tente mais tempo ou “Tanto faz”.</p>';return}
  let r=Math.random()*c.reduce((a,x)=>a+x.p,0),x=c[0];for(const y of c){r-=y.p;if(r<=0){x=y;break}}
  const {i,n,m}=x,w=i.kind==='jogo'?`Uma sessão de ${dur(T*60)}`:i.kind==='filme'?`O filme inteiro, ${dur(m*60)}`:`${pl(n,read(i)?'capítulo':'episódio',read(i)?'capítulos':'episódios')}, uns ${dur(n*m*60)}`;
  e.innerHTML=`<div class="esc k-${i.kind}"><button class="capa" data-a="ficha" data-id="${i.id}" aria-label="${esc(i.title)}">${capa(i)}</button><div><h3>${esc(i.title)}</h3><p class="mute">${w}. ${i.status==='quero'?'Para começar hoje.':i.kind==='jogo'||i.kind==='filme'?'':`Você parou em ${onde(i).toLowerCase()}.`}</p><div class="linha" style="margin-top:12px">${abrivel(i)?`<button class="bt p" data-a="ir" data-id="${i.id}">${irPara(i)}</button>`:''}<button class="bt" data-a="sortear">Outra opção</button></div></div></div>`;
}

/* ---------- conquistas ---------- */
let retS=null;
function seq(d){/* maior sequencia e a atual, em dias seguidos */
  let m=0,a=0,p=null;for(const x of d){const t=Date.parse(x+'T12:00Z');a=p!==null&&t-p<1.5*864e5?a+1:1;p=t;m=Math.max(m,a)}
  const h=Date.parse(new Date().toLocaleDateString('sv')+'T12:00Z');return{m,a:p!==null&&h-p<1.5*864e5?a:0};
}
function conq(q){
  const s=seq(q.dias),L=[['Sequência',s.m,[3,7,30,100],n=>`${n} dias seguidos`],['Episódios',q.ep,[10,100,500,1000],n=>`${n1(n)} episódios`],['Capítulos',q.cap,[50,500,2000,5000],n=>`${n1(n)} capítulos`],['Obras terminadas',q.fim,[1,10,50,100],n=>pl(n,'obra terminada','obras terminadas')],['Horas de jogo',q.jogo,[10,100,500,1000],n=>`${n1(n)} horas`],['Músicas',q.musicas,[50,500,2000,10000],n=>`${n1(n)} músicas`],['Notas',q.notas,[5,25,100,300],n=>`${n} notas dadas`]];
  return`<h2>Conquistas</h2><p class="mute">${s.a>1?`Você está há ${s.a} dias seguidos com alguma atividade.`:'Marque algo ou jogue todo dia para começar uma sequência.'}</p><div class="conqs">${L.map(([t,v,n,f])=>{const g=n.filter(x=>v>=x).length,px=n[g],de=g?n[g-1]:0;return`<div class="conq n${g}"><b>${t}</b><span>${g?f(n[g-1]):'Ainda não'}</span><div class="niv">${n.map((_,i)=>`<i class="${i<g?'on':''}"></i>`).join('')}</div><small class="mute">${px?`Próxima: ${f(px)}. Faltam ${n1(Math.ceil(px-v))}`:'Completa'}</small></div>`}).join('')}</div>`;
}
/* ---------- imagem da retrospectiva ---------- */
let cartU=null;
async function cartao(){
  abre(`${cab('Sua retrospectiva em imagem')}<div id="cart"><p class="mute">Montando a imagem…</p></div>`);
  const s=retS,c=document.createElement('canvas'),W=c.width=1080,H=c.height=1350,x=c.getContext('2d'),v=k=>getComputedStyle(document.documentElement).getPropertyValue('--'+k).trim();
  await Promise.all(['400 40px Dela','700 30px Zen','400 30px Zen'].map(f=>document.fonts.load(f)));
  const [bg,sup,ink,mute,acc,ai]=['bg','sup','ink','mute','acc','acc-ink'].map(v),D='Dela,"Yu Gothic UI",sans-serif',Z='Zen,"Yu Gothic UI","Segoe UI",sans-serif';
  const corDe=k=>{const e=document.createElement('i');e.className='k-'+k;document.body.append(e);const c=getComputedStyle(e).getPropertyValue('--k').trim();e.remove();return c};
  const carrega=async u=>{try{const d=u.startsWith('data:')?u:await call('img_data',{url:u}),i=new Image();i.src=d;await i.decode();return i}catch{return null}};
  const corta=(t,l)=>{if(x.measureText(t).width<=l)return t;while(t&&x.measureText(t+'…').width>l)t=t.slice(0,-1);return t+'…'};
  const T=(t,X,Y,f,cor,al='left',l=0)=>{x.font=f;x.fillStyle=cor;x.textAlign=al;x.fillText(l?corta(t,l):t,X,Y)};
  const cap=(i,X,Y,w,h)=>{x.save();x.beginPath();x.roundRect(X,Y,w,h,6);x.clip();x.fillStyle=sup;x.fillRect(X,Y,w,h);if(i){const k=Math.max(w/i.width,h/i.height);x.drawImage(i,X+(w-i.width*k)/2,Y+(h-i.height*k)/2,i.width*k,i.height*k)}x.restore()};
  x.fillStyle=bg;x.fillRect(0,0,W,H);
  if(fundo&&conf.comfundo!=='0'){const i=await carrega(fundo);if(i){const k=Math.max(W/i.width,H/i.height);x.globalAlpha=.3;x.drawImage(i,(W-i.width*k)/2,(H-i.height*k)/2,i.width*k,i.height*k);x.globalAlpha=1}}
  T(`Meu ${ano}`,70,150,`400 92px ${D}`,ink);
  const soma=l=>l.reduce((a,q)=>a+q.n,0),vid=s.items.filter(q=>!LER.includes(q.kind)),ler=s.items.filter(read);
  const N=[[n1(soma(vid)),'episódios e filmes'],[n1(soma(ler)),'capítulos'],[dur(s.games.reduce((a,q)=>a+q.seconds,0)),'jogando'],[dur(s.music.sum.seconds),'de música']];
  N.forEach(([a,b],i)=>{const X=70+(i%2)*480,Y=260+Math.floor(i/2)*130;T(a,X,Y,`400 60px ${D}`,acc,'left',450);T(b,X,Y+38,`400 30px ${Z}`,ink)});
  const top=[...vid.slice(0,2),...ler.slice(0,1),...s.games.slice(0,1),...vid.slice(2),...ler.slice(1)].filter((q,i,l)=>l.indexOf(q)===i).slice(0,4);
  const w=217,h=325;for(let i=0;i<top.length;i++){const q=top[i],X=70+i*(w+24),Y=500;const im=q.cover?await carrega(q.cover):null,cor=corDe(q.seconds?'jogo':q.kind)||acc;cap(im,X,Y,w,h);
    if(!im)T(q.title,X+14,Y+50,`400 24px ${D}`,ink,'left',w-28);
    x.fillStyle=cor;x.fillRect(X-8,Y+h-84,w+16,60);T(q.seconds?dur(q.seconds):`${n1(q.n)} ${read(q)?'caps.':'eps.'}`,X+10,Y+h-44,`700 28px ${Z}`,'#191b22','left',w-10);T(q.title,X,Y+h+36,`400 24px ${Z}`,ink,'left',w)}
  let Y=960;if(s.music.tracks.length){T('Mais ouvidas',70,Y,`400 36px ${D}`,ink);for(const[i,q]of s.music.tracks.slice(0,3).entries()){const y=Y+30+i*88;cap(q.cover?await carrega(q.cover):null,70,y,70,70);T(q.title,162,y+32,`700 30px ${Z}`,ink,'left',620);T(q.artist||'',162,y+64,`400 25px ${Z}`,mute,'left',620);T(n1(q.plays)+'×',1010,y+46,`700 30px ${Z}`,ink,'right')}}
  T('Tsuzuku',1010,1310,`400 28px ${D}`,mute,'right');
  cartU=c.toDataURL('image/png');const e=$('#cart');if(e)e.innerHTML=`<img src="${cartU}" alt="Retrospectiva de ${ano}" style="display:block;max-height:56vh;margin:0 auto;border-radius:6px"><div class="linha" style="margin-top:16px;justify-content:center"><button class="bt p" data-a="cartsalva">Salvar em Downloads</button><button class="bt" data-a="cartcopia">Copiar</button></div>`;
}
/* ---------- MyAnimeList: enviar ---------- */
function malon(){abre(`${cab('Ligar ao MyAnimeList')}<ol class="passos"><li>Abra <button class="lk" data-a="url" data-v="https://myanimelist.net/apiconfig">myanimelist.net/apiconfig</button>, entre na sua conta e clique em <b>Create ID</b>.</li>
  <li>Em <b>App Type</b>, escolha <b>other</b>. Dê um nome, como Tsuzuku.</li><li>Em <b>App Redirect URL</b>, cole este endereço: <code>http://localhost:47813/mal</code> <button class="lk" data-a="copia" data-v="http://localhost:47813/mal">Copiar</button></li>
  <li>Preencha o resto como quiser, envie, e copie o <b>Client ID</b> para cá.</li></ol><form id="fmcid" class="linha"><input name="c" required placeholder="Client ID" aria-label="Client ID" value="${esc(conf.mal_cid||'')}" style="flex:1"><button class="bt p">Autorizar no navegador</button></form><p id="malst" class="mute" style="margin-top:12px">Você entra na sua conta no próprio site do MyAnimeList. O app não vê a sua senha.</p>`)}
async function ligaMal(f){const b=$('button',f);b.disabled=true;$('#malst').textContent='Esperando você autorizar na aba que abriu no navegador…';
  try{const n=await call('mal_ligar',{cid:f.c.value});conf.mal_nome=n;$('#dlg').close();render();aviso(`Ligado à conta ${n}.`)}catch(e){if($('#malst'))$('#malst').innerHTML=`<span class="erro">${esc(e)}</span>`;b.disabled=false}}
/* ---------- "marcar o episodio?" ---------- */
let sg=null,nt=null,ex=null;const exFora=new Set();
async function exVe(){exE=await call('ext_ver');ex=exE.falta.find(x=>!exFora.has(x.chave))||null;faixaSug();if($('#dlg').open&&$('#exj'))exD_()}
const faixaEx=()=>`<div class="up sugf"><span>Você está vendo ${exNome(ex)} ${NOSITE(ex.site)}, e eu não achei na sua estante.</span><button class="ja" data-a="exadd">Adicionar</button><button data-a="exliga">É outra da estante</button><button data-a="exnao">Ignorar</button><button data-a="exdep">Depois</button></div>`;
/* de 1 a 10; a media vem quando a pergunta e da obra inteira */
const nts=a=>`<span class="nts">${[1,2,3,4,5,6,7,8,9,10].map(n=>`<button data-a="${a}" data-n="${n}" aria-label="Nota ${n}">${n}</button>`).join('')}</span>`;
async function daNota(n){
  const v=nt;if(!v)return;if(v.obra){await call('save_item',{item:{id:v.id,score:n}});await call('nota_nao');await loadItens();render()}else await call('nota_da',{id:v.id,temp:v.temp,num:v.num,nota:n});
  if(!nt)aviso(v.kind==='filme'||v.obra?`${v.title}: nota ${n}.`:`${v.title}, episódio ${n1(v.num)}: nota ${n}.`);
}
function faixaNota(){
  const v=nt;return`<div class="up sugf"><span>${v.obra?`Você terminou <b>${esc(v.title)}</b>. Que nota você dá para a obra toda?${v.quantas>1?` A média dos episódios é ${n1(v.media)}.`:''}`:v.kind==='filme'?`Que nota você dá para <b>${esc(v.title)}</b>?`:`Que nota você dá para o episódio ${n1(v.num)} de <b>${esc(v.title)}</b>?`}</span>${nts('nota')}<button data-a="notanao">Agora não</button></div>`;
}
function faixaSug(){
  $('#sug').innerHTML=!sg?nt?faixaNota():ex?faixaEx():'':`<div class="up sugf"><span>${sg.kind==='filme'?`Já viu <b>${esc(sg.title)}</b>? Marcar como visto?`:`Você está ${LER.includes(sg.kind)?'lendo':'vendo'} <b>${esc(sg.title)}</b>. Marcar o ${LER.includes(sg.kind)?'capítulo':'episódio'} ${n1(sg.num)}?`}</span><button class="ja" data-a="sugsim">Marcar</button><button data-a="sugnao">Não</button></div>`;
}

/* ---------- janela de adicionar ---------- */
let ad={kind:'anime',q:'',res:[]};
function abre(h){const d=$('#dlg');d.innerHTML=`<div class="dl">${h}</div>`;d.append(AV);if(!d.open)d.showModal();d.scrollTop=0}
const cab=t=>`<div class="topo"><h1>${t}</h1><button class="fechar" data-a="fechar" aria-label="Fechar">×</button></div>`;
function add(){
  abre(`${cab('Adicionar à estante')}${chips(KIND,ad.kind,'ad-k')}<form id="bus" class="linha" style="margin-top:14px"><input name="q" value="${esc(ad.q)}" placeholder="Nome ${ad.kind==='serie'?'da série':'do '+KIND[ad.kind].toLowerCase()}" aria-label="Nome" style="flex:1" autofocus><button class="bt p">Buscar</button></form><div id="res"></div>
  <p style="margin-top:20px"><button class="lk" data-a="manual">Não achou? Adicione na mão</button></p>`);$('#bus input').focus();
  if(ad.kind==='jogo'&&!ad.q)jogosPc();
}
/* o mesmo jogo ja na estante, vindo de outro lugar */
const limpo=t=>(t||'').toLowerCase().normalize('NFD').replace(/[^a-z0-9]/g,'');
const igual=x=>itens.find(i=>i.source===x.source&&i.source_id===x.source_id)||itens.find(i=>i.kind==='jogo'&&limpo(x.title)&&limpo(i.title)===limpo(x.title));
async function jogosPc(){
  const eu=++nb,r=$('#res');r.innerHTML='<p class="mute" style="margin-top:18px">Procurando os jogos instalados…</p>';
  try{const l=await call('pc_games');if(eu!==nb||!$('#res'))return;ad.res=l;const novos=l.filter(x=>!igual(x)).length;
    $('#res').innerHTML=l.length?`<div class="topo" style="align-items:center;margin:20px 0 0"><h2 style="margin:0">Instalados neste PC</h2>${novos>1?`<button class="bt p" data-a="todos">Adicionar os ${novos}</button>`:''}</div><div class="res">${l.map((x,n)=>{const t=igual(x),lig=t&&(!t.link||!t.exe&&x.exe);return`<div class="k-jogo"><div class="capa">${capa(x)}</div><div class="tit">${esc(x.title)}</div><small class="mute">${esc(x.loja)}</small>${lig?`<button class="bt" data-a="liga" data-n="${n}">Ligar ao da estante</button>`:t?'<button class="bt" disabled>Na estante</button>':`<button class="bt" data-a="pega" data-n="${n}">Adicionar</button>`}</div>`}).join('')}</div>`
    :'<p class="mute" style="margin-top:18px">Não achei jogos da Steam, Epic Games ou Battle.net neste PC. Busque pelo nome.</p>';
  }catch(e){if(eu===nb&&$('#res'))$('#res').innerHTML=''}
}
let nb=0;
/* jogos marcados na Area de Trabalho. com `alvo`, escolhe o atalho de um jogo que ja esta na estante */
let arL=[],arA=null;
async function area(alvo){
  arA=alvo||null;abre(`${cab(arA?`Abrir ${esc(arA.title)} por`:'Da Área de Trabalho')}<p class="mute">${arA?'Escolha o atalho que abre esse jogo.':'Escolha os jogos que você quer abrir pelo Tsuzuku.'} O app guarda uma cópia do atalho, então você pode tirar o ícone da Área de Trabalho depois.</p><div id="ar"><p class="mute" style="margin-top:18px">Olhando a Área de Trabalho…</p></div><p style="margin-top:20px">${arA?'<button class="lk" data-a="aprog">Não está aqui? Escolha o programa do jogo</button>':'<button class="lk" data-a="area2">Não está aqui? Adicione pelo nome e escolha o programa na ficha</button>'}</p>`);
  arL=await call('area_trabalho');areaD();
}
function areaD(){const e=$('#ar');if(!e)return;
  e.innerHTML=arL.length?`<div class="arl">${arL.map((x,n)=>{const t=igual(x);return`<div><span class="im">${x.icon?`<img src="${esc(x.icon)}" alt="">`:`<span class="semimg">${glifo('jogo')}</span>`}</span><b title="${esc(x.title)}">${esc(x.title)}</b>${arA?`<button class="bt" data-a="ausa" data-n="${n}">Usar este</button>`:t&&abrivel(t)?'<button class="bt" disabled>Na estante</button>':`<button class="bt" data-a="apega" data-n="${n}">${t?'Ligar ao da estante':'Adicionar'}</button>`}</div>`}).join('')}</div>`:'<p style="margin-top:18px">Não achei programas na sua Área de Trabalho.</p>'}
async function buscar(){
  const q=$('#bus input').value.trim();ad.q=q;if(!q)return;const eu=++nb,r=$('#res');r.innerHTML='<p class="mute" style="margin-top:18px">Buscando…</p>';
  try{const l=await call('search',{kind:ad.kind,q});if(eu!==nb||!$('#res'))return;ad.res=l;
    $('#res').innerHTML=l.length?`<div class="res">${l.map((x,n)=>{const tem=itens.find(i=>i.source===x.source&&i.source_id===x.source_id);return`<div class="k-${x.kind}"><div class="capa">${capa(x)}</div><div class="tit">${esc(x.title)}${(x.kind==='serie'||x.source==='imdb')&&x.alt?` (${esc(x.alt)})`:''}</div>${tem?'<button class="bt" disabled>Na estante</button>':`<button class="bt" data-a="pega" data-n="${n}">Adicionar</button>`}</div>`}).join('')}</div>`:'<p style="margin-top:18px">Nada com esse nome. Tente o título em inglês ou romaji.</p>';
  }catch(e){if(eu===nb&&$('#res'))$('#res').innerHTML=`<p class="erro">${esc(e)}</p>`}
}
/* ---------- ficha ---------- */
function ficha(i){
  const novo=!i.id,j=i.kind==='jogo',se=i.kind==='serie',fi=i.kind==='filme';
  const inp=(k,t,c='',x='')=>`<label class="${c}">${t}<input name="${k}" value="${esc(i[k]??'')}" ${x}></label>`;
  const fa=faltam(i);
  abre(`${cab(novo?'Adicionar na mão':esc(i.title))}<form id="fic" class="ficha k-${i.kind}"><div><button type="button" class="capa edita" id="fcapa" data-a="fimg" aria-label="Trocar imagem">${capa(i)}</button>
  <button type="button" class="bt" data-a="fimg" style="width:100%;margin-top:12px">Trocar imagem</button>
  ${i.id&&!j?i.local?`<button type="button" class="bt p" data-a="tocar" data-id="${i.id}" style="width:100%;margin-top:8px">${read(i)?'Ler do PC':'Assistir do PC'}</button>`:'':j&&i.id?`<button type="button" class="bt" data-a="verclipes" data-v="${esc(i.title)}" style="width:100%;margin-top:8px">Ver os clipes</button>`:''}
  ${i.id&&read(i)&&/^https?:/i.test(i.link||'')?`<button type="button" class="bt ${i.local?'':'p'}" data-a="ler" data-id="${i.id}" style="width:100%;margin-top:8px">Ler no app</button><button type="button" class="bt" data-a="ir" data-id="${i.id}" style="width:100%;margin-top:8px">Abrir no navegador</button>`:abrivel(i)?`<button type="button" class="bt ${i.local?'':'p'}" data-a="ir" data-id="${i.id}" style="width:100%;margin-top:8px">${irPara(i)}</button>`:''}</div>
  <div><p class="mute" style="margin-bottom:14px">${[KIND[i.kind],i.kind!=='serie'&&i.source!=='imdb'&&i.alt,genres(i).slice(0,4).map(gen).join(', '),j&&i.played>=60&&dur(i.played)+' jogadas',faltaT(i)||(fa?pl(fa,'novo para ver','novos para ver'):''),i.next_at?'Próximo: '+quando(i.next_at):''].filter(Boolean).map(esc).join(' · ')}${i.id&&i.mal_id?` · <button type="button" class="lk" data-a="vermal" data-id="${i.id}">Ver no MyAnimeList</button>`:''}</p>
  <div class="campos">${inp('title','Título','w6','required')}
  ${novo?`<label>Tipo<select name="kind">${Object.entries(KIND).map(([k,t])=>`<option value="${k}" ${k===i.kind?'selected':''}>${t}</option>`).join('')}</select></label>`:''}
  <label>Situação<select name="status">${Object.entries(ST).map(([k,t])=>`<option value="${k}" ${k===i.status?'selected':''}>${t}</option>`).join('')}</select></label>
  ${se||novo?inp('season','Temporada','','type="number" min="1"'):''}${j||fi?'':inp('progress',read(i)?'Capítulo em que parei':'Episódio em que parei','','type="number" min="0" step="any"')}${j||fi||se?'':inp('total','Total','','type="number" min="0" step="any"')}
  ${inp('score','Nota (0 a 10)','','type="number" min="0" max="10" step="0.5"')}
  ${inp('link',j?'Link para abrir o jogo':'Link de onde você '+(read(i)?'lê':'assiste'),'w6','placeholder="https://"')}
  ${j&&i.id?`<div class="w6 opj"><span>Abrir por</span><div class="linha"><b>${i.abre?/[\\/]atalhos[\\/]/.test(i.abre)?'Atalho da Área de Trabalho':esc(i.abre.split(/[\\/]/).pop()):i.link?'Link acima':'Nada escolhido'}</b><button type="button" class="bt" data-a="area" data-id="${i.id}">Escolher atalho</button>${i.abre?`<button type="button" class="lk" data-a="atira" data-id="${i.id}">Tirar</button>`:''}</div></div>`:''}
  ${j?`<label class="w6">Programa do jogo (para contar as horas)<input name="exe" list="procs" value="${esc(i.exe||'')}" placeholder="Abra o jogo e escolha na lista"><datalist id="procs"></datalist></label>`:''}
  <label class="w6">${j?'Anotações':'Onde eu parei mesmo?'}<textarea name="notes" placeholder="${j?'Build, metas, o que falta fazer':'Quem é quem e o que estava acontecendo'}">${esc(i.notes||'')}</textarea></label></div>
  ${i.id&&(se||i.kind==='anime')?'<div class="nopc"><b>Notas dos episódios</b><div id="ntf"></div></div>':''}
  ${i.id?'<div class="nopc"><b>Listas</b><div id="lsf"></div></div>':''}
  ${i.id&&!j?`<div class="nopc"><b>No seu PC</b><div id="nopc">${nopc(i)}</div></div>`:''}
  <div class="linha" style="margin-top:18px"><button class="bt p">${novo?'Adicionar':'Salvar'}</button>${novo?'':`<button type="button" class="lk" data-a="apagar" data-id="${i.id}" style="margin-left:auto">Tirar da estante</button>`}</div></div></form>`);
  const fo=$('#fic');fo._i=i;fo._cover=undefined;if(i.id){listasF(i);if($('#ntf'))notasF(i)}if(i.id&&i.local)listaPc(i);else if(i.id&&!j)tenta(async()=>{const l=await call('local_lista',{id:i.id});if(l.lista.length&&$('#fic')?._i===i&&$('#nopc')){$('#nopc').innerHTML=`<p class="mute">Veio da <button type="button" class="lk" data-a="baixados">pasta dos baixados</button>. Se quiser, <button type="button" class="lk" data-a="lpasta" data-id="${i.id}">escolha outra pasta</button>.</p><div id="larqs"></div>`;$$('#fcapa~.p').forEach(x=>x.classList.remove('p'));$('#fcapa').parentNode.insertAdjacentHTML('beforeend',`<button type="button" class="bt p" data-a="tocar" data-id="${i.id}" style="width:100%;margin-top:8px">${read(i)?'Ler do PC':'Assistir do PC'}</button>`);listaPc(i)}});
  if(j)tenta(async()=>{const l=await call('procs');if($('#procs'))$('#procs').innerHTML=l.map(p=>`<option value="${esc(p)}">`).join('')});
}
/* ---------- notas dos episodios e listas, na ficha ---------- */
let ntL=[],ntT=1,ntX=0,ntS=null,ntO=false;
const ntV=n=>ntL.find(x=>x.temp===ntT&&x.num===n)?.nota;
const ntM=()=>ntL.length?ntL.reduce((a,x)=>a+x.nota,0)/ntL.length:null;
/* quantos episodios mostrar nesta temporada */
const ntN=i=>Math.ceil(Math.max(i.kind==='serie'?seasons(i)[ntT]||0:i.total||i.latest||0,i.kind!=='serie'||ntT===i.season?i.progress:0,...ntL.filter(x=>x.temp===ntT).map(x=>x.num),0));
async function notasF(i){ntO=false;ntS=null;ntT=i.kind==='serie'?i.season:1;ntL=await call('notas',{id:i.id});ntX=Math.max(0,Math.floor((Math.min(i.progress,ntN(i))-1)/50));notasD()}
function notasAb(){ntO=!ntO;ntS=null;notasD()}
function notasD(){
  const e=$('#ntf'),i=$('#fic')?._i;if(!e||!i)return;const m=ntM(),n=ntN(i),k=Math.ceil(n/50);
  const T=i.kind==='serie'?[...new Set([...Object.keys(seasons(i)).map(Number),...ntL.map(x=>x.temp),i.season])].sort((a,b)=>a-b):[];
  e.innerHTML=`<div class="linha" style="justify-content:space-between"><span class="mute">${m==null?'Dê uma nota de 1 a 10 para cada episódio.':`Média <b style="color:var(--ink)">${n1(m)}</b> em ${pl(ntL.length,'episódio','episódios')}. <button type="button" class="lk" data-a="ntmedia">Usar na obra</button>`}</span><button type="button" class="bt" data-a="notasab" aria-expanded="${ntO}">${ntO?'Fechar':m==null?'Dar notas':'Ver as notas'}</button></div>
  ${!ntO?'':`${T.length>1||k>1?`<div class="linha" style="margin-top:12px">${T.length>1?`<select id="ntt" aria-label="Temporada" style="width:auto">${T.map(t=>`<option value="${t}" ${t===ntT?'selected':''}>Temporada ${t}</option>`).join('')}</select>`:''}${k>1?`<select id="ntx" aria-label="Episódios" style="width:auto">${[...Array(k)].map((_,x)=>`<option value="${x}" ${x===ntX?'selected':''}>${x*50+1} a ${Math.min(n,x*50+50)}</option>`).join('')}</select>`:''}</div>`:''}
  ${n?`<div class="ntg">${[...Array(Math.min(50,n-ntX*50))].map((_,x)=>{const q=ntX*50+x+1,v=ntV(q);return`<button type="button" data-a="ntep" data-n="${q}" aria-pressed="${ntS===q}" class="${v!=null?'tem':''}" aria-label="Episódio ${q}${v!=null?`, nota ${n1(v)}`:', sem nota'}"><small>${q}</small><b class="num">${v!=null?n1(v):'–'}</b></button>`}).join('')}</div>${ntS?`<div class="nte"><span>Episódio ${ntS}</span>${[1,2,3,4,5,6,7,8,9,10].map(x=>`<button type="button" data-a="ntda" data-n="${x}" aria-pressed="${ntV(ntS)===x}" aria-label="Nota ${x}">${x}</button>`).join('')}${ntV(ntS)!=null?'<button type="button" class="lk" data-a="ntda" data-n="">Tirar</button>':''}</div>`:''}`:'<p class="mute" style="margin-top:10px">Marque o primeiro episódio para dar nota.</p>'}`}`;
}
async function listasF(i){
  const l=await call('listas'),e=$('#lsf');if(!e||$('#fic')._i.id!==i.id)return;
  e.innerHTML=`${l.length?`<div class="chips" style="margin:8px 0 10px">${l.map(x=>`<button type="button" data-a="lsf" data-id="${x.id}" aria-pressed="${x.itens.includes(i.id)}">${esc(x.nome)}</button>`).join('')}</div>`:'<p class="mute" style="margin-bottom:8px">Crie uma lista e coloque esta obra nela.</p>'}<div class="linha"><input form="flsf" name="n" required maxlength="60" placeholder="Nome da lista nova" aria-label="Nome da lista nova" style="width:200px"><button form="flsf" class="bt">Criar</button></div>`;
  if(!$('#flsf'))$('#fic').insertAdjacentHTML('afterend','<form id="flsf"></form>');
}
/* ---------- arquivos da obra no PC ---------- */
const nopc=i=>i.local?`<p class="cam" title="${esc(i.local)}">${esc(i.local)}</p><div class="linha"><button type="button" class="lk" data-a="lpasta" data-id="${i.id}">Mudar pasta</button><button type="button" class="lk" data-a="larq" data-id="${i.id}">Mudar arquivo</button><button type="button" class="lk" data-a="ltira" data-id="${i.id}">Desligar</button></div><div id="larqs"><p class="mute">Lendo a pasta…</p></div>`
  :`<p class="mute">${read(i)?'Tem os capítulos baixados? Vale pasta com imagens, .cbz e .zip.':i.kind==='filme'?'Tem o filme baixado? Escolha o arquivo e assista por aqui.':'Tem os episódios baixados? Escolha a pasta e assista por aqui.'}</p><div class="linha" style="margin-top:8px">${i.kind==='filme'?'':`<button type="button" class="bt" data-a="lpasta" data-id="${i.id}">Escolher pasta</button>`}<button type="button" class="bt" data-a="larq" data-id="${i.id}">Escolher arquivo</button>${i.kind==='filme'?`<button type="button" class="lk" data-a="lpasta" data-id="${i.id}">Escolher uma pasta</button>`:''}</div>`;
async function listaPc(i){
  const e=$('#larqs');if(!e)return;let r;try{r=await call('local_lista',{id:i.id})}catch(x){e.innerHTML=`<p class="erro">${esc(x)}</p>`;return}
  const l=r.lista,ler=read(i),t=new Set(l.map(x=>x.temp).filter(x=>x!=null)).size>1;if(!l.length){e.innerHTML='<p class="mute">Não tem mais nada nessa pasta.</p>';return}
  if(!$('#larqs'))return;e.innerHTML=`<div class="arqs">${l.map((x,n)=>{const v=x.visto||x.num!=null&&i.kind!=='filme'&&(i.kind==='serie'?(x.temp??i.season)<i.season||(x.temp??i.season)===i.season&&x.num<=i.progress:x.num<=i.progress);
    return`<button type="button" class="arq ${v?'visto':''}" data-a="tocar" data-id="${i.id}" data-v="${esc(x.path)}" ${n===r.prox?'data-prox':''} title="${esc(x.nome)}"><b class="num">${x.num!=null&&i.kind!=='filme'?(t&&x.temp?`T${x.temp} · `:'')+(ler?'Cap. ':'Ep. ')+n1(x.num):esc(x.nome)}</b><small>${v?(ler?'Lido':'Visto'):x.pos>(ler?0:15)&&x.dur?(ler?`Página ${x.pos+1} de ${x.dur}`:`Faltam ${dur(x.dur-x.pos)}`):x.tipo==='fora'?'Abre em outro programa':''}</small></button>`}).join('')}</div>`;
  const p=$('[data-prox]',e);if(p)p.parentNode.scrollTop=p.offsetTop-p.parentNode.offsetTop-60;
}
async function poeLocal(id,pasta,tirar=false){
  const l=await call('local_poe',{id,pasta,tirar});if(!l)return;await loadItens();const i=item(id),n=l.length,fo=$('#fic'),d=[...new FormData(fo)],cp=fo._cover;ficha(i);for(const[k,v]of d)if($('#fic').elements[k])$('#fic').elements[k].value=v;$('#fic')._cover=cp;$('.nopc').scrollIntoView({block:'nearest'});
  aviso(tirar?'Desligado. Os arquivos continuam no seu PC.':read(i)?`Achei ${pl(n,'capítulo','capítulos')}.`:i.kind==='filme'?'Pronto, já dá para assistir por aqui.':`Achei ${pl(n,'vídeo','vídeos')}.`);
}
/* ---------- uma pasta para tudo ---------- */
let bx={pastas:[],sobra:[],ligadas:[]},bxv=false;
const bxAcha=(n,ler)=>itens.find(i=>i.kind!=='jogo'&&read(i)===ler&&(i.title===n||i.alt===n));
function janBaix(r){
  bx=r;const tem=r.pastas.length,som=r.ligadas.reduce((a,x)=>a+x.n,0);
  abre(`${cab('Pasta dos baixados')}<p>${tem?'O app olha estas pastas, liga cada arquivo à ficha certa e avisa quando chega um novo.':'Escolha a pasta onde você baixa animes, séries, filmes e mangás. O app liga cada arquivo à ficha certa e avisa quando chega um novo. Ele não move nem apaga nada.'}</p>
  ${tem?'<div style="height:14px"></div>':''}${r.pastas.map(x=>`<div class="op"><div class="cam" style="color:var(--ink)">${esc(x.pasta)}${x.existe?'':'<p>Não achei essa pasta agora. O HD está ligado?</p>'}</div><button class="lk" data-a="bxpasta" data-v="${esc(x.pasta)}">Tirar</button></div>`).join('')}
  <p style="margin-top:14px"><button class="bt ${tem?'':'p'}" data-a="bxpasta">${tem?'Juntar outra pasta':'Escolher a pasta'}</button></p>
  ${r.ligadas.length?`<h2 style="margin-top:26px">Ligadas</h2><p class="mute" style="margin-bottom:10px">${pl(r.ligadas.length,'obra','obras')}, ${pl(som,'arquivo','arquivos')}.</p><div class="bxl">${r.ligadas.map(x=>{const i=item(x.id);return i?`<button class="k-${i.kind}" data-a="ficha" data-id="${i.id}"><b>${esc(i.title)}</b><small>${pl(x.n,'arquivo','arquivos')}</small></button>`:''}).join('')}</div>`:''}
  ${r.sobra.length?`<div class="topo" style="align-items:center;margin-top:28px"><h2 style="margin:0">De qual obra é?</h2>${r.sobra.length>1?'<button class="lk" data-a="bxnaot">Ignorar todos</button>':''}</div><p class="mute" style="margin:6px 0 4px">Não tive certeza destes. Escolha a obra da sua estante uma vez, e os próximos entram sozinhos.</p>${r.sobra.slice(0,30).map(x=>{const t=item(x.talvez);return`<div class="bxs"><div><b>${esc(x.nome)}</b><small class="mute">${pl(x.n,'arquivo','arquivos')}${x.temp>1?`, temporada ${x.temp}`:''}</small></div><input list="bxd${x.ler?'l':'v'}" data-bx="${esc(x.chave)}" value="${esc(t?.title||'')}" placeholder="Obra da estante" aria-label="Obra de ${esc(x.nome)}"><button class="bt ${t?'p':''}" data-a="bxliga" data-v="${esc(x.chave)}" data-l="${x.ler?1:0}">${t?'É essa':'Ligar'}</button><button class="lk" data-a="bxadd" data-v="${esc(x.nome)}" data-l="${x.ler?1:0}">Adicionar à estante</button><button class="lk" data-a="bxnao" data-v="${esc(x.chave)}">Ignorar</button></div>`}).join('')}
  <datalist id="bxdv">${itens.filter(i=>i.kind!=='jogo'&&!read(i)).map(i=>`<option value="${esc(i.title)}">`).join('')}</datalist><datalist id="bxdl">${itens.filter(read).map(i=>`<option value="${esc(i.title)}">`).join('')}</datalist>`:''}
  ${r.ignoradas?`<p style="margin-top:18px"><button class="lk" data-a="bxvolta">Mostrar de novo o que eu ignorei</button></p>`:''}`);
}
/* ---------- status no Discord ---------- */
function discon(){abre(`${cab('Mostrar no Discord')}<p>Seus amigos veem no seu perfil o anime que você está assistindo ou o mangá que está lendo, com a capa. O Discord pede um cadastro grátis do app, feito uma vez só, na sua conta.</p>
  <ol class="passos"><li>Abra <button class="lk" data-a="url" data-v="https://discord.com/developers/applications">discord.com/developers/applications</button>, entre na sua conta e clique em <b>New Application</b>.</li><li>Dê o nome <b>Tsuzuku</b>. É ele que aparece no perfil. Se quiser, ponha o ícone também.</li><li>Na página <b>General Information</b>, copie o <b>Application ID</b> para cá.</li><li>Deixe o Discord aberto neste PC e clique em Ligar.</li></ol>
  <form id="fdisc" class="linha"><input name="i" required inputmode="numeric" placeholder="Application ID" aria-label="Application ID" value="${esc(conf.discord_id||'')}" style="flex:1"><button class="bt p">Ligar</button></form><p id="discst" class="mute" style="margin-top:12px">Esse número é público, não é senha. O app não entra na sua conta do Discord.</p>`)}
async function ligaDisc(fo){const b=$('button',fo);b.disabled=true;try{await call('discord_liga',{id:fo.i.value});conf.discord='1';conf.discord_id=fo.i.value.trim();$('#dlg').close();render();aviso('Ligado. Abra um episódio para ver no seu perfil.')}catch(e){$('#discst').innerHTML=`<span class="erro">${esc(e)}</span>`;b.disabled=false}}
/* ---------- gravação dos jogos ---------- */
let gr={},gfT=null;
const TECLAS=['Alt+F8','Alt+F9','Ctrl+Alt+C','F8','F9','F10',''],GSEG=[15,30,60,90,120,180];
const gTs=()=>JSON.parse(conf.g_teste||'{}');
const gCf=()=>({liga:conf.grava==='1',ts:gTs(),seg:+(conf.g_seg||30),q:conf.g_q||'boa',tecla:conf.g_tecla??'Alt+F8',lol:{multi:2,ace:true,roubo:true,primeiro:false,objetivo:false,...JSON.parse(conf.g_lol||'{}')}});
const gTempo=s=>s<60?`${s} segundos`:s%60?`${Math.floor(s/60)} min e ${s%60} s`:pl(s/60,'minuto','minutos');
/* a faixa no alto da página de clipes */
function gravF(){
  const g=gCf(),t=g.ts,fx=(on,h,p,b)=>`<div class="grv ${on?'on':''}">${g.liga?'<i></i>':''}<div><b>${h}</b><p>${p}</p></div>${b}</div>`,op='<button class="bt" data-a="grav">Opções</button>',nao='<button class="lk" data-a="gravn">Agora não</button>';
  if(!g.liga){
    if(t.ok===false)return conf.g_visto==='1'?'':fx(0,'A gravação não passou no teste, então deixei desligada',`${esc(t.erro)}${t.freio?` Motivo: ${esc(t.freio)}.`:''}`,`<button class="bt" data-a="gravr">Ver o relatório</button><button class="bt" data-a="gravt">Testar de novo</button>${nao}`);
    return conf.g_visto==='1'?'':fx(0,'O app pode gravar suas jogadas','Ele guarda sozinho as suas sequências no LoL e, em qualquer jogo, um atalho salva o que acabou de acontecer. Antes de valer nas partidas, ele passa por um teste de 3 minutos no Modo Treino.',`<button class="bt p" data-a="grav">Ligar a gravação</button>${nao}`)}
  const av=(gr.avisos||[]).map(a=>` ${esc(a)}`).join('');
  if(gr.testando)return fx(gr.grava,'Testando os quadros por segundo','Continue no jogo.',op);
  if(gr.grava){
    if(gr.falta>=0&&!t.ok)return fx(1,`Teste da gravação: ${gr.falta?`faltam ${gTempo(gr.falta)}`:'terminando'}`,'Jogue normalmente, com lutas e habilidades. Se pesar, ela baixa a qualidade ou desliga sozinha.'+av,op);
    return fx(1,`Gravando ${esc(gr.jogo)}`,`${g.tecla?`${g.tecla} guarda`:'O botão guarda'} os últimos ${gTempo(g.seg)}.${gr.freio&&!gr.nivel?` Baixei a qualidade porque ${esc(gr.freio)}.`:''}${av}`,`<button class="bt p" data-a="gravc">Guardar agora</button>${op}`)}
  if(gr.erro)return fx(0,'A gravação parou',esc(gr.erro),`<button class="bt" data-a="gravr">Ver o relatório</button>${op}`);
  if(!t.ok)return gr.aviso==='treino'?fx(0,'Esta partida não está sendo gravada','Falta o teste de 3 minutos, que só roda no Modo Treino do LoL.',op):fx(0,'Falta o teste de 3 minutos','Abra o Modo Treino do LoL e jogue como numa partida, com lutas. O app mede sozinho e avisa o resultado. Até lá, ele não grava partidas normais.',op);
  return fx(0,'Pronto para gravar','Começa sozinho quando a partida começar, depois do carregamento.',op);
}
const gravP=()=>{const e=$('#grv');if(e)e.innerHTML=gravF()};
function fpsT(){
  if(gfT)return`<p class="mute">${gfT}</p>`;
  const v=JSON.parse(conf.g_fps||'null');if(!v)return'';
  const d=v.perda,igual=d<=Math.max(1,v.varia);
  return`<p>${igual?`Sem diferença que dê para notar em ${esc(v.jogo)}`:`A gravação tirou ${d.toLocaleString('pt-BR',{maximumFractionDigits:1})}% em ${esc(v.jogo)}`}: ${n1(Math.round(v.com))} quadros por segundo gravando e ${n1(Math.round(v.sem))} sem gravar. Nos piores momentos, ${n1(Math.round(v.com1))} e ${n1(Math.round(v.sem1))}.</p>`;
}
/* o medidor: uma barra para cada som, para conferir antes de jogar */
let sM=null,sMt=0;
const sBar=a=>Math.max(0,Math.min(100,Math.round(100+20*Math.log10(Math.max(a,1)/32768)/60*100)));
function sonsD(){
  const e=$('#mede');if(!e)return;const b=$('[data-a=somt]');if(b)b.textContent=sM?'Parar':'Testar os sons';
  if(!sM){e.innerHTML='';return}
  const l=[...sM.sons];if(!sM.jogo)l.splice(1,0,{nome:'Jogo',aviso:'Nenhum jogo aberto'});
  const k=l.map(s=>s.nome+s.id+s.de+s.aviso).join('|')+conf.g_micid;
  if(e.dataset.k!==k){e.dataset.k=k;const sub={Jogo:'Só o jogo','Som do PC':'Tudo o que sai em '};
    e.innerHTML=l.map(s=>{const m=s.nome==='Microfone',us=m&&conf.g_micid===s.id;return`<div class="sm"><div><b>${m?esc(s.de||'Microfone'):s.nome}</b><span>${esc(s.aviso||(s.nome==='Som do PC'?sub[s.nome]+s.de:m?us?'Escolhido':'Fale para ver a barra mexer':s.nome==='Jogo'?sub.Jogo:'Aberto'))}</span></div><progress max="100" value="0" aria-label="Volume de ${esc(m?s.de:s.nome)}"></progress>${m?`<button class="bt" data-a="micu" data-v="${esc(s.id)}" ${us?'disabled':''}>${us?'Em uso':'Usar'}</button>`:'<span></span>'}</div>`}).join('')}
  $$('#mede progress').forEach((p,i)=>p.value=Math.max(sBar(l[i].alto||0),p.value-6));
}
async function somPara(){if(sM||sMt){sM=null;sMt=0;sonsD();await call('grava_mede',{liga:false})}}
async function gravJ(){
  const y=$('#dlg').open&&$('#mede')?$('#dlg').scrollTop:0;
  gr=await call('grava_estado');const mics=await call('grava_mics').catch(()=>[]),mi=conf.g_micid||'';const g=gCf(),L=g.lol,op=(t,p,c)=>`<div class="op"><div><b>${t}</b>${p?`<p>${p}</p>`:''}</div>${c}</div>`;
  const ck=(k,on,l)=>`<input type="checkbox" data-g="${k}" aria-label="${l}" ${on?'checked':''}>`,sel=(k,o,v,l)=>`<select data-g="${k}" style="width:auto" aria-label="${l}">${o.map(([a,b])=>`<option value="${a}" ${String(a)===String(v)?'selected':''}>${b}</option>`).join('')}</select>`,lk=(k,t)=>`<label class="linha"><input type="checkbox" data-gl="${k}" ${L[k]?'checked':''}> ${t}</label>`;
  abre(`${cab('Gravar meus jogos')}
  ${op('Gravar enquanto eu jogo','Os últimos momentos ficam só na memória do PC. Um arquivo só é criado quando sai um clipe.',ck('grava',g.liga,'Gravar enquanto eu jogo'))}
  <div ${g.liga?'':'hidden'}>
  ${op('Teste de 3 minutos',g.ts.ok?`Passou ${dataC(g.ts.quando).toLowerCase()}${g.ts.leve?', em 720p a 30 quadros. Na qualidade maior ela pesou.':'.'}`:'Falta fazer, no Modo Treino do LoL. Até lá, partidas normais não são gravadas.',g.ts.ok?'<button class="bt" data-a="gravt">Testar de novo</button>':'')}
  ${op('Atalho para guardar','Funciona dentro do jogo. Um toque curto avisa que salvou.',sel('g_tecla',[...new Set([...TECLAS,g.tecla])].map(k=>[k,k||'Nenhum']),g.tecla,'Atalho'))}
  ${op('Quanto tempo guardar','',sel('g_seg',GSEG.map(x=>[x,gTempo(x)]),g.seg,'Tempo do clipe'))}
  ${op('Qualidade',`Enquanto grava, usa perto de ${n1(Math.round(({leve:1,boa:2,alta:3.75}[g.q]+.95)*(Math.max(g.seg,90)+15)/10)*10)} MB de memória.`,sel('g_q',[['leve','720p, mais leve'],['boa','1080p'],['alta','1440p, mais pesado']],g.q,'Qualidade'))}
  <h2>Som</h2>
  ${op('O que entra no clipe',conf.g_pc==='0'?'Música, navegador e notificações ficam de fora. O Discord e o TeamSpeak dependem de o Windows separar o som deles.':'O jogo, o Discord, o TeamSpeak, a música e as notificações.',sel('g_pc',[['1','Tudo o que sai no meu fone'],['0','Só o jogo e a conversa']],conf.g_pc==='0'?'0':'1','O que entra no clipe'))}
  ${op('Meu microfone',mi&&!mics.some(m=>m.id===mi)?'O que você escolheu está desligado. Enquanto isso, uso o padrão do Windows.':mi?'Vai também numa faixa separada, para você tirar na edição se quiser.':'No automático, uso o mesmo que o Discord ou o TeamSpeak estiver usando. Vai também numa faixa separada.',ck('g_mic',conf.g_mic!=='0','Gravar o microfone'))}
  <div class="op" ${conf.g_mic==='0'?'hidden':''}><div><b>Qual microfone</b></div>${sel('g_micid',[['','Automático'],...mics.map(m=>[m.id,esc(m.nome)]),...(mi&&!mics.some(m=>m.id===mi)?[[mi,'O escolhido (desligado)']]:[])],mi,'Qual microfone')}</div>
  ${op('Faixas do Discord e do TeamSpeak','Cada um numa faixa separada, quando o Windows entrega o som deles.',ck('g_voz',conf.g_voz!=='0','Separar a conversa'))}
  <div class="op"><div><b>Conferir antes de jogar</b><p>Fale, toque uma música ou entre numa chamada: a barra de cada som precisa mexer.</p></div><button class="bt" data-a="somt">${sM?'Parar':'Testar os sons'}</button></div><div id="mede"></div>
  ${op('Som quando salvar','',ck('g_som',conf.g_som!=='0','Som quando salvar'))}
  <h2>League of Legends</h2><p class="mute" style="margin-bottom:12px">O próprio jogo conta para o app o que você fez. Lances seguidos viram um clipe só, e só entram as suas jogadas.</p>
  ${op('Sequência de abates','',`<select data-gl="multi" style="width:auto" aria-label="Sequência de abates">${[[2,'Double kill ou mais'],[3,'Triple kill ou mais'],[4,'Quadra kill ou mais'],[5,'Só penta kill'],[0,'Não clipar']].map(([a,b])=>`<option value="${a}" ${a===L.multi?'selected':''}>${b}</option>`).join('')}</select>`)}
  <div class="linha" style="gap:12px 22px;padding:14px 0;border-top:1px solid var(--line)">${lk('ace','Ace do meu time')}${lk('roubo','Barão ou dragão roubado')}${lk('objetivo','Todo barão e dragão que eu pegar')}${lk('primeiro','First blood')}</div>
  <h2>Outros jogos</h2>
  ${op('Separar os “talvez”','Quando o jogo fica barulhento e você grita junto, o app guarda o momento na aba Talvez para você decidir. Precisa do microfone.',ck('g_talvez',conf.g_talvez!=='0','Separar os talvez'))}
  <h2>Isso pesa no meu jogo?</h2><p class="mute">A gravação começa em 720p e só sobe para a qualidade escolhida se o PC estiver folgado. Se pesar por 3 segundos, ela baixa; se continuar, desliga até a próxima partida.</p><p class="mute" style="margin-top:8px">Para ver os números, entre numa partida de treino, clique em Contar quadros e volte para o jogo. Em pouco mais de um minuto o app compara gravando e sem gravar. O Windows pede sua permissão.</p>
  <div class="linha" style="margin-top:12px"><button class="bt" data-a="gravf" ${gfT||!g.ts.ok?'disabled':''}>Contar quadros</button><button class="bt" data-a="gravr">Ver o relatório</button></div><div id="fpsr" style="margin-top:12px">${fpsT()}</div>
  <p class="mute" style="margin-top:22px;font-size:14px">Se a Repetição Instantânea do NVIDIA App estiver ligada, desligue lá: os dois gravando ao mesmo tempo pesam mais.${gr.grava?` Agora: ${gr.tam?.[1]}p com ${esc(gr.quem)}.`:''}</p></div>`);
  $('#dlg').scrollTop=y;
}
/* ---------- clipes ---------- */
let cl={clipes:[],fontes:[]},cj='',cf='',cq='',cn=60,cs=null,escm=false;const esco=new Set();const minis=new Map();
const dataC=t=>{const d=new Date(t*1000),h=new Date();h.setHours(0,0,0,0);const n=Math.floor((h-new Date(d).setHours(0,0,0,0))/864e5+.5),hr=d.toLocaleTimeString('pt-BR',{hour:'2-digit',minute:'2-digit'});return(n===0?'Hoje':n===1?'Ontem':d.toLocaleDateString('pt-BR',{day:'numeric',month:'long',...(d.getFullYear()!==h.getFullYear()?{year:'numeric'}:{})}))+', '+hr};
const relogio=s=>{s=Math.round(s);const m=Math.floor(s/60);return`${m>=60?Math.floor(m/60)+':'+String(m%60).padStart(2,'0'):m}:${String(s%60).padStart(2,'0')}`};
const noDia=c=>c.jogo===cs.titulo&&c.ts>=cs.ini-30&&c.ts<=cs.fim+600&&c.fonte!=='tsuzuku';
const nomeFonte=c=>c.fonte==='nvidia'?'NVIDIA App':c.fonte==='discord'?'Discord':cl.fontes.find(f=>f.id===c.fonte)?.nome||'';
const mb=b=>b>=1e9?`${(b/1e9).toLocaleString('pt-BR',{maximumFractionDigits:1})} GB`:`${n1(b/1e6)} MB`;
const soma=l=>l.reduce((a,c)=>a+c.tam,0);
const ESTRELA='<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2.500l2.900 6.200 6.800.8-5 4.700 1.300 6.700-6-3.300-6 3.300 1.300-6.700-5-4.700 6.800-.8z"/></svg>';
const clip=(c,n)=>`<article class="clip" data-c="${n}" ${esco.has(c.path)?'data-on':''}><div class="cx"><button class="cv" data-a="clip" data-n="${n}" aria-label="${escm?'Escolher':'Assistir'} ${esc(c.titulo||dataC(c.ts))}" ${escm?`aria-pressed="${esco.has(c.path)}"`:''}><span class="cm" data-m="${n}">${glifo('filme')}</span><span class="cd num"></span></button><button class="fv" data-a="fav" data-n="${n}" aria-pressed="${!!c.fav}" aria-label="Favorito" title="${c.fav?'Tirar dos favoritos':'Guardar nos favoritos'}">${ESTRELA}</button></div><div class="ci"><div><b title="${esc(c.titulo||'')}">${esc(c.titulo||dataC(c.ts))}</b><small class="mute">${c.titulo?dataC(c.ts):esc(nomeFonte(c))} · ${mb(c.tam)}</small></div>${c.tipo==='talvez'?`<button class="lk" data-a="cfica" data-n="${n}">Ficar</button>`:''}<button class="lk" data-a="clipmais" data-n="${n}" aria-label="Mais opções do clipe">Mais</button></div></article>`;
const semAc=t=>t.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g,'');
/* o que aparece agora, com os filtros: pares [clipe, posicao] */
function clipsV(){const q=semAc(cq.trim()).split(/\s+/).filter(Boolean);return cl.clipes.map((c,n)=>[c,n]).filter(([c])=>(!cj||c.jogo===cj)&&(!cs||noDia(c))&&(cf==='talvez'?c.tipo==='talvez':c.tipo!=='talvez'&&(!cf||(cf==='fav'?c.fav:c.fonte===cf)))&&(!q.length||(t=>q.every(x=>t.includes(x)))(semAc([c.titulo,c.nome,c.jogo,dataC(c.ts),new Date(c.ts*1000).toLocaleDateString('pt-BR')].filter(Boolean).join(' ')))))}
function clipsG(){
  const l=clipsV(),t=`<p class="mute" style="margin-bottom:16px">${cf==='talvez'?'O app não teve certeza destes. Fique com os que valem e mande os outros para a Lixeira. ':''}${pl(l.length,'clipe','clipes')}, ${mb(soma(l.map(x=>x[0])))}</p>`;
  if(!l.length)return'<p class="mute">Nenhum clipe com esse filtro.</p>';
  if(cj||cs||cq.trim()||cf==='fav'||cf==='talvez')return`${t}<div class="clips">${l.slice(0,cn).map(x=>clip(...x)).join('')}</div>${l.length>cn?'<p style="margin-top:22px"><button class="bt" data-a="cmais">Mostrar mais</button></p>':''}`;
  const por=new Map();l.forEach(x=>{if(!por.has(x[0].jogo))por.set(x[0].jogo,[]);por.get(x[0].jogo).push(x)});
  const arte=g=>{const i=itens.find(x=>x.kind==='jogo'&&x.title===g);return i?mini(i,'jogo'):`<span class="im"><span class="semimg">${glifo('jogo')}</span></span>`};
  return t+[...por].map(([g,l])=>`<section class="sj"><header>${arte(g)}<h2>${esc(g)}</h2><button class="lk" data-a="cj" data-v="${esc(g)}">${l.length>4?`Ver os ${n1(l.length)}`:'Abrir'}</button></header><div class="clips um">${l.slice(0,4).map(x=>clip(...x)).join('')}</div></section>`).join('');
}
function desClips(){const g=$('#cg');if(!g)return;g.innerHTML=clipsG();$$('.cm',g).forEach(x=>olho.observe(x));barraC()}
/* escolher varios */
const escol=()=>cl.clipes.filter(c=>esco.has(c.path));
function barraC(){
  const e=$('#barra');if(!e)return;$('#main').classList.toggle('escm',escm);if(!escm){e.innerHTML='';return}
  const l=escol(),n=l.length,d=n?'':'disabled';e.innerHTML=`<div class="barrac"><b>${n?`${pl(n,'escolhido','escolhidos')}, ${mb(soma(l))}`:'Clique nos clipes que você quer'}</b><button class="bt" data-a="escfav" ${d}>Guardar nos favoritos</button><button class="bt" data-a="juntar" ${n>1?'':'disabled'}>Juntar num vídeo</button><button class="bt" data-a="encolhe" ${d}>Diminuir</button><button class="bt" data-a="apagac" ${d}>Mandar para a Lixeira</button><button class="lk" data-a="escolher">Cancelar</button></div>`;
}
function alterna(b){const c=cl.clipes[b.dataset.n],on=!esco.delete(c.path);if(on)esco.add(c.path);b.closest('.clip').toggleAttribute('data-on',on);b.setAttribute('aria-pressed',on);barraC()}
const IDADE={d7:'Mais de 1 semana',d30:'Mais de 1 mês',d90:'Mais de 3 meses',d0:'Todos'};let idade='d30';
const velhos=()=>cl.clipes.filter(c=>(!cj||c.jogo===cj)&&!c.fav&&!c.titulo&&c.fonte!=='tsuzuku'&&(d=>!d||c.ts<seg()-d*86400)(+idade.slice(1)));
function espaco(){
  const t=cl.clipes.filter(c=>!cj||c.jogo===cj),g=t.filter(c=>c.fav||c.titulo||c.fonte==='tsuzuku');
  abre(`${cab('Liberar espaço')}<p>${cj?`Os clipes de ${esc(cj)}`:'Os seus clipes'} ocupam <b>${mb(soma(t))}</b>.${g.length?` Os favoritos, os que têm nome e os seus cortes ficam de fora: ${mb(soma(g))}.`:' Marque com a estrela os que você quer guardar, e eles ficam de fora.'}</p>
  ${(n=>n?`<div class="op" style="margin-top:14px"><div><b>${pl(n,'jogada gravada duas vezes','jogadas gravadas duas vezes')}</b><p>Pelo NVIDIA App e pelo Discord, quase na mesma hora.</p></div><button class="bt" data-a="repetidos">Ver os repetidos</button></div>`:'')(pares().length)}
  <h2 style="margin-top:20px">Quais eu separo?</h2>${chips(IDADE,idade,'idade')}<div id="esps" style="margin-top:16px"></div>`);espacoN();
}
function espacoN(){const l=velhos();$('#esps').innerHTML=l.length?`<p style="margin-bottom:14px">${pl(l.length,'clipe','clipes')}, ${mb(soma(l))}.</p><button class="bt p" data-a="separa">Separar e me mostrar</button><p class="mute" style="margin-top:12px">Nada muda agora. Você confere a lista e escolhe entre diminuir os clipes ou mandar para a Lixeira.</p>`:'<p class="mute">Nenhum clipe com essa idade.</p>'}
/* repetidos: dois programas gravaram a mesma jogada, com no maximo 25 s de diferenca */
function pares(){
  const l=cl.clipes.filter(c=>c.fonte!=='tsuzuku'&&(!cj||c.jogo===cj)).sort((a,b)=>a.ts-b.ts),u=new Set(),v=[];
  l.forEach((a,i)=>{if(u.has(a.path))return;for(let k=i+1;k<l.length&&l[k].ts-a.ts<=25;k++){const b=l[k];if(b.fonte!==a.fonte&&b.jogo===a.jogo&&!u.has(b.path)){u.add(a.path);u.add(b.path);v.push([a,b]);break}}});return v.reverse();
}
let rpE=new Map();
function repetidos(){
  const v=pares(),lado=(c,k,n)=>`<div class="rpl"><div class="cx"><button class="cv" data-a="clip" data-n="${cl.clipes.indexOf(c)}" aria-label="Assistir o do ${esc(nomeFonte(c))}"><span class="cm" data-m="${cl.clipes.indexOf(c)}">${glifo('filme')}</span><span class="cd num"></span></button></div><b>${esc(nomeFonte(c))}</b><small class="mute">${mb(c.tam)}${c.fav?', favorito':''}${c.titulo?`, ${esc(c.titulo)}`:''}</small><button class="bt" data-a="rpfica" data-n="${n}" data-v="${k}" aria-pressed="${rpE.get(v[n][0].path)===k}">Ficar com este</button></div>`;
  const m=v.filter(p=>rpE.has(p[0].path)).length;
  abre(`${cab('Clipes repetidos')}<p class="mute">Escolha com qual dos dois você fica. O outro vai para a Lixeira quando você confirmar. Se forem jogadas diferentes, é só não escolher.</p><div class="rps">${v.slice(0,40).map((p,n)=>`<div><p><b>${esc(p[0].jogo)}</b> <span class="mute">${dataC(p[0].ts)}</span></p><div class="rp">${lado(p[0],0,n)}${lado(p[1],1,n)}</div></div>`).join('')||'<p>Nenhum clipe repetido.</p>'}</div>
  <div class="linha" style="margin-top:18px"><button class="bt p" data-a="rpvai" ${m?'':'disabled'}>${m?`Mandar ${pl(m,'repetido','repetidos')} para a Lixeira`:'Escolha com qual ficar'}</button></div>`);$$('#dlg .cm').forEach(x=>olho2.observe(x));
}
/* diminuir */
let dmL=[],dmQ='bom';
const QD={bom:['Bom','1080p, uns 27 MB por minuto',3730],menor:['Menor','720p, uns 16 MB por minuto',2130]};
function encolhe(){
  dmL=escol();const dur_=c=>minis.get(c.path)?.dur||60,est=k=>dmL.reduce((a,c)=>a+Math.max(0,c.tam-Math.min(c.tam,dur_(c)*QD[k][2]*125)),0);
  abre(`${cab('Diminuir clipes')}<p>${pl(dmL.length,'clipe','clipes')}, ${mb(soma(dmL))}. O app refaz cada um num tamanho menor, no mesmo lugar e com o mesmo nome. A imagem perde um pouco.</p>
  <div class="qds">${Object.entries(QD).map(([k,[t,x]])=>`<button data-a="dmq" data-v="${k}" aria-pressed="${dmQ===k}"><b>${t}</b><small>${x}</small><small>Libera uns ${mb(est(k))}</small></button>`).join('')}</div>
  <p class="mute" style="margin-top:14px">Os originais vão para a Lixeira, e o espaço só fica livre quando você esvaziar ela. Se o resultado não valer a pena, o clipe fica como está. Dá para continuar usando o app, e com um jogo aberto ele espera.</p><p style="margin-top:18px"><button class="bt p" data-a="dmvai">Diminuir</button></p>`);
}
function faixaD(x){const e=$('#tarefa');e.innerHTML=x?`<div class="up"><span>Diminuindo os clipes: ${n1(x.i+1)} de ${n1(x.de)}${x.livre?`, ${mb(x.livre)} a menos`:''}</span><progress max="100" value="${(x.i*100+x.pct)/x.de}"></progress><button data-a="jpara">Parar</button></div>`:''}
/* juntar */
let jl=[],jq='d20',jm={pe:'',passa:'escuro',musica:null,vol:35,jogo:100,desde:0};
const TAM={d20:'Discord grátis, até 20 MB',d50:'Nitro Basic, até 50 MB',d0:'Boa qualidade, sem limite'};
const FORM={'':'Deitado',corta:'Em pé, o meio da tela',inteiro:'Em pé, a tela toda'},PASSA={'':'Direto',escuro:'Escurecendo',claro:'Com clarão'};
const faixaR=(k,t,v)=>`<label class="fx"><span>${t}</span><input type="range" min="0" max="100" value="${v}" data-j="${k}"><output>${v}%</output></label>`;
async function juntar(){
  jl=escol().sort((a,b)=>a.ts-b.ts).map(c=>({c,de:0,ate:0,dur:minis.get(c.path)?.dur||0,on:false}));const js=new Set(jl.map(x=>x.c.jogo));
  abre(`${cab('Juntar num vídeo')}<p class="mute">Mude a ordem e, se quiser, use só um pedaço de cada clipe.</p><div id="jl" class="jl"></div><p id="jt" class="mute" style="margin-top:10px"></p>
  <form id="fj"><h2>Formato</h2>${chips(FORM,jm.pe,'jpe')}<h2>Passagem de um para o outro</h2>${chips(PASSA,jm.passa,'jpa')}<h2>Música de fundo</h2><div id="jmu"></div>
  <h2>Tamanho</h2>${chips(TAM,jq,'jq')}<label style="display:block;margin-top:16px">Nome<input name="n" maxlength="90" value="${esc(js.size===1?`Melhores de ${[...js][0]}`:'Montagem')}" required></label><p style="margin-top:14px"><button class="bt p">Juntar</button></p></form><div id="jp"></div>`);listaJ();musJ();
  for(const x of jl)if(!x.dur){x.dur=await call('duracao',{path:x.c.path}).catch(()=>0);if(!$('#jl'))return;listaJ()}
}
const jFim=x=>x.ate||x.dur;
function totJ(){const e=$('#jt');if(e)e.textContent=jl.every(x=>x.dur)?`O vídeo fica com ${relogio(jl.reduce((a,x)=>a+jFim(x)-x.de,0))}.`:''}
function musJ(){const e=$('#jmu');e.innerHTML=jm.musica?`<div class="linha"><b style="flex:1;min-width:160px;overflow-wrap:anywhere">${esc(jm.musica.split(/[\\/]/).pop())}</b><button type="button" class="bt" data-a="jmus">Trocar</button><button type="button" class="lk" data-a="jmtira">Tirar</button></div>${faixaR('vol','Volume da música',jm.vol)}${faixaR('jogo','Volume do jogo',jm.jogo)}<label class="fx"><span>Começar a música em</span><input type="number" min="0" step="1" value="${jm.desde}" data-j="desde" style="width:90px;flex:none"><output>segundos</output></label>`:'<button type="button" class="bt" data-a="jmus">Escolher uma música do PC</button>'}
function listaJ(){
  $('#jl').innerHTML=jl.map((x,i)=>`<div class="jlx"><div class="jli"><span class="num">${i+1}</span><span class="jm">${minis.get(x.c.path)?.img?`<img src="${minis.get(x.c.path).img}" alt="">`:''}</span><div><b>${esc(x.c.titulo||dataC(x.c.ts))}</b><small class="mute">${x.de||x.ate?`De ${relogio(x.de)} até ${relogio(jFim(x))}`:x.dur?`Inteiro, ${relogio(x.dur)}`:esc(x.c.jogo)}</small></div><button type="button" class="bt" data-a="jped" data-n="${i}" aria-expanded="${x.on}">Pedaço</button><button type="button" class="bt" data-a="jsobe" data-n="${i}" ${i?'':'disabled'} aria-label="Subir">↑</button><button type="button" class="bt" data-a="jdesce" data-n="${i}" ${i<jl.length-1?'':'disabled'} aria-label="Descer">↓</button></div>
  ${x.on&&x.dur?`<div class="jpd"><span class="jq" id="jq${i}"></span><div>${[['de','Começo',x.de],['ate','Fim',jFim(x)]].map(([k,t,v])=>`<label class="fx"><span>${t}</span><input type="range" min="0" max="${x.dur}" step="0.1" value="${v}" data-jp="${k}" data-n="${i}"><output>${relogio(v)}</output></label>`).join('')}</div></div>`:''}</div>`).join('');totJ();
}
let qdT,qdN=0;
function quadroJ(i,t){clearTimeout(qdT);const n=++qdN;qdT=setTimeout(async()=>{const u=await call('quadro',{path:jl[i].c.path,t:Math.min(t,jl[i].dur-.2)}).catch(()=>null),e=$('#jq'+i);if(u&&e&&n===qdN)e.innerHTML=`<img src="${u}" alt="">`},140)}
function mexeJ(e){
  const x=jl[e.dataset.n],k=e.dataset.jp;let v=+e.value;
  if(k==='de'){v=Math.min(v,jFim(x)-.5);x.de=v}else{v=Math.max(v,x.de+.5);x.ate=v>=x.dur-.05?0:v}
  e.value=v;e.nextElementSibling.textContent=relogio(v);$('.jli small',e.closest('.jlx')).textContent=x.de||x.ate?`De ${relogio(x.de)} até ${relogio(jFim(x))}`:`Inteiro, ${relogio(x.dur)}`;totJ();quadroJ(e.dataset.n,v);
}
async function fazJuntar(fo){
  const js=new Set(jl.map(x=>x.c.jogo)),b=$('button.p',fo);b.disabled=true;$('#jp').innerHTML='<div class="prog"><i><u></u></i><span>Começando…</span><button class="lk" data-a="jpara">Cancelar</button></div>';$('#jp').scrollIntoView({block:'nearest'});
  try{const v=await call('corta',{partes:jl.map(x=>({path:x.c.path,de:x.de,ate:x.ate})),limite:+jq.slice(1),mudo:false,mont:{pe:jm.pe,passa:jm.passa,musica:jm.musica,desde:+jm.desde||0,vol:jm.vol/100,jogo:jm.jogo/100},nome:fo.n.value,jogo:js.size===1?[...js][0]:'Montagens'});
    escm=false;esco.clear();await render();if($('#jp'))$('#jp').innerHTML=pronto(v)}
  catch(e){if($('#jp'))$('#jp').innerHTML=e==='Cancelado.'?'':`<p class="erro">${esc(e)}</p>`}finally{b.disabled=false;$('#jp')?.scrollIntoView({block:'nearest'})}
}
const pronto=v=>`<div class="feito"><b>Pronto, ${mb(v.tam)}.</b> ${v.copiou?'Já copiei: é só dar Ctrl+V na conversa do Discord.':''}<div class="linha" style="margin-top:12px"><button class="bt p" data-a="vevideo" data-v="${esc(v.path)}">Assistir</button><button class="bt" data-a="carq" data-v="${esc(v.path)}">Mostrar na pasta</button></div></div>`;
function poeMini(e,r){if(r?.img)e.innerHTML=`<img src="${r.img}" alt="">`;if(r?.dur)e.nextElementSibling.textContent=relogio(r.dur)}
const fila=[];let ocup=0;
/* a que esta na tela vem primeiro; depois, a mais perto dela */
function perto(){let k=0,m=1e9;fila.forEach((e,i)=>{const r=e.isConnected?e.getBoundingClientRect():null,x=r?(r.bottom<0?-r.bottom:Math.max(0,r.top-innerHeight)):-1;if(x<m){m=x;k=i}});return fila.splice(k,1)[0]}
function puxa(){while(ocup<4&&fila.length){const e=perto(),c=cl.clipes[e.dataset.m];if(!e.isConnected||!c)continue;ocup++;call('miniatura',{path:c.path}).then(r=>{if(r?.img)minis.set(c.path,r);poeMini(e,r)}).catch(()=>{}).finally(()=>{ocup--;puxa()})}}
const olho=new IntersectionObserver(l=>{for(const x of l)if(x.isIntersecting){olho.unobserve(x.target);const c=cl.clipes[x.target.dataset.m],r=c&&minis.get(c.path);if(r)poeMini(x.target,r);else{fila.push(x.target);puxa()}}},{root:$('#main'),rootMargin:'1200px'});
/* as miniaturas de dentro da janela */
const olho2=new IntersectionObserver(l=>{for(const x of l)if(x.isIntersecting){olho2.unobserve(x.target);const c=cl.clipes[x.target.dataset.m],r=c&&minis.get(c.path);if(r)poeMini(x.target,r);else{fila.push(x.target);puxa()}}});
const pastas=()=>abre(`${cab('Pastas dos clipes')}<p class="mute">Se você mudou onde os clipes são salvos, escolha a pasta aqui.</p>${cl.fontes.map(x=>{const ex=!['nvidia','discord','tsuzuku'].includes(x.id);return`<div class="op"><div><b>${esc(x.nome)}</b><p class="cam">${x.pasta?esc(x.pasta)+(x.existe?x.auto?x.id==='tsuzuku'?'':' (achei sozinho)':'':x.id==='tsuzuku'?' (eu crio no primeiro corte)':' (não achei essa pasta agora)'):'Não achei a pasta. Escolha onde ficam.'}</p></div><div class="linha" style="flex-wrap:nowrap">${!x.auto?`<button class="lk" data-a="cptira" data-id="${ex?'extra':x.id}" data-v="${esc(x.pasta||'')}">${ex?'Tirar':'Voltar ao automático'}</button>`:''}${ex?'':`<button class="bt" data-a="cpasta" data-id="${x.id}">${x.pasta?'Mudar':'Escolher'}</button>`}</div></div>`}).join('')}<p style="margin-top:18px"><button class="bt" data-a="cpasta" data-id="extra">Juntar outra pasta</button></p>`);
const nomesJ=()=>[...new Set([...cl.clipes.map(c=>c.jogo),...itens.filter(i=>i.kind==='jogo').map(i=>i.title)])].filter(x=>x!=='Outros').sort((a,b)=>a.localeCompare(b));
const pedeJogo=(t,p,v,k)=>{abre(`${cab(t)}<p class="mute">${p}</p><form id="fcj" class="linha" style="margin-top:14px" data-k="${k}" data-v="${esc(v)}"><input name="j" list="lcj" required autofocus autocomplete="off" placeholder="Nome do jogo" aria-label="Nome do jogo" style="flex:1"><datalist id="lcj">${nomesJ().map(x=>`<option value="${esc(x)}">`).join('')}</datalist><button class="bt p">Salvar</button></form>`);$('#fcj input').focus()};

async function salvaFicha(fo){
  const i=fo._i,d=Object.fromEntries(new FormData(fo)),o={};
  for(const k of['title','kind','status','link','notes','exe'])if(k in d)o[k]=d[k].trim()||null;
  for(const k of['season','progress','total','score'])if(k in d){const v=d[k]===''?null:+d[k];o[k]=v}
  if('season'in o)o.season??=1;if('progress'in o)o.progress??=0;
  if(o.link&&!/^(https?|steam|com\.epicgames\.launcher|battlenet):\/\//i.test(o.link))o.link='https://'+o.link;
  if(fo._cover!==undefined)o.cover=fo._cover;
  if(!i.id){o.kind??=i.kind;await call('save_item',{item:o})}
  else{
    // mudou o progresso na mao: entra no historico tambem
    if(o.progress!=null&&(o.progress!==i.progress||(o.season??i.season)!==i.season)){
      let a=o.progress-i.progress;
      if(i.kind==='serie'&&o.season!==i.season){const s=seasons(i),pos=(t,p)=>{let n=p;for(let k=1;k<t;k++)n+=s[k]||0;return n};a=pos(o.season,o.progress)-pos(i.season,i.progress)}
      await call('bump',{id:i.id,season:o.season??i.season,progress:o.progress,amount:a,status:o.status||i.status});
      delete o.progress;delete o.season;
    }
    await call('save_item',{item:{id:i.id,...o}});
  }
  $('#dlg').close();await loadItens();render();aviso(i.id?'Salvo.':`${o.title} entrou na estante.`);
}
async function reduz(file,larg=480){
  let im;try{im=await createImageBitmap(file)}catch{throw'Não consegui abrir essa imagem. Tente JPG, PNG ou WebP.'}
  const k=Math.min(1,larg/im.width),c=document.createElement('canvas');c.width=im.width*k;c.height=im.height*k;
  c.getContext('2d').drawImage(im,0,0,c.width,c.height);const j=c.toDataURL('image/webp',.86);return j.startsWith('data:image/webp')?j:c.toDataURL('image/png');
}

function mostraTel(q){const e=$('#telqr');if(e)e.innerHTML=q?`<div class="qr"><div class="qrc">${q.svg}</div><div><p>Aponte a câmera do celular para o código. Depois, no menu do navegador, use <b>Adicionar à tela inicial</b>.</p><p class="mute" style="margin-top:8px">${esc(q.url)}</p><p style="margin-top:8px"><button class="lk" data-a="teltroca">Trocar o código</button> <span class="mute">e desligar os celulares que já entraram</span></p></div></div>`:''}
/* ---------- listas de fora ---------- */
function malu(){abre(`${cab('Trazer do MyAnimeList')}<p>Escreva o seu nome de usuário. Seus animes, mangás e manhuas entram na estante com capa, episódio e nota. Não precisa de senha.</p>
  <form class="linha" data-l="mal" style="margin-top:16px"><input name="u" required autofocus placeholder="Seu usuário" aria-label="Usuário do MyAnimeList" autocomplete="off" spellcheck="false" style="flex:1"><button class="bt p">Trazer</button></form>
  <p class="mute" style="margin-top:14px">A lista precisa estar pública. Lista grande pode levar um minuto. <button class="lk" data-a="ir-anilist">A minha é privada, ou uso o AniList</button></p>`)}
async function trouxe(p){const r=await p;conf=await call('settings');await loadItens();if($('#dlg').open){$('#dlg').close();Object.assign(f,{kind:'',q:''});f.st={animes:'',mangas:'',filmes:''};if(!ABA[pag])await vai('animes')}await render();aviso(r.novos?`${pl(r.novos,'obra entrou','obras entraram')} na estante.`:r.total?'Tudo dessa lista já estava na estante.':'Essa lista está vazia.')}
/* arquivo exportado do MyAnimeList (.xml ou .xml.gz) */
async function leMal(file){
  const b=new Uint8Array(await file.arrayBuffer()),gz=b[0]===31&&b[1]===139;
  const x=await(gz?new Response(new Blob([b]).stream().pipeThrough(new DecompressionStream('gzip'))):new Response(b)).text();
  const d=new DOMParser().parseFromString(x,'text/xml'),l=[...d.querySelectorAll('myanimelist > anime, myanimelist > manga')];
  if(d.querySelector('parsererror')||!l.length)throw'Esse arquivo não parece uma lista exportada do MyAnimeList.';
  const S={'watching':1,'reading':1,'completed':2,'on-hold':3,'dropped':4};
  return l.map(e=>{const m=e.tagName==='manga',g=n=>e.querySelector(n)?.textContent.trim()||'',st=g('my_status');
    return{manga:m,id:+g(m?'manga_mangadb_id':'series_animedb_id')||0,title:g(m?'manga_title':'series_title'),tipo:g('series_type'),total:+g(m?'manga_chapters':'series_episodes')||0,progress:+g(m?'my_read_chapters':'my_watched_episodes')||0,score:+g('my_score')||0,status:S[st.toLowerCase()]||+st||6,fim:g('my_finish_date')}});
}

/* ---------- trocar imagem ---------- */
let im=null,ni=0;
/* o: {tipo, q, artist, exe, tem} ; fim(url|null) grava. null = voltar para a automatica */
function trocar(o,fim){
  im={o,fim};const d=$('#dlg2');
  d.innerHTML=`<div class="dl"><div class="topo"><h1>Trocar imagem</h1><button class="fechar" data-a="fecha2" aria-label="Fechar">×</button></div>
  <form id="ibus" class="linha"><input name="q" value="${esc(o.q)}" aria-label="O que buscar" style="flex:1"><button class="bt p">Buscar</button></form><div id="ires"></div>
  <div class="ou"><div class="linha"><label class="bt" style="cursor:pointer">Escolher do computador<input type="file" id="iarq" accept="image/*" style="position:absolute;opacity:0;width:1px;height:1px;min-height:0;padding:0"></label>
  ${o.exe?'<button class="bt" data-a="iexe">Usar o ícone do programa</button>':''}${o.tem?'<button class="lk" data-a="ilimpa">Voltar para a automática</button>':''}</div>
  <form id="iurl" class="linha" style="margin-top:12px"><input name="u" required placeholder="Ou cole um endereço de imagem (https://)" aria-label="Endereço da imagem" style="flex:1"><button class="bt">Usar</button></form>
  <p class="mute" style="margin-top:12px;font-size:14px">Também dá para copiar uma imagem em qualquer lugar e apertar Ctrl+V aqui.</p></div></div>`;
  d.append(AV);d.showModal();if(o.q)buscaImg();
}
async function buscaImg(){
  const q=$('#ibus input').value.trim(),eu=++ni,r=$('#ires');if(!q)return;r.innerHTML='<p class="mute" style="margin-top:16px">Buscando…</p>';
  const mus=['musica','album','artista'].includes(im.o.tipo);
  try{const l=await call('find_images',{kind:im.o.tipo,q,artist:q===im.o.q?im.o.artist||'':''});if(eu!==ni||!$('#ires'))return;
    $('#ires').innerHTML=l.length?`<div class="imgs" ${mus?'style="--r:1"':''}>${l.sort((a,b)=>b.exact-a.exact).slice(0,18).map(x=>`<button data-a="iusa" data-u="${esc(x.url)}"><img src="${esc(x.url)}" alt=""><span>${esc(x.title)} · ${esc(x.from)}</span></button>`).join('')}</div>`:'<p style="margin-top:16px">Não achei imagem com esse nome. Tente outro ou use uma sua.</p>';
  }catch(e){if(eu===ni&&$('#ires'))$('#ires').innerHTML=`<p class="erro">${esc(e)}</p>`}
}
async function usaImg(u){const f=im.fim;await f(u);$('#dlg2').close();aviso(u?'Imagem trocada.':'O app vai procurar a imagem de novo.')}
const usaArq=async a=>usaImg(await reduz(a));
document.addEventListener('paste',e=>{const nf=pag==='ajustes'&&!$('#dlg').open;if(!$('#dlg2').open&&!nf)return;const a=[...e.clipboardData?.items||[]].find(x=>x.type.startsWith('image/'))?.getAsFile();if(a){e.preventDefault();tenta(()=>$('#dlg2').open?usaArq(a):usaFundo(a))}});

/* ---------- atualizacao ---------- */
let up=null,upFora='';
function faixaUp(){
  const e=$('#up'),n=up?.new;if(!n||upFora===n.versao&&!up.busy){e.innerHTML='';return}
  e.innerHTML=`<div class="up">${up.busy?`<span>${up.pct>=100?'Instalando. O app já vai reabrir.':`Baixando a versão ${esc(n.versao)}`}</span><progress max="100" value="${up.pct}"></progress>`
  :`<span><b>Saiu a versão ${esc(n.versao)}</b>${up.erro?`. ${esc(up.erro)}`:n.titulo?`: ${esc(n.titulo)}`:''}</span><button class="ja" data-a="atualizar">${up.erro?'Tentar de novo':'Atualizar agora'}</button>${up.erro?'<button data-a="baixar">Baixar pelo GitHub</button>':'<button data-a="novas">Ver novidades</button>'}<button data-a="depois">Depois</button>`}</div>`;
}
const TIPO={novo:'Novo',melhoria:'Melhoria',correcao:'Correção',aviso:'Atenção'};
const lista=v=>`<h2 style="margin:22px 0 6px">${esc(v.versao)}: ${esc(v.titulo)}</h2><ul class="nov">${(v.itens||[]).map(i=>`<li><b>${TIPO[i.tipo]||''}</b>${esc(i.texto)}</li>`).join('')}</ul>`;
async function novidades(){abre(cab('Novidades')+JSON.parse(await call('changelog')).slice(0,12).map(lista).join(''))}

/* ---------- acoes ---------- */
const A={
  async extj(){if(conf.ext!=='1'){exE=await call('ext_liga',{on:true});conf.ext='1';render()}return extJan()},
  async extoff(){await call('ext_liga',{on:false});conf.ext='0';$('#dlg').close();render();aviso('Desligada. Para tirar do navegador, remova o Tsuzuku na página de extensões.')},
  exadd(b){const x=b.dataset.n!=null?exE.falta[b.dataset.n]:ex;exV=x;ad.kind=x.site==='Crunchyroll'?'anime':x.filme?'filme':'serie';ad.q=x.nome;add();return buscar()},
  exliga:b=>exLigaJ(b.dataset.n!=null?exE.falta[b.dataset.n]:ex),
  async exesta(b){const x=exV,i=item(b.dataset.id);exV=null;await call('ext_aponta',{chave:x.chave,id:i.id});$('#dlg').close();aviso(`Certo: ${x.nome} é ${i.title}.`)},
  async exnao(b){const x=b.dataset.n!=null?exE.falta[b.dataset.n]:ex;await call('ext_aponta',{chave:x.chave,id:0})},
  exdep(){exFora.add(ex.chave);ex=null;faixaSug()},
  ajs(b){ajS=b.dataset.v;marca(b);ajF();$('#main').scrollTop=0},
  async lsabre(b){lsI=b.dataset.id?+b.dataset.id:null;await render();$('#main').scrollTop=0},lsmais:lsJan,
  async lspoe(b){const l=lsL.find(x=>x.id===lsI),id=+b.dataset.id,tem=!l.itens.includes(id);await call('lista_poe',{id:lsI,item:id,tem});tem?l.itens.push(id):l.itens.splice(l.itens.indexOf(id),1);b.setAttribute('aria-pressed',tem);b.textContent=tem?'Está na lista':'Colocar';render()},
  async lstira(b){const id=+b.dataset.id,l=lsI;await call('lista_poe',{id:l,item:id,tem:false});await render();aviso('Saiu da lista. Continua na sua estante.','Desfazer',()=>tenta(async()=>{await call('lista_poe',{id:l,item:id,tem:true});render()}))},
  lsnome(){const l=lsL.find(x=>x.id===lsI);abre(`${cab('Mudar o nome')}<form id="flsn" class="linha"><input name="n" required maxlength="60" value="${esc(l.nome)}" aria-label="Nome da lista" style="flex:1"><button class="bt p">Salvar</button></form>`);$('#flsn input').select()},
  async lsdel(b){if(!b.dataset.ok){b.dataset.ok=1;b.textContent='Clique de novo para apagar';return}await call('lista_salva',{id:lsI,nome:''});lsI=null;await render();aviso('Lista apagada. As obras continuam na estante.')},
  async lsf(b){const tem=b.getAttribute('aria-pressed')!=='true';b.setAttribute('aria-pressed',tem);await call('lista_poe',{id:+b.dataset.id,item:$('#fic')._i.id,tem})},
  async volta(b){const v=await call('desfaz',{id:+b.dataset.id,ev:+b.dataset.ev});await loadItens();await render();const i=item(b.dataset.id);aviso(`${i.title} voltou para ${onde({...i,...v})}.`)},
  nota:b=>daNota(+b.dataset.n),notanao:()=>call('nota_nao'),notasab:()=>notasAb(),ntep(b){const n=+b.dataset.n;ntS=ntS===n?null:n;notasD()},ntfx(b){ntX=+b.dataset.v;ntS=null;notasD()},
  async ntda(b){const i=$('#fic')._i,n=b.dataset.n===''?null:+b.dataset.n,q=ntS;await call('nota_da',{id:i.id,temp:ntT,num:q,nota:n});ntL=await call('notas',{id:i.id});ntS=n===null?null:Array.from({length:ntN(i)},(_,k)=>k+1).find(k=>k>q&&k<=i.progress&&!ntV(k))||null;if(ntS)ntX=Math.floor((ntS-1)/50);notasD()},
  ntmedia(){const m=ntM();if(m==null)return;const e=$('#fic').elements.score;e.value=Math.round(m*2)/2;e.scrollIntoView({block:'center'});aviso('Coloquei a média na nota da obra. Clique em Salvar.')},
  pag:b=>vai(b.dataset.v),add(b){exV=null;if(b.dataset.k&&b.dataset.k!==ad.kind){ad.kind=b.dataset.k;ad.q=''}add()},'ad-k':b=>{ad.kind=b.dataset.v;ad.q=$('#bus input').value;add();if(ad.q)buscar()},
  fechar:()=>$('#dlg').close(),fecha2:()=>$('#dlg2').close(),
  img(b){const{t,id,q,ar}=b.dataset;trocar({tipo:t,q,artist:ar,tem:!!$('img',b)},async u=>{await call('set_image',{tipo:t,id:+id||0,chave:t==='album'?`${ar}|${q}`:q,url:u});await render()})},
  fimg(){const fo=$('#fic'),i=fo._i;trocar({tipo:i.kind,q:fo.title.value||i.title||'',exe:i.kind==='jogo'&&(fo.exe.value||i.exe),tem:!!i.id&&!!i.cover},async u=>{
    if(i.id){await call('set_image',{tipo:'item',id:i.id,chave:'',url:u});i.cover=u;loadItens().then(render)}else fo._cover=u;
    $('#fcapa').innerHTML=capa({...i,cover:u})})},
  iusa:b=>usaImg(b.dataset.u),ilimpa:()=>usaImg(null),
  async iexe(){const u=await call('proc_icon',{exe:im.o.exe});if(!u)return aviso('Abra o jogo primeiro, para eu achar o ícone dele.');await usaImg(u)},
  async atualizar(){up.erro='';try{await call('install_update')}catch(e){up.erro=String(e);faixaUp()}},
  baixar:()=>call('open_url',{url:'https://github.com/KrulTepesk/tsuzuku/releases/latest'}),
  depois(){upFora=up.new.versao;faixaUp()},novas:()=>abre(cab('Novidades')+lista(up.new)+'<button class="bt p" data-a="atualizar2" style="margin-top:18px">Atualizar agora</button>'),
  atualizar2(){$('#dlg').close();return A.atualizar()},novidades,
  async procurar(b){b.disabled=true;b.textContent='Procurando…';upFora='';up=await call('check_update');faixaUp();await render();aviso(up.new?`Saiu a versão ${up.new.versao}.`:up.err||'Você já está na versão mais nova.')},ficha:b=>ficha(item(b.dataset.id)),manual:()=>ficha({kind:ad.kind,title:$('#bus input').value,status:'andamento',season:1,progress:0}),
  pjogo(b){jg=+b.dataset.id;if($('#dlg').open)$('#dlg').close();escm=false;esco.clear();cj='';cs=null;return vai('jogo')},
  jtmais:jtJan,async jtpoe(b){b.disabled=true;const l=await call('junto',{id:jg,path:b.dataset.v,tirar:null});if(l){await loadItens();pgD();render();aviso(`${l[l.length-1].nome} vai abrir junto.`)}},
  async jtarq(){const l=await call('junto',{id:jg,path:null,tirar:null});if(l){await loadItens();$('#dlg').close();render();aviso(`${l[l.length-1].nome} vai abrir junto.`)}},
  async jttira(b){await call('junto',{id:jg,path:null,tirar:+b.dataset.n});await loadItens();render()},
  comais(){coN=999;return render()},async cono(b){await call('continua_nao',{id:b.dataset.id});coL=coL.filter(x=>x.source_id!==b.dataset.id);b.closest('[class^=k-]').remove()},
  async copega(b){const vt=coL.find(x=>x.source_id===b.dataset.id);if(vt.volta){b.disabled=true;await call('continua_volta',{id:vt.source_id});await loadItens();render();return aviso(`${vt.title} voltou para a estante, na temporada ${vt.temp}.`)}const{de,estado,quando:_q,dia,info,...x}=coL.find(x=>x.source_id===b.dataset.id);b.disabled=true;await call('save_item',{item:{...x,status:'quero'}});await loadItens();render();aviso(`${x.title} entrou na sua fila.`)},
  ted(b){te={...te,d:{m1:-1,p0:0,p1:1}[b.dataset.v],n:60};marca(b);$('#teg').innerHTML='<p class="mute">Buscando os animes…</p>';return render()},tet(b){te.tipo=b.dataset.v;te.n=60;marca(b);$('#teg').innerHTML=temG()},temais(){te.n=(te.n||60)+60;$('#teg').innerHTML=temG()},
  async tepega(b){const{formato,nota,estado,quando:_q,dia,prox,antes,info,...x}=teL.find(x=>x.source_id===b.dataset.id);b.disabled=true;const id=await call('save_item',{item:{...x,status:'quero'}});await loadItens();b.outerHTML=`<button class="bt" data-a="ficha" data-id="${id}">Na estante</button>`;aviso(`${x.title} entrou na sua fila.`,estado==='NOT_YET_RELEASED'?'':'Já estou vendo',()=>tenta(async()=>{await call('save_item',{item:{id,status:'andamento'}});await loadItens();ficha(item(id))}))},
  area:b=>area(b.dataset.id?item(b.dataset.id):null),area2(){ad.kind='jogo';ad.q='';add()},
  async apega(b){const x=arL[b.dataset.n],t=igual(x);b.disabled=true;
    try{const id=t?t.id:await call('save_item',{item:{kind:'jogo',title:x.title,status:'andamento',exe:x.exe,icon:x.icon||null,cover:x.cover||null,link:x.link||null,...(x.source?{source:x.source,source_id:x.source_id}:{})}});
      if(t&&x.link)await call('save_item',{item:{id,link:x.link}});else if(!x.link)await call('jogo_atalho',{id,path:x.path,tirar:false});
      await loadItens();areaD();render();aviso(t?`${t.title} já abre pelo app.`:x.exe||x.source?`${x.title} entrou nos seus jogos.`:`${x.title} entrou. Para contar as horas, abra o jogo e escolha o programa dele na ficha.`)}catch(e){b.disabled=false;throw e}},
  async ausa(b){const x=arL[b.dataset.n],i=arA;if(x.link){await call('save_item',{item:{id:i.id,link:x.link}});await call('jogo_atalho',{id:i.id,path:null,tirar:true})}else await call('jogo_atalho',{id:i.id,path:x.path,tirar:false});await loadItens();render();ficha(item(i.id));aviso('Pronto. É só clicar em Jogar.')},
  async aprog(){const i=arA;if(await call('jogo_atalho',{id:i.id,path:null,tirar:false})){await loadItens();render();ficha(item(i.id));aviso('Pronto. É só clicar em Jogar.')}},
  async atira(b){const id=+b.dataset.id;await call('jogo_atalho',{id,path:null,tirar:true});await loadItens();render();ficha(item(id))},
  jogospc(){ad.kind='jogo';ad.q='';add()},
  async liga(b){const x=ad.res[b.dataset.n],t=igual(x);await call('save_item',{item:{id:t.id,link:t.link||x.link,exe:t.exe||x.exe,cover:t.cover||x.cover||null}});b.disabled=true;b.textContent='Na estante';await loadItens();render();aviso(`${t.title} ligado à ${x.loja}.`)},
  async todos(b){b.disabled=true;let n=0;for(const x of ad.res)if(!igual(x)){const{loja,...y}=x;try{await call('save_item',{item:{...y,status:'quero'}});n++}catch{}}await loadItens();render();jogosPc();aviso(`${pl(n,'jogo entrou','jogos entraram')} na estante.`)},
  async bqadd(b){const x=bqFora().find(x=>x.source===b.dataset.s&&x.source_id===b.dataset.id);if(!x)return;b.disabled=true;const{info,loja,...y}=x;
    try{const id=await call('save_item',{item:{...y,status:'quero'}});await loadItens();render();aviso(`${x.title} entrou na estante.`,'Marcar onde parei',()=>ficha(item(id)))}catch(e){b.disabled=false;throw e}},
  async pega(b){const deB=bxv;const x={...ad.res[b.dataset.n]};delete x.info;delete x.loja;b.disabled=true;x.status=exV?'andamento':'quero';const ev=exV;
    try{const id=await call('save_item',{item:x});b.textContent='Na estante';if(ev){exV=null;await call('ext_aponta',{chave:ev.chave,id})}await loadItens();if(ev){$('#dlg').close();render();return aviso(`${x.title} entrou na estante. O app já sabe que é ${ev.nome}.`)}if(deB){bxv=false;janBaix(await call('baixados_liga',{chave:null,id:null,voltar:false}));render();return aviso(`${x.title} entrou na estante.`)}render();aviso(`${x.title} entrou na estante.`,'Marcar onde parei',()=>ficha(item(id)))}catch(e){b.disabled=false;aviso(e)}},
  async mais(b){const i=item(b.dataset.id),p=proximo(i);if(!p)return;    await call('bump',{id:i.id,...p});await loadItens();await render();
    aviso(p.status==='completo'?`Terminou ${i.title}.`:`${i.title}: ${onde({...i,...p}).toLowerCase()}`,'Desfazer',()=>tenta(async()=>{await call('desfaz',{id:i.id,ev:null});await loadItens();render()}),...(['anime','serie','filme'].includes(i.kind)&&conf.nota_ep!=='0'?['Dar nota',()=>tenta(()=>call('nota_pede',{id:i.id,temp:p.season,num:p.progress}))]:[]))},
  async ir(b){const i=item(b.dataset.id);if(i.kind!=='jogo')return call('open_url',{url:i.link});await call('jogar',{id:i.id});aviso(`Abrindo ${i.title}…`)},
  async apagar(b){if(b.dataset.ok){await call('del_item',{id:+b.dataset.id});$('#dlg').close();await loadItens();render();aviso('Saiu da estante.')}else{b.dataset.ok=1;b.textContent='Apaga também o histórico. Clique de novo para confirmar'}},
  'f-kind':b=>{f.kind=b.dataset.v;if(f.q.trim()){render();busca(true)}else render()},'f-st':b=>{f.st[pag]=b.dataset.v;f.q='';render()},'so-t':b=>{so.t=b.dataset.v;marca(b)},'so-m':b=>{so.m=b.dataset.v;marca(b)},sortear,
  per:b=>{per=b.dataset.v;render()},met:b=>{met=b.dataset.v;render()},ano:b=>{ano+=+b.dataset.v;render()},
  async ocultar(b){const id=+b.dataset.id;await call('hide_track',{id,hidden:true});render();aviso('Não conta mais.','Desfazer',()=>tenta(async()=>{await call('hide_track',{id,hidden:false});render()}))},
  async desocultar(){for(const x of await call('hidden_tracks'))await call('hide_track',{id:x.id,hidden:false});render()},
  async deltask(b){await call('del_task',{id:+b.dataset.id});render()},
  async tema(b){conf.tema=b.dataset.v;await call('set_setting',{k:'tema',v:conf.tema});tema();render()},
  async bgsel(b){conf.fundosel=b.dataset.v;conf.fundomodo='fixo';conf.tema='img';for(const k of['fundosel','fundomodo','tema'])await call('set_setting',{k,v:conf[k]});await poeFundo();tema();render()},
  async bgdel(b){if(!b.dataset.ok){b.dataset.ok=1;b.textContent='Tirar?';return}await call('del_bg',{key:b.dataset.v});bgk=null;fundo=null;await leFundo();if(!bgl.length&&conf.tema==='img'){conf.tema='';await call('set_setting',{k:'tema',v:''})}tema();render()},
  url:b=>call('open_url',{url:b.dataset.v}),async copia(b){await navigator.clipboard.writeText(b.dataset.v);aviso('Copiado.')},
  dk:b=>{dk=b.dataset.v;render()},async recnovo(b){b.disabled=true;b.textContent='Procurando…';await call('recs',{novo:true});render()},
  async recno(b){await call('rec_no',{id:b.dataset.id});recL=recL.filter(x=>x.source_id!==b.dataset.id);b.closest('[class^=k-]').remove()},
  async recpega(b){const{por,info,...x}=recL.find(x=>x.source_id===b.dataset.id);b.disabled=true;await call('save_item',{item:{...x,status:'quero'}});await loadItens();render();aviso(`${x.title} entrou na sua fila.`)},
  async delmeta(b){await call('del_meta',{id:+b.dataset.id});render()},
  cartao,async cartsalva(){const p=await call('save_png',{name:`retrospectiva-${ano}`,data:cartU});aviso('Salva em '+p)},
  async cartcopia(){const b=await(await fetch(cartU)).blob();await navigator.clipboard.write([new ClipboardItem({'image/png':b})]);aviso('Copiada. É só colar no Discord.')},
  malon,async maloff(){await call('mal_desligar');delete conf.mal_nome;render();aviso('Desligado do MyAnimeList.')},
  async teltroca(){mostraTel(await call('tel',{on:true,trocar:true}));aviso('Código trocado. Os celulares precisam ler de novo.')},
  sugsim:()=>call('sug_resp',{k:sg.k,sim:true}),sugnao:()=>call('sug_resp',{k:sg.k,sim:false}),
  ler:b=>call('ler',{id:+b.dataset.id}),
  tocar:b=>call('assistir',{id:+b.dataset.id,path:b.dataset.v||null}),lpasta:b=>poeLocal(+b.dataset.id,true),larq:b=>poeLocal(+b.dataset.id,false),ltira:b=>poeLocal(+b.dataset.id,false,true),
  grav:()=>gravJ(),async gravn(){conf.g_visto='1';await call('set_setting',{k:'g_visto',v:'1'});gravP()},gravc:()=>call('grava_clipa'),gravr:()=>call('grava_relatorio'),
  async somt(){if(sM)return somPara();sMt=1;await call('grava_mede',{liga:true})},
  async micu(b){const v=b.dataset.v;await call('grava_muda',{k:'g_micid',v});conf.g_micid=v;await gravJ();sonsD()},
  async gravt(){try{await call('grava_testa')}finally{conf.grava='1';delete conf.g_teste;delete conf.g_visto;gr={};gravP();if($('#dlg').open)await gravJ()}},
  async gravf(b){b.disabled=true;gfT='Abrindo o contador do Windows…';$('#fpsr').innerHTML=fpsT();try{await call('grava_fps')}catch(e){b.disabled=false;gfT=null;$('#fpsr').innerHTML='';throw e}},
  async cfica(b){const c=cl.clipes[b.dataset.n];await call('clip_fica',{path:c.path});await render();aviso('Agora ele está com os outros clipes.')},
  verclipes(b){$('#dlg').close();cj=b.dataset.v;cf='';cq='';cs=null;cn=60;return vai('clipes')},cj(b){cj=b.dataset.v;cs=null;cq='';cn=60;return vai('clipes')},cf(b){cf=b.dataset.v;cn=60;return render()},cmais(){cn+=60;desClips()},pastas,abrevideo:()=>call('assistir',{}),
  clip(b){if(escm&&b.classList.contains('cv'))return alterna(b);const c=cl.clipes[b.dataset.n],v=clipsV().map(x=>x[0]).filter(x=>x.jogo===c.jogo),l=v.includes(c)?v:[c];return call('assistir',{path:c.path,lista:l.map(x=>x.path),nomes:l.map(x=>x.titulo||dataC(x.ts)),titulo:c.jogo})},
  async cortar(b){$('#dlg').close();await call('pl_cortar',{abrir:true});return A.clip(b)},
  async fav(b){const c=cl.clipes[b.dataset.n];c.fav=!c.fav;b.setAttribute('aria-pressed',c.fav);await call('clip_marca',{paths:[c.path],fav:c.fav,nome:null});const n=cl.clipes.filter(x=>x.fav&&(!cj||x.jogo===cj)).length,e=$('[data-a=cf][data-v=fav] .num');if(cf==='fav'||!e||!n)await render();else e.textContent=n1(n)},
  clipmais(b){const n=b.dataset.n,c=cl.clipes[n],p=esc(c.path);abre(`${cab(esc(c.titulo||dataC(c.ts)))}<form id="fcn" class="linha" data-n="${n}"><input name="n" maxlength="120" value="${esc(c.titulo||'')}" placeholder="Dê um nome, como penta de Yasuo" aria-label="Nome do clipe" style="flex:1"><button class="bt">Salvar nome</button></form>
    <div class="linha" style="margin-top:18px"><button class="bt p" data-a="clip" data-n="${n}">Assistir</button><button class="bt" data-a="cortar" data-n="${n}">Cortar ou diminuir</button><button class="bt" data-a="carq" data-v="${p}" data-c="1">Copiar arquivo</button></div>
    <div class="linha" style="margin-top:10px"><button class="bt" data-a="carq" data-v="${p}">Mostrar na pasta</button><button class="bt" data-a="cmove" data-v="${p}">Mudar de jogo</button><button class="bt" data-a="apagac" data-n="${n}">Mandar para a Lixeira</button></div>
    <p class="cam" style="margin-top:18px">${esc(nomeFonte(c))}, ${mb(c.tam)}. ${p}</p>${c.tam>2e7?'<p class="mute" style="margin-top:6px;font-size:14px">Passa dos 20 MB do Discord grátis. Use Cortar ou diminuir para ele caber.</p>':''}`)},
  async escolher(){escm=!escm;if(!escm)esco.clear();await render()},
  espaco,idade:b=>{idade=b.dataset.v;marca(b);espacoN()},
  async separa(){esco.clear();velhos().forEach(c=>esco.add(c.path));escm=true;cf='';cq='';cs=null;$('#dlg').close();await render()},
  async escfav(){const l=escol();await call('clip_marca',{paths:l.map(c=>c.path),fav:true,nome:null});escm=false;esco.clear();await render();aviso(`${pl(l.length,'clipe guardado','clipes guardados')} nos favoritos.`)},
  apagac(b){const l=b.dataset.n!=null?[cl.clipes[b.dataset.n]]:escol(),fv=l.filter(c=>c.fav||c.titulo).length;apl=l;
    abre(`${cab('Mandar para a Lixeira?')}<p>${pl(l.length,'clipe','clipes')}, ${mb(soma(l))}.${fv?` <b>${fv===1?'Um deles é favorito ou tem nome':`${fv} deles são favoritos ou têm nome`}.</b>`:''}</p><p class="mute" style="margin-top:8px">Eles somem também do programa que gravou. O espaço só fica livre quando você esvaziar a Lixeira do Windows.</p><div class="linha" style="margin-top:20px"><button class="bt p" data-a="apagaja">Mandar para a Lixeira</button><button class="bt" data-a="fechar">Cancelar</button></div>`)},
  async apagaja(b){b.disabled=true;b.textContent='Mandando…';try{const r=await call('clip_apaga',{paths:apl.map(c=>c.path)});$('#dlg').close();escm=false;esco.clear();await render();aviso(`${pl(r.foram,'clipe foi','clipes foram')} para a Lixeira.${r.ficaram?` ${pl(r.ficaram,'ficou, porque está','ficaram, porque estão')} em uso.`:''}`)}catch(e){b.disabled=false;b.textContent='Mandar para a Lixeira';throw e}},
  juntar,jq:b=>{jq=b.dataset.v;marca(b)},jpe:b=>{jm.pe=b.dataset.v;marca(b)},jpa:b=>{jm.passa=b.dataset.v;marca(b)},async jmus(){const p=await call('escolhe_musica');if(p){jm.musica=p;musJ()}},jmtira(){jm.musica=null;musJ()},jped(b){const x=jl[b.dataset.n];x.on=!x.on;listaJ();if(x.on)quadroJ(b.dataset.n,x.de)},
  repetidos(){rpE=new Map();repetidos()},rpfica(b){const p=pares()[b.dataset.n],k=+b.dataset.v,y=$('#dlg').scrollTop;rpE.get(p[0].path)===k?rpE.delete(p[0].path):rpE.set(p[0].path,k);repetidos();$('#dlg').scrollTop=y},
  async rpvai(b){const l=pares().filter(p=>rpE.has(p[0].path)).map(p=>p[1-rpE.get(p[0].path)].path);b.disabled=true;const r=await call('clip_apaga',{paths:l});rpE=new Map();$('#dlg').close();await render();aviso(`${pl(r.foram,'repetido foi','repetidos foram')} para a Lixeira.`)},
  encolhe,dmq(b){dmQ=b.dataset.v;marca(b)},dmvai(){const l=dmL.map(c=>c.path);$('#dlg').close();escm=false;esco.clear();render();faixaD({i:0,de:l.length,pct:0,livre:0});call('diminui',{paths:l,menor:dmQ==='menor'}).then(r=>{l.forEach(p=>minis.delete(p));aviso(r.n?`${pl(r.n,'clipe refeito','clipes refeitos')}, ${mb(r.livre)} a menos.${r.igual?` ${pl(r.igual,'ficou como estava','ficaram como estavam')}.`:''}`:'Nenhum clipe precisou diminuir.');render()}).catch(e=>aviso(String(e))).finally(()=>faixaD(null))},
  jsobe:b=>{const n=+b.dataset.n;[jl[n-1],jl[n]]=[jl[n],jl[n-1]];listaJ()},jdesce:b=>{const n=+b.dataset.n;[jl[n+1],jl[n]]=[jl[n],jl[n+1]];listaJ()},jpara:()=>call('corta_para'),
  vevideo:b=>call('assistir',{path:b.dataset.v}),
  async sessao(){const c=JSON.parse((await call('settings')).sessao||'null');if(!c)return;Object.assign(c,{});cs=c;cj='';cf='';cq='';cn=60;await vai('clipes')},
  baixados:async()=>janBaix(await call('baixados_ver')),
  async bxpasta(b){b.disabled=true;const t=b.textContent;b.textContent='Olhando a pasta…';try{const r=await call('baixados_pasta',{tirar:b.dataset.v||null});if(r){await loadItens();janBaix(r);render()}}finally{b.disabled=false;b.textContent=t}},
  async bxliga(b){const k=b.dataset.v,n=$(`[data-bx="${CSS.escape(k)}"]`).value.trim(),i=bxAcha(n,b.dataset.l==='1');if(!i)return aviso('Escolha uma obra da lista, ou adicione ela à estante.');janBaix(await call('baixados_liga',{chave:k,id:i.id,voltar:false}));render();aviso(`Ligado a ${i.title}.`)},
  async bxnao(b){janBaix(await call('baixados_liga',{chave:b.dataset.v,id:0,voltar:false}))},
  async bxnaot(){for(const x of bx.sobra)await call('baixados_liga',{chave:x.chave,id:0,voltar:false});janBaix(await call('baixados_ver'))},
  async bxvolta(){janBaix(await call('baixados_liga',{chave:null,id:null,voltar:true}))},
  bxadd(b){ad.kind=b.dataset.l==='1'?'manga':'anime';ad.q=b.dataset.v;bxv=true;add();return buscar()},
  discoff:async()=>{await call('set_setting',{k:'discord',v:'0'});conf.discord='0';render();aviso('O Discord não mostra mais o que você vê aqui.')},discon,
  async carq(b){await call('arquivo',{path:b.dataset.v,copiar:!!b.dataset.c});if(b.dataset.c)aviso('Copiado. É só dar Ctrl+V na conversa.')},
  cmove:b=>pedeJogo('Mudar de jogo','De qual jogo é este clipe?',b.dataset.v,'path'),cjnome:()=>pedeJogo('Mudar o nome da sessão','Se você escrever o nome de outra sessão, as duas viram uma só.',cj,'de'),
  async cpasta(b){if(await call('clip_pasta',{id:b.dataset.id,tirar:null})){await render();pastas()}},async cptira(b){await call('clip_pasta',{id:b.dataset.id,tirar:b.dataset.v});await render();pastas()},
  async auto(){await call('autostart',{on:true});conf.autostart=true;render();aviso('O Tsuzuku vai abrir junto com o Windows.')},
  async exportar(){const p=await call('export',{name:`tsuzuku-${new Date().toLocaleDateString('sv')}.json`});aviso('Cópia salva em '+p)},
  malexp:()=>call('open_url',{url:'https://myanimelist.net/panel.php?go=export'}),
  vermal(b){const i=item(b.dataset.id);return call('open_url',{url:`https://myanimelist.net/${read(i)?'manga':'anime'}/${i.mal_id}`})},
  sync:()=>call('sync_now'),async malu(b){
    if(!conf.mal_user)return malu();b.disabled=true;b.textContent='Conferindo…';
    try{const r=await call('mal_agora');await loadItens();const t=[r.novos?pl(r.novos,'obra nova','obras novas'):'',r.mudou?pl(r.mudou,'obra atualizada','obras atualizadas'):''].filter(Boolean).join(' e ');aviso(t?`MyAnimeList: ${t}.`:'Nada mudou no MyAnimeList desde a última vez.')}finally{await render()}
  },
  async malpara(){await call('set_setting',{k:'mal_user',v:''});conf.mal_user='';render();aviso('O app parou de acompanhar a lista. As obras continuam na estante.')},
  'ir-anilist':async()=>{if($('#dlg').open)$('#dlg').close();ajS='listas';await vai('ajustes');$('#anil').scrollIntoView({block:'center'});$('#anil input').focus()},
  async mid(b){if(!await call('media_cmd',{player:tocando.app,cmd:b.dataset.v}))aviso('O player não aceitou esse comando.')},
};
let apl=[];
const marca=b=>$$('button',b.parentNode).forEach(x=>x.setAttribute('aria-pressed',x===b));
document.addEventListener('click',e=>{const b=e.target.closest('[data-a]');if(b&&!b.disabled)tenta(()=>A[b.dataset.a](b));else if(e.target.matches?.('dialog'))e.target.close()});
document.addEventListener('submit',e=>{e.preventDefault();const t=e.target;tenta(async()=>{
  if(t.id==='bus')return buscar();
  if(t.id==='ntj'){await call('add_task',{item:jg,name:t.n.value.trim(),period:t.p.value});await render();return $('#ntj input').focus()}
  if(t.id==='nls'){lsI=await call('lista_salva',{id:null,nome:t.n.value});return render()}
  if(t.id==='flsn'){await call('lista_salva',{id:lsI,nome:t.n.value});$('#dlg').close();return render()}
  if(t.id==='flsf'){const id=await call('lista_salva',{id:null,nome:t.n.value});await call('lista_poe',{id,item:$('#fic')._i.id,tem:true});return listasF($('#fic')._i)}
  if(t.id==='fj')return fazJuntar(t);
  if(t.id==='fdisc')return ligaDisc(t);
  if(t.id==='fcn'){const c=cl.clipes[t.dataset.n];await call('clip_marca',{paths:[c.path],fav:null,nome:t.n.value});$('#dlg').close();await render();return aviso(t.n.value.trim()?'Nome salvo.':'O clipe ficou sem nome.')}
  if(t.id==='ibus')return buscaImg();
  if(t.id==='iurl')return usaImg(t.u.value.trim());
  if(t.id==='fic')return salvaFicha(t);
  if(t.id==='nmeta'){await call('add_meta',{tipo:t.t.value,valor:+t.v.value,periodo:t.p.value,item:['jogo','limite'].includes(t.t.value)&&t.j.value?+t.j.value:null});return render()}
  if(t.id==='flim'){const h=+t.h.value;for(const m of (await call('metas')).filter(m=>m.item===jg&&m.tipo==='limite'&&m.periodo==='dia'))await call('del_meta',{id:m.id});if(h)await call('add_meta',{tipo:'limite',valor:h,periodo:'dia',item:jg});await render();return aviso(h?`Aviso quando passar de ${h===.5?'meia hora':dur(h*3600)} no dia.`:'Sem limite.')}
  if(t.id==='fmcid')return ligaMal(t);
  if(t.id==='fcj'){const j=t.j.value.trim(),k=t.dataset.k;await call('clip_jogo',{path:k==='path'?t.dataset.v:null,de:k==='de'?t.dataset.v:null,jogo:j});if(k==='de')cj=j;$('#dlg').close();return render()}
  if(t.id==='nt'){await call('add_task',{item:t.g.value?+t.g.value:null,name:t.n.value.trim(),period:t.p.value});await render();$('#nt input').focus()}
  if(t.dataset.l){const b=$('button',t);b.disabled=true;b.textContent='Trazendo…';try{await trouxe(call('import_'+t.dataset.l,{user:t.u.value}))}finally{b.disabled=false;b.textContent='Trazer'}}
})});
document.addEventListener('input',e=>{const D=e.target.dataset;if(D.jp)return mexeJ(e.target);if(D.j){jm[D.j]=+e.target.value;if(D.j!=='desde')e.target.nextElementSibling.textContent=e.target.value+'%';return}if(e.target.id==='forca'){conf.forca=e.target.value;tema()}if(e.target.id==='pgq')pgD();if(e.target.id==='aj-q'){ajQ=e.target.value;ajF()}if(e.target.id==='exq'){exQ=e.target.value;exR()}if(e.target.id==='lsq'){lsQ=e.target.value;lsD()}if(e.target.id==='c-q'){cq=e.target.value;cn=60;desClips()}if(e.target.id==='f-q'){f.q=e.target.value;busca()}});
/* Ctrl+F vai para a busca da tela; Esc limpa */
document.addEventListener('keydown',e=>{
  if(e.ctrlKey&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==='f'){const c=$('#f-q')||$('#c-q')||$('#aj-q');if(c&&!$('#dlg').open){e.preventDefault();c.focus();c.select()}}
  else if(e.target.id==='f-q'&&e.key==='Escape'){e.preventDefault();if(f.q){e.target.value=f.q='';busca()}else e.target.blur()}
  else if(e.target.id==='f-q'&&e.key==='Enter'){e.preventDefault();if(bq.erro)bq.k='';busca(true)}
});
document.addEventListener('change',e=>{const t=e.target;tenta(async()=>{
  if(t.id==='teo'){te.ord=t.value;$('#teg').innerHTML=temG()}
  else if(t.id==='ntt'){ntT=+t.value;ntX=0;ntS=null;notasD()}else if(t.id==='ntx'){ntX=+t.value;ntS=null;notasD()}
  else if(t.id==='f-ord'){f[t.id.slice(2)]=t.value;$('#grade').innerHTML=grade()}
  else if(t.dataset.t){await call('do_task',{id:+t.dataset.t,done:t.checked?seg():0});await render();$(`[data-t="${t.dataset.t}"]`)?.focus()}
  else if(t.dataset.g){
    const k=t.dataset.g,v=t.type==='checkbox'?t.checked?'1':'0':t.value,ant=conf[k];conf[k]=v;
    try{await call('grava_muda',{k,v})}catch(x){if(k==='grava')conf.g_visto='1';else conf[k]=ant;await gravJ();gravP();throw x}
    if(['grava','g_seg','g_q','g_pc','g_mic','g_micid'].includes(k))await gravJ();gravP();
  }else if(t.dataset.gl){const L=gCf().lol;L[t.dataset.gl]=t.type==='checkbox'?t.checked:+t.value;conf.g_lol=JSON.stringify(L);await call('grava_muda',{k:'g_lol',v:conf.g_lol})}
  else if(t.dataset.c==='autostart'){try{await call('autostart',{on:t.checked})}catch(x){t.checked=!t.checked;throw x}conf.autostart=t.checked}
  else if(t.dataset.c){const v=t.checked?'1':'0';await call('set_setting',{k:t.dataset.c,v});conf[t.dataset.c]=v;if(t.dataset.c==='comfundo')tema();if(t.dataset.c==='navegador')await render()}
  else if(t.dataset.s){await call('set_setting',{k:t.dataset.s,v:t.value});conf[t.dataset.s]=t.value;if(t.dataset.s==='fundomodo'){await poeFundo();tema()}}
  else if(t.dataset.app!==undefined){const s=new Set((conf.ignored||'').split('\n').filter(Boolean));t.checked?s.delete(t.dataset.app):s.add(t.dataset.app);conf.ignored=[...s].join('\n');await call('set_setting',{k:'ignored',v:conf.ignored})}
  else if(t.id==='atalho'){try{await call('atalho',{k:t.value});conf.atalho=t.value}catch(x){t.value=conf.atalho??'Ctrl+Alt+G';throw x}}
  else if(t.id==='tel'){const on=t.checked;try{const q=await call('tel',{on,trocar:false});conf.tel=on?'1':'0';mostraTel(q)}catch(x){t.checked=!on;throw x}}
  else if(t.id==='forca')await call('set_setting',{k:'forca',v:t.value});
  else if(t.id==='ffundo'&&t.files[0]){const a=t.files[0];t.value='';await usaFundo(a)}
  else if(t.id==='iarq'&&t.files[0])await usaArq(t.files[0]);
  else if(t.id==='fmal'&&t.files[0]){const fs=[...t.files],b=$('#fmalb');b.style.pointerEvents='none';b.style.opacity=.5;aviso('Lendo a lista. Pode levar um minuto.');
    try{const rows=(await Promise.all(fs.map(leMal))).flat();await trouxe(call('import_mal_file',{rows}))}finally{t.value='';b.style.cssText='cursor:pointer'}}
  else if(t.id==='fi'&&t.files[0]){const x=await t.files[0].text();t.value='';aviso('Isso troca tudo o que está no app.','Restaurar',()=>tenta(async()=>{await call('import',{text:x});conf=await call('settings');await leFundo();tema();await loadItens();await render();aviso('Cópia restaurada.')}))}
})});

/* ---------- moldura ---------- */
let fundo=null,cores=null;
function tema(){
  const r=document.documentElement,img=conf.tema==='img'&&fundo&&cores;r.dataset.tema=img?'img':conf.tema==='img'?'':conf.tema||'';
  for(const k of['bg','side','sup','sup2','line','ink','mute','acc','acc-ink'])img?r.style.setProperty('--'+k,cores[k]):r.style.removeProperty('--'+k);
  r.style.colorScheme=img?(cores.claro?'light':'dark'):'';
  const com=fundo&&conf.comfundo!=='0';r.classList.toggle('cf',!!com);$('#fundo').style.backgroundImage=com?`url(${fundo})`:'';
  call('set_setting',{k:'cores',v:img?JSON.stringify(cores):''}).catch(()=>{});
  r.style.setProperty('--veu',(100-+(conf.forca??55))+'%');
}
/* tira da imagem a cor de destaque e o tom do fundo */
async function tiraCores(url){
  const i=new Image();i.src=url;await i.decode();
  const c=document.createElement('canvas');c.width=96;c.height=54;const x=c.getContext('2d',{willReadFrequently:true});x.drawImage(i,0,0,96,54);
  const d=x.getImageData(0,0,96,54).data,H=[...Array(24)].map(()=>({p:0,h:0}));let L=0,mr=0,mg=0,mb=0,n=d.length/4;
  const hsl=(r,g,b)=>{r/=255;g/=255;b/=255;const M=Math.max(r,g,b),m=Math.min(r,g,b),l=(M+m)/2,k=M-m;if(!k)return[0,0,l];const s=k/(1-Math.abs(2*l-1));let h=M===r?(g-b)/k%6:M===g?(b-r)/k+2:(r-g)/k+4;return[(h*60+360)%360,s,l]};
  for(let q=0;q<d.length;q+=4){const[r,g,b]=[d[q],d[q+1],d[q+2]],[h,s]=hsl(r,g,b),cr=(Math.max(r,g,b)-Math.min(r,g,b))/255;L+=(.3*r+.59*g+.11*b)/255;mr+=r;mg+=g;mb+=b;
    if(cr>.16){const o=H[Math.floor(((h+7.5)%360)/15)],w=cr*cr;o.p+=w;o.h+=((h+7.5)%360)*w}}
  const t=H.reduce((a,b)=>b.p>a.p?b:a),claro=L/n>.6,ha=t.p>.4?(t.h/t.p-7.5+360)%360:null,[hm,sm]=hsl(mr/n,mg/n,mb/n),sb=Math.min(sm,.2)*100;
  const f=(h,s,l)=>`hsl(${Math.round(h)} ${Math.round(s)}% ${l}%)`,b=ls=>f(hm,sb,ls);
  const v=claro?{bg:b(93),side:b(88),sup:b(97),sup2:b(100),line:b(76),ink:b(12),mute:b(36),acc:ha===null?b(20):f(ha,68,38),'acc-ink':'#fff'}
    :{bg:b(6),side:b(4),sup:b(11),sup2:b(17),line:b(25),ink:b(94),mute:b(68),acc:ha===null?b(88):f(ha,76,62),'acc-ink':b(5)};
  return{...v,claro};
}
let bgl=[],bgk=null;
/* qual imagem vale agora: a escolhida, uma por dia ou uma por parte do dia */
function bgAgora(){
  if(!bgl.length)return null;const k=bgl.map(x=>x.key),m=conf.fundomodo,d=new Date();
  if(m==='dia')return k[Math.floor((d-new Date(d.getFullYear(),0,0))/864e5)%k.length];
  if(m==='hora')return k[Math.floor(d.getHours()/6)%k.length];
  return k.includes(conf.fundosel)?conf.fundosel:k[k.length-1];
}
async function leFundo(){bgl=await call('bgs');await poeFundo()}
async function poeFundo(){
  const k=bgAgora();if(k===bgk&&(fundo||!k))return false;bgk=k;fundo=k?await call('get_bg',{key:k}):null;
  try{cores=fundo?await tiraCores(fundo):null}catch{fundo=cores=null}return true;
}
setInterval(()=>tenta(async()=>{if(await poeFundo())tema()}),60000);
async function usaFundo(arq){
  const u=await reduz(arq,2560),mn=await reduz(arq,320);cores=await tiraCores(u);const k=await call('add_bg',{data:u,mini:mn});
  for(const[x,v]of[['tema','img'],['comfundo','1'],['fundosel',k]]){conf[x]=v;await call('set_setting',{k:x,v})}
  await leFundo();tema();await render();aviso('Tema feito com a sua imagem.');
}
function navega(){$('#nav').innerHTML=Object.entries(PAG).map(([k,t])=>`<button data-a="pag" data-v="${k}" ${k===({jogo:'jogos',temporada:'animes',historico:'hoje'}[pag]||pag)?'aria-current="page"':''}>${t}</button>`).join('')}
async function vai(p){pag=p;f.q='';ajQ='';if(p==='listas')lsI=null;navega();await render();$('#main').scrollTop=0;$('#main').focus()}
let nr=0,pagR='';
/* muda na tela só o que mudou: as capas não piscam e não são abertas de novo */
function casa(a,b){
  const A=[...a.childNodes],B=[...b.childNodes];
  for(let i=0;i<Math.max(A.length,B.length);i++){
    const x=A[i],y=B[i];
    if(!y)x.remove();else if(!x)a.append(y);else if(x.isEqualNode(y))continue;
    else if(x.nodeType!==1||x.nodeName!==y.nodeName||['SELECT','VIDEO'].includes(x.nodeName))x.replaceWith(y);
    else if(x.nodeName==='IMG'&&x.getAttribute('src')===y.getAttribute('src'))continue;
    else{for(const k of x.getAttributeNames())if(!y.hasAttribute(k))x.removeAttribute(k);for(const k of y.getAttributeNames())if(x.getAttribute(k)!==y.getAttribute(k))x.setAttribute(k,y.getAttribute(k));casa(x,y)}
  }
}
function poeTela(m,h){
  if(pagR!==pag||!m.firstChild){pagR=pag;m.innerHTML=h;return}
  const t=document.createElement('template');t.innerHTML=h;casa(m,t.content);
  for(const e of $$('input,textarea,select',m)){
    if(e.nodeName==='SELECT'){const o=[...e.options],d=o.findIndex(x=>x.defaultSelected);if(o.length&&!e.multiple)e.selectedIndex=Math.max(0,d)}
    else if(/^(checkbox|radio)$/.test(e.type))e.checked=e.defaultChecked;
    else if(e.type!=='file'&&e.value!==e.defaultValue)e.value=e.defaultValue;
  }
}
async function render(){const eu=++nr,m=$('#main'),h=await V[pag]();if(eu!==nr)return;const y=m.scrollTop,x=$('.fila')?.scrollLeft||0;poeTela(m,h);$$('.cm',m).forEach(x=>{olho.unobserve(x);olho.observe(x)});if(pag==='clipes')barraC();else m.classList.remove('escm');if(pag==='ajustes')ajF();if(pag==='ajustes'&&conf.tel==='1')call('tel',{on:true,trocar:false}).then(mostraTel).catch(()=>{});m.scrollTop=y;if($('.fila'))$('.fila').scrollLeft=x}
function player(){
  const t=tocando,p=$('#player');if(!t){p.innerHTML='';return}
  const ic={prev:'M3 2h2v12H3zM14 2v12L6 8z',next:'M11 2h2v12h-2zM2 2l8 6-8 6z',play:'M3 1l11 7-11 7z',pause:'M3 2h4v12H3zM9 2h4v12H9z'};
  const b=(v,l,i)=>`<button data-a="mid" data-v="${v}" aria-label="${l}"><svg viewBox="0 0 16 16"><path d="${ic[i]}"/></svg></button>`;
  p.innerHTML=`<div class="toca">${t.cover?`<img src="${t.cover}" alt="">`:''}<div class="t"><b title="${esc(t.title)}">${esc(t.title)}</b><span class="mute">${esc(t.artist||appNome(t.app))}</span>${t.counts?'':'<small>Não está contando</small>'}<div class="ctl">${b('prev','Anterior','prev')}${b('toggle',t.playing?'Pausar':'Tocar',t.playing?'pause':'play')}${b('next','Próxima','next')}</div></div></div>`;
}
let chP='';
function agora(t){tocando=t;const k=t?[t.title,t.artist,t.playing,t.counts,!!t.cover].join('|'):'';if(k!==chP){chP=k;player()}}
(async()=>{
  const lig=[],L=(...a)=>{lig.push(window.__TAURI__.event.listen(...a))};
  L('now',e=>agora(e.payload));
  /* vários avisos seguidos viram uma atualização só */
  let indo=false,mais=false;
  L('changed',()=>tenta(async()=>{if(indo){mais=true;return}indo=true;try{do{mais=false;await loadItens();if(pag==='hoje'&&$('.esc')||$('#nt input')?.value||document.activeElement?.matches('main input,main select,main textarea')||pag==='clipes'&&escm)continue;await render()}while(mais)}finally{indo=false}}));
  L('update',e=>{const er=up?.erro;up={...e.payload,erro:e.payload.busy?'':er};faixaUp()});
  L('diminui',e=>faixaD(e.payload));
  L('corte',e=>{const p=$('#jp .prog');if(p){$('u',p).style.width=e.payload.pct+'%';$('span',p).textContent=`${e.payload.de_novo?'Ajustando o tamanho':'Gravando'}, ${e.payload.pct}%`}});
  L('pl_pct',e=>{const p=$('#jp .prog');if(p){$('u',p).style.width=e.payload+'%';$('span',p).textContent=`Preparando o player, só na primeira vez: ${e.payload}%`}});
  const alvo=async()=>{const a=await call('pendente');if(a==='sessao')await A.sessao();else if(a==='descobrir')await vai('descobrir');else if(a?.startsWith('lol/'))await lolVai(a)};L('ir',()=>tenta(alvo));
  L('g_teste',e=>{conf.g_teste=JSON.stringify(e.payload);if(!e.payload.ok){conf.grava='0';delete conf.g_visto}gravP()});
  L('sons',e=>{if(!sMt)return;sM=e.payload?.sons?e.payload:null;if(!e.payload)sMt=0;sonsD()});$('#dlg').addEventListener('close',()=>tenta(somPara));
  L('gravando',e=>{gr={...e.payload};gravP()});
  L('clipou',e=>tenta(async()=>{const c=e.payload;if(c.erro)throw c.erro;if(pag==='clipes'&&!escm)await render();
    if(c.tipo!=='talvez')aviso(`Clipe salvo: ${c.nome||c.jogo}.`,'Assistir',()=>tenta(()=>call('assistir',{path:c.path,nomes:[c.nome||c.jogo],lista:[c.path],titulo:c.jogo})))}));
  L('fps',e=>{const v=e.payload;if(v.fase!=null)gfT=`Contando ${v.fase%2?'com':'sem'} a gravação, parte ${v.fase+1} de 4. Fique no jogo.`;else{gfT=null;if(!v.erro)conf.g_fps=JSON.stringify(v)}
    const d=$('#fpsr');if(d){d.innerHTML=v.erro?`<p class="erro">${esc(v.erro)}</p>`:fpsT();$('[data-a=gravf]').disabled=!!gfT}else if(v.erro)aviso(v.erro);else if(!gfT)aviso('O teste de quadros terminou.','Ver',gravJ)});
  L('sug',e=>{sg=e.payload;faixaSug()});
  L('marquei',e=>{const m=e.payload;aviso(m.kind==='filme'?`${m.title}: visto.`:`${m.title}: marquei ${LER.includes(m.kind)?'o cap.':'o ep.'} ${n1(m.num)}.`)});
  L('ext_falta',()=>tenta(exVe));L('ext_oi',()=>tenta(async()=>{if(conf.ext==='1')await exVe()}));
  L('nota',e=>{nt=e.payload;faixaSug()});
  L('ficha',e=>{const i=item(e.payload);if(i)ficha(i)});
  L('sync',e=>{syncing=e.payload.on;if(pag==='ajustes'&&!document.activeElement?.matches('main input'))render()});
  await tenta(async()=>{const tudo=[call('now_playing').then(agora),loadItens(),call('update_state').then(x=>up=x),call('sug').then(x=>sg=x),call('nota_pend').then(x=>nt=x),...lig];
    conf=await call('settings');await leFundo();tema();await Promise.all(tudo);if(conf.ext==='1')await exVe()});
  navega();await tenta(render);faixaUp();faixaSug();await tenta(alvo);
  if(conf.vista!==conf.version){tenta(()=>call('set_setting',{k:'vista',v:conf.version}));if(conf.vista||itens.length)tenta(novidades)}
  call('pronto',{info:{app:conf.version,janela:navigator.userAgent,itens:itens.length,titulo:$('#main h1')?.textContent,tocando}});
})();
