// Leva o recado da pagina para o Tsuzuku neste PC. Nao fala com nenhum outro endereco.
const APP = 'http://127.0.0.1:47814/', abas = new Map();
async function app(rota, dados) {
  const r = await fetch(APP + rota, { method: 'POST', body: JSON.stringify({ ...dados, versao: chrome.runtime.getManifest().version }), signal: AbortSignal.timeout(4000) });
  if (!r.ok) throw 0;
  return r.json();
}
const estado = v => chrome.storage.session.set(v).catch(() => {});
async function oi() {
  try {
    const r = await app('oi', {});
    await estado({ ligado: true });
    // o app atualizou a pasta da extensao: carrega a nova, uma vez so por versao
    const { tentei } = await chrome.storage.local.get('tentei');
    if (r.versao !== chrome.runtime.getManifest().version && tentei !== r.versao) { await chrome.storage.local.set({ tentei: r.versao }); chrome.runtime.reload(); }
  } catch { await estado({ ligado: false }); }
}
chrome.runtime.onInstalled.addListener(oi);
chrome.runtime.onStartup.addListener(oi);
chrome.tabs?.onRemoved.addListener(id => { if (abas.delete(id)) app('saiu', { aba: id }).catch(() => {}); });

chrome.runtime.onMessage.addListener((m, de, fim) => {
  const id = de.tab?.id;
  (async () => {
    if (m.t === 'oi') { await oi(); return chrome.storage.session.get(['ligado', 'vendo', 'achou']); }
    if (m.t === 'resposta') return app('resposta', { k: m.k, nota: m.nota ?? null, sim: !!m.sim });
    const a = abas.get(id) || {};
    if (m.t === 'saiu') { if (de.frameId === 0 || a.video) { abas.delete(id); await app('saiu', { aba: id }); } return; }
    // na Crunchyroll o nome vem da pagina e o tempo vem do quadro do video
    if (m.obra) a.obra = m.obra;
    if (m.video) a.video = m.video;
    abas.set(id, a);
    if (!m.video || !a.obra) return;
    const o = a.obra, r = await app('estado', { aba: id, site: m.site, nome: o.nome, temp: o.temp ?? null, temp_nome: o.tempNome || '', ep: o.ep ?? null, titulo: o.titulo || '', filme: !!o.filme, ...m.video });
    await estado({ ligado: true, vendo: { ...o, site: m.site }, achou: r.achou });
    return r;
  })().then(fim, () => { estado({ ligado: false }); fim(null); });
  return true;
});
