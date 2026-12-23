(()=>{
  if(window.top!==window)return;
  try{Object.defineProperty(window,'open',{value:()=>null,writable:false,configurable:false})}catch{}
  // clique que cobre a pagina inteira com um link de fora: ignora
  addEventListener('click',e=>{const a=e.target.closest?.('a[href]');if(!a)return;let u;try{u=new URL(a.href,location)}catch{return}
    const s=h=>h.split('.').slice(-2).join('.');if(/^https?:$/.test(u.protocol)&&s(u.hostname)!==s(location.hostname)&&!u.hostname.endsWith(location.hostname.replace(/^www\./,''))){e.preventDefault();e.stopImmediatePropagation()}},true);
  let v=+(localStorage.getItem('tg_v')||2),on=false,ac=0,t0=0;
  const passo=t=>{if(!on)return;const d=Math.min(60,t-t0);t0=t;ac+=v*25*d/1000;const n=Math.floor(ac);if(n){ac-=n;const y=scrollY;scrollBy(0,n);if(scrollY===y&&y+innerHeight>=document.documentElement.scrollHeight-4){liga(false);return}}requestAnimationFrame(passo)};
  const liga=x=>{on=x;b.r.textContent=on?'Parar':'Rolar';if(on){t0=performance.now();ac=0;requestAnimationFrame(passo)}};
  const prox=()=>{const L=[...document.querySelectorAll('a[href]')],ok=a=>!/^(#|javascript:)/i.test(a.getAttribute('href'))&&a.href!==location.href;
    const a=document.querySelector('a[rel=next]')||L.find(a=>ok(a)&&/^\W*(pr[oó]ximo|next|seguinte|avan[cç]ar)/i.test((a.textContent||a.title||a.ariaLabel||'').trim()))||L.find(a=>ok(a)&&/(^|[\s_-])next([\s_-]|$)/i.test(a.className));
    if(a)location.href=a.href;else{b.p.textContent='Não achei';setTimeout(()=>b.p.textContent='Próximo',1500)}};
  const vel=d=>{v=Math.max(1,Math.min(20,v+d));try{localStorage.setItem('tg_v',v)}catch{}b.n.textContent=v};
  const b={};
  const monta=()=>{
    if(!document.body||b.h?.isConnected)return;
    b.h=document.createElement('div');const s=b.h.attachShadow({mode:'closed'}),c=document.createElement('div');
    const css=(e,o)=>Object.assign(e.style,o);
    css(b.h,{position:'fixed',right:'16px',bottom:'16px',zIndex:2147483647});
    css(c,{display:'flex',gap:'2px',background:'#191b22',color:'#f3efe4',borderRadius:'8px',padding:'4px',font:'600 14px "Segoe UI",sans-serif',boxShadow:'0 3px 14px #0009',opacity:.92});
    const bt=(t,f,l)=>{const e=document.createElement('button');e.textContent=t;e.setAttribute('aria-label',l||t);css(e,{all:'unset',padding:'8px 11px',borderRadius:'5px',cursor:'pointer'});e.onmouseenter=()=>e.style.background='#343945';e.onmouseleave=()=>e.style.background='';e.onclick=ev=>{ev.stopPropagation();f()};c.append(e);return e};
    b.r=bt(on?'Parar':'Rolar',()=>liga(!on));bt('−',()=>vel(-1),'Mais devagar');b.n=document.createElement('span');b.n.textContent=v;css(b.n,{padding:'8px 2px',minWidth:'18px',textAlign:'center'});c.append(b.n);bt('+',()=>vel(1),'Mais rápido');b.p=bt('Próximo',prox);
    s.append(c);document.documentElement.append(b.h);
  };
  addEventListener('DOMContentLoaded',monta);addEventListener('load',monta);setInterval(monta,2000);
})();
