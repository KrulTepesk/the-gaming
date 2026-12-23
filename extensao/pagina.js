// Descobre o episodio aberto e em que ponto ele esta, e mostra a pergunta da nota no fim.
// So le o nome, o episodio e o tempo do video. Nada de senha, conta ou outras paginas.
(() => {
  'use strict';
  const H = location.hostname, topo = window === window.top, $ = (s, e = document) => e.querySelector(s), txt = s => $(s)?.textContent?.trim() || '';
  const SITE = H.includes('netflix') ? 'Netflix' : /primevideo|amazon/.test(H) ? 'Prime Video' : H.includes('disney') ? 'Disney+' : H.includes('crunchyroll') ? 'Crunchyroll' : 'HBO Max';
  const TE = /(?:\b[ST]|Season|Temporada|Temp\.?)\s*(\d+)\s*[:,.\-–]?\s*(?:Ep(?:is[oó]dio|isode|\.)?|E|Cap(?:[ií]tulo|\.)?)\s*\.?\s*(\d+)/i, SE = /^\s*(?:Ep(?:is[oó]dio|isode|\.)?|E)\s*\.?\s*(\d+)\b/i;
  let dentro = null;
  document.addEventListener('tsuzuku-dados', e => { try { dentro = JSON.parse(e.detail); } catch {} });
  const linha = (nome, l, mais = {}) => { if (!nome) return null; const m = TE.exec(l || ''), s = !m && SE.exec(l || ''); return { nome, ...(m ? { temp: +m[1], ep: +m[2] } : s ? { ep: +s[1] } : { filme: !l }), titulo: (l || '').replace(m?.[0] ?? s?.[0] ?? '', '').replace(/^[\s:.,\-–]+/, ''), ...mais }; };

  const LE = {
    Netflix() {
      if (!/\/watch\//.test(location.pathname)) return null;
      if (dentro?.onde === location.pathname) return dentro;
      const e = $('[data-uia="video-title"]');
      if (!e) return null;
      const h = $('h4', e)?.textContent?.trim(), s = [...e.querySelectorAll('span')].map(x => x.textContent.trim());
      return h ? linha(h, s.join(' ')) : linha(e.textContent.trim(), '');
    },
    'Prime Video'() {
      const nome = txt('.atvwebplayersdk-title-text');
      if (nome) return linha(nome.replace(/\s+-?\s*(?:Season|Temporada)\s+\d+\s*$/i, ''), txt('.atvwebplayersdk-episode-info') || txt('.atvwebplayersdk-subtitle-text'));
      return null;
    },
    'HBO Max'() {
      const nome = txt('[data-testid="player-ux-asset-title"]');
      return nome ? linha(nome, [txt('[data-testid="player-ux-season-episode"]'), txt('[data-testid="player-ux-asset-subtitle"]')].filter(Boolean).join(' ')) : null;
    },
    'Disney+'() {
      if (!/\/(play|video)\//.test(location.pathname)) return null;
      if (dentro?.onde === location.pathname) return linha(dentro.nome, dentro.linha, { pos: dentro.pos, dur: dentro.dur });
      return linha(txt('.title-field'), txt('.subtitle-field'));
    },
    Crunchyroll() {
      const id = location.pathname.match(/\/watch\/([A-Z0-9]+)/i)?.[1];
      if (!id) return null;
      for (const s of document.querySelectorAll('script[type="application/ld+json"]')) {
        try {
          for (const j of [JSON.parse(s.textContent)].flat()) if (j?.partOfSeries?.name && String(j['@id'] || j.url || '').includes(id))
            return { nome: j.partOfSeries.name, temp: +j.partOfSeason?.seasonNumber || null, tempNome: j.partOfSeason?.name || '', ep: j.episodeNumber != null ? +j.episodeNumber : null, titulo: j.name || '' };
        } catch {}
      }
      const nome = txt('.show-title-link h4') || txt('a[href*="/series/"] h4') || txt('a > h4');
      return nome ? linha(nome, txt('h1.title') || 'episódio') : null;
    },
  };
  // o nome some junto com os controles: guarda o ultimo desta pagina
  let ult = null, ultOnde = '', ultV = null;
  function dados() {
    let m = null;
    try { m = LE[SITE](); } catch {}
    const v = video();
    // no Prime o endereco nao muda de um episodio para o outro: o video novo e que conta
    if (m) [ult, ultOnde, ultV] = [m, location.pathname, v?.src];
    else if (ultOnde !== location.pathname || SITE === 'Prime Video' && v && v.src !== ultV) ult = null;
    return m || ult;
  }
  const video = () => [...document.querySelectorAll('video')].filter(v => Number.isFinite(v.duration) && v.duration >= 240 && v.clientWidth > 200).sort((a, b) => a.paused - b.paused || b.clientWidth - a.clientWidth)[0];

  let vivo = true, tinha = false;
  async function manda(m) {
    try { return await chrome.runtime.sendMessage(m); } catch { if (!chrome.runtime?.id) { vivo = false; clearInterval(tique); } }
  }
  async function passo() {
    if (document.visibilityState === 'hidden' && !tinha) return;
    const d = topo || H !== 'static.crunchyroll.com' ? dados() : null, v = video();
    const t = v && { pos: d?.pos > 0 ? d.pos : v.currentTime, dur: d?.dur > 0 ? d.dur : v.duration, tocando: !v.paused, fim: v.ended };
    if (!d && !t) { if (tinha) { tinha = false; manda({ t: 'saiu' }); } return; }
    tinha = true;
    const r = await manda({ t: 'estado', site: SITE, obra: d, video: t });
    if (r?.pede && t) pergunta(r.pede);
  }
  const tique = setInterval(passo, 3000);
  addEventListener('pagehide', () => { if (tinha) manda({ t: 'saiu' }); });

  /* ---------- a pergunta, em cima do video ---------- */
  let aberta = null;
  function pergunta(p) {
    if (aberta?.k === p.k) return;
    aberta?.tira();
    const h = document.createElement('div'), s = h.attachShadow({ mode: 'closed' });
    h.style.cssText = 'all:initial;position:fixed;left:50%;top:7%;transform:translateX(-50%);z-index:2147483647';
    s.innerHTML = `<style>
      .c{font:500 15px/1.4 "Segoe UI",system-ui,sans-serif;color:#f3efe4;background:#191b22f7;border-radius:10px;padding:16px 20px;text-align:center;box-shadow:0 8px 34px #000a;max-width:520px}
      b{font-weight:700}p{margin:0 0 12px;font-size:17px}.n{display:flex;gap:5px;justify-content:center}
      button{font:inherit;font-weight:700;color:inherit;background:#2d313c;border:0;border-radius:6px;cursor:pointer;height:38px;min-width:38px;padding:0 6px;font-variant-numeric:tabular-nums}
      button:hover,button:focus-visible{background:#ff5347;color:#191b22;outline:0}.f{margin-top:12px;display:flex;gap:8px;justify-content:center}.f button{padding:0 14px}.f .l{background:none;color:#b9bcc6;text-decoration:underline;text-underline-offset:3px;font-weight:500}</style>
      <div class="c"><p></p><div class="n"></div><div class="f"></div></div>`;
    const P = s.querySelector('p'), N = s.querySelector('.n'), F = s.querySelector('.f'), b = document.createElement('b');
    b.textContent = p.titulo;
    const oq = p.filme ? '' : `o episódio ${String(p.num).replace('.', ',')} de `;
    if (p.nota) P.append(p.filme ? 'Que nota você dá para ' : `Que nota você dá para ${oq}`, b, '?', ...(p.marcar ? [document.createElement('br'), Object.assign(document.createElement('span'), { textContent: 'A nota também marca como visto.', style: 'font-size:14px;color:#b9bcc6' })] : []));
    else P.append(p.filme ? 'Marcar ' : `Marcar ${oq}`, b, ' como visto?');
    const bt = (t, onde, v, c = '') => { const x = document.createElement('button'); x.textContent = t; x.className = c; x.onclick = () => responde(v); onde.append(x); };
    if (p.nota) for (let i = 1; i <= 10; i++) bt(i, N, { nota: i, sim: true });
    if (p.marcar) bt(p.nota ? 'Só marcar' : 'Marcar', F, { sim: true });
    bt(p.marcar ? 'Não marcar' : 'Agora não', F, { sim: false }, 'l');
    // o clique nao pode chegar no player, que pausaria o video
    for (const e of ['click', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'dblclick', 'keydown', 'keyup']) h.addEventListener(e, x => x.stopPropagation());
    const poe = () => { const pai = document.fullscreenElement && document.fullscreenElement.tagName !== 'VIDEO' ? document.fullscreenElement : document.body; if (h.parentNode !== pai) pai.append(h); };
    const tira = () => { clearTimeout(T); clearInterval(I); h.remove(); aberta = null; };
    let T; const I = setInterval(poe, 700), prazo = () => { clearTimeout(T); T = setTimeout(tira, 75000); };
    h.addEventListener('mousemove', prazo);
    async function responde(v) {
      const r = await manda({ t: 'resposta', k: p.k, ...v });
      if (r?.ok) return tira();
      P.textContent = 'O Tsuzuku não respondeu. Ele está aberto?';
    }
    poe(); prazo(); aberta = { k: p.k, tira };
  }
})();
