chrome.runtime.sendMessage({ t: 'oi' }).then(s => {
  const $ = i => document.getElementById(i);
  $('e').textContent = s?.ligado ? 'Ligada ao Tsuzuku.' : 'O Tsuzuku está fechado neste PC, ou a extensão está desligada nos ajustes dele.';
  const v = s?.vendo;
  if (!s?.ligado || !v) return void ($('a').textContent = s?.ligado ? 'Abra um episódio na Netflix, Prime Video, HBO Max, Disney+ ou Crunchyroll.' : '');
  const b = document.createElement('b'); b.textContent = v.nome;
  $('v').append('Vendo ', b, v.filme ? '' : v.ep != null ? `, ${v.temp ? `T${v.temp} ` : ''}ep. ${v.ep}` : '', ` (${v.site})`);
  $('a').textContent = s.achou ? 'Está na sua estante.' : 'Não achei na sua estante. O Tsuzuku mostra um aviso para você escolher.';
});
