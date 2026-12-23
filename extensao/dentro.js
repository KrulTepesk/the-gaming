// Roda dentro da pagina da Netflix e do Disney+, que so mostram o nome do episodio com os controles na tela.
// Le o que a propria pagina ja carregou sobre o video aberto e passa para pagina.js.
(() => {
  const acha = (o, k) => { for (const x of k) o = o?.[x]; return o; };
  function netflix() {
    const id = location.pathname.match(/\/watch\/(\d+)/)?.[1];
    if (!id) return null;
    const vm = acha(window, ['netflix', 'appContext', 'state', 'playerApp'])?.getState?.()?.videoPlayer?.videoMetadata || {};
    for (const x of [vm[id], ...Object.values(vm)]) {
      const v = [x?._metadata?.video, x?._video, x?.video, x?._metadata].find(y => y?.title);
      if (!v) continue;
      if (!v.seasons) { if (String(v.id ?? v.currentEpisode ?? id) === id) return { nome: v.title, filme: v.type === 'movie' }; continue; }
      for (const s of v.seasons) for (const e of s.episodes || []) if (String(e.id ?? e.episodeId) === id) return { nome: v.title, temp: s.seq, ep: e.seq, titulo: e.title };
    }
    return null;
  }
  function disney() {
    const p = document.querySelector('disney-web-player')?.mediaPlayer, m = p?.mediaPlaybackCriteria?.metadata, t = p?.timeline?.info;
    if (!m?.title?.text) return null;
    return { nome: m.title.text, linha: m.subtitle?.text || '', pos: t?.playheadPositionMs / 1000, dur: t?.programDurationMs / 1000 };
  }
  setInterval(() => {
    let v = null;
    try { v = location.hostname.includes('netflix') ? netflix() : disney(); } catch {}
    if (v) document.dispatchEvent(new CustomEvent('tsuzuku-dados', { detail: JSON.stringify({ ...v, onde: location.pathname }) }));
  }, 2000);
})();
