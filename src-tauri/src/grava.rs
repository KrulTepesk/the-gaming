//! Grava o jogo o tempo todo na memoria, para poder guardar o que acabou de acontecer.
//! Usa a captura do proprio Windows: nada entra no jogo e nada le a memoria dele.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::mp4::{self, Quadro, Som};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

pub const SEG: i64 = 10_000_000; // o relogio do Windows anda em 100 ns

#[derive(Clone, Debug, PartialEq)]
pub struct Cfg {
    /// Altura maxima do video.
    pub altura: u32,
    pub fps: u32,
    pub mbps: u32,
    pub mic: bool,
    /// Qual microfone (o codigo do Windows). Vazio: o que o Discord ou o TeamSpeak estiver usando, ou o de chamadas.
    pub mic_id: String,
    pub voz: bool,
    /// Tudo o que sai nos fones, e nao so o jogo e a conversa.
    pub pc: bool,
    /// So mede os sons, para o medidor das opcoes: nao grava imagem.
    pub so_som: bool,
    /// Quanto fica na memoria, em segundos.
    pub guarda: i64,
    /// O teste mostrou que este PC so aguenta o nivel leve.
    pub so_leve: bool,
    /// Comeca direto na qualidade escolhida e nao freia (teste de quadros por segundo).
    pub direto: bool,
}

impl Cfg {
    /// Os niveis, do mais leve ao escolhido: (altura, quadros, Mbps).
    pub fn niveis(&self) -> Vec<(u32, u32, u32)> {
        let leve = (720, 30, 6);
        if self.so_leve { vec![leve] } else { vec![leve, (self.altura, self.fps, self.mbps)] }
    }
}

/// O peso da gravacao em um segundo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Medida {
    /// Imagens novas que o jogo entregou, quadros gravados e perdidos.
    pub novos: u32,
    pub quadros: u32,
    pub perdidos: u32,
    /// Tempo parado esperando a placa, em ms: o normal e o pior do segundo.
    pub placa: f32,
    pub placa_max: f32,
    /// Quanto o Windows atrasou para acordar o gravador, em ms.
    pub atraso: f32,
    pub atraso_max: f32,
    /// Uso do processador, em % de um nucleo.
    pub cpu: f32,
    pub frente: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    Nada,
    Sobe,
    Desce,
    Para,
}

/// Decide se a gravacao pode subir, precisa baixar ou tem de desligar.
#[derive(Default)]
pub struct Freio {
    seg: u32,
    ruins: u32,
    limpos: u32,
    normal: Vec<u32>,
    pub freou: bool,
    pub motivo: String,
}
impl Freio {
    /// Comecou um nivel: os primeiros segundos nao contam.
    pub fn troca(&mut self) {
        (self.seg, self.ruins, self.limpos) = (0, 0, 0);
        self.normal.clear();
    }
    pub fn passo(&mut self, m: &Medida, fps: u32, nivel: usize, ultimo: usize) -> Acao {
        self.seg += 1;
        if self.seg <= 3 {
            return Acao::Nada;
        }
        let quadro = 1000.0 / fps as f32;
        let mut n = self.normal.clone();
        n.sort_unstable();
        let base = n.get(n.len() / 2).copied().unwrap_or(0);
        let motivo = if m.placa > quadro * 0.6 {
            format!("a placa demorou {:.0} ms por quadro", m.placa)
        } else if m.atraso > 12.0 {
            format!("o Windows atrasou {:.0} ms", m.atraso)
        } else if m.cpu > 70.0 {
            format!("o gravador usou {:.0}% de um núcleo", m.cpu)
        } else if m.perdidos * 4 > fps {
            format!("{} quadros perdidos num segundo", m.perdidos)
        } else if m.frente && n.len() >= 10 && m.novos >= 3 && m.novos * 5 < base * 2 {
            // tela parada (carregando, menu) nao conta: ai quase nao chega imagem
            format!("o jogo caiu de {base} para {} imagens por segundo", m.novos)
        } else {
            String::new()
        };
        if motivo.is_empty() {
            self.ruins = 0;
            self.limpos += 1;
            if m.frente && m.novos >= 3 {
                self.normal.push(m.novos);
                if self.normal.len() > 60 {
                    self.normal.remove(0);
                }
            }
            if nivel < ultimo && !self.freou && self.seg >= 20 && self.limpos >= 10 {
                return Acao::Sobe;
            }
            return Acao::Nada;
        }
        (self.ruins, self.limpos) = (self.ruins + 1, 0);
        if self.ruins < 3 {
            return Acao::Nada;
        }
        self.motivo = motivo;
        self.freou = true;
        if nivel > 0 { Acao::Desce } else { Acao::Para }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alvo {
    pub pid: u32,
    pub hwnd: isize,
}

/// O erro que o freio deixa quando desliga.
pub const PESOU: &str = "A gravação estava pesando no jogo, então desliguei ela nesta partida.";

/// Uma faixa de som, 48 kHz estereo, com a hora certa de cada amostra.
pub struct Trilha {
    pub nome: &'static str,
    pub grupo: Grupo,
    /// De onde vem: o codigo do aparelho (microfones e saidas).
    pub id: String,
    /// O nome dele para a pessoa.
    pub de: String,
    /// Por que nao tem som, se nao tem.
    pub aviso: Option<String>,
    /// O mais alto desde a ultima leitura, e quando teve som pela ultima vez.
    pub alto: u16,
    pub som_em: i64,
    buf: VecDeque<i16>,
    ini: i64,
    max: usize,
    pub picos: VecDeque<(i64, f32)>, // volume de cada quarto de segundo
    soma: (f64, u32, i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grupo {
    /// Uma saida de som do PC inteira.
    Pc,
    Jogo,
    Voz,
    Mic,
    /// Um programa qualquer que nao e o jogo nem a conversa: musica, navegador...
    Outro,
}

/// Abaixo disso e silencio.
pub const MUDO: u16 = 8;

const FOLGA: i64 = SEG / 25; // 40 ms

impl Trilha {
    pub fn nova(nome: &'static str, grupo: Grupo, guarda: i64) -> Self {
        Trilha { nome, grupo, id: String::new(), de: String::new(), aviso: None, alto: 0, som_em: 0, buf: VecDeque::new(), ini: 0, max: guarda as usize * 96_000, picos: VecDeque::new(), soma: (0.0, 0, 0) }
    }
    fn fim(&self) -> i64 {
        self.ini + (self.buf.len() as i64 / 2) * SEG / 48_000
    }
    /// `t`: quando a primeira amostra tocou.
    pub fn poe(&mut self, t: i64, s: &[i16]) {
        let mut s = &s[..s.len() & !1];
        if self.buf.is_empty() {
            self.ini = t;
        }
        let d = t - self.fim();
        if d > FOLGA {
            // ficou um tempo sem som: preenche com silencio
            let n = ((d as i128 * 48_000 / SEG as i128) as usize * 2).min(self.max);
            if n == self.max {
                self.buf.clear();
                self.ini = t;
            } else {
                self.buf.extend(std::iter::repeat_n(0i16, n));
            }
        } else if d < -FOLGA {
            s = &s[(((-d) as i128 * 48_000 / SEG as i128) as usize * 2).min(s.len())..];
        }
        self.buf.extend(s);
        let m = s.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0);
        self.alto = self.alto.max(m);
        if m > MUDO {
            self.som_em = t;
        }
        if self.buf.len() > self.max {
            let n = (self.buf.len() - self.max + 1) & !1;
            self.buf.drain(..n);
            self.ini += (n as i64 / 2) * SEG / 48_000;
        }
        self.soma.0 += s.iter().map(|x| (*x as f64 / 32768.0).powi(2)).sum::<f64>();
        self.soma.1 += s.len() as u32;
        if self.soma.1 >= 24_000 {
            self.picos.push_back((t, (self.soma.0 / self.soma.1 as f64).sqrt() as f32));
            self.soma = (0.0, 0, 0);
            if self.picos.len() > 480 {
                self.picos.pop_front();
            }
        }
    }
    /// O pedaco pedido, com silencio onde nao houver som. `None` se nada tocou nele.
    pub fn tira(&self, de: i64, ate: i64) -> Option<Vec<i16>> {
        let n = ((ate - de).max(0) as i128 * 48_000 / SEG as i128) as usize * 2;
        let mut v = vec![0i16; n];
        let p = ((de - self.ini) as i128 * 48_000 / SEG as i128) as i64 * 2;
        let mut som = false;
        let (a, b) = self.buf.as_slices();
        for (i, x) in v.iter_mut().enumerate() {
            let k = p + i as i64;
            if k >= 0 {
                let k = k as usize;
                let y = if k < a.len() { a[k] } else if let Some(y) = b.get(k - a.len()) { *y } else { break };
                *x = y;
                som |= y.unsigned_abs() > MUDO;
            }
        }
        som.then_some(v)
    }
}

/// Soma as faixas, cada uma com o seu volume, sem estourar.
pub fn mistura(l: &[(&[i16], f32)]) -> Vec<i16> {
    let n = l.iter().map(|x| x.0.len()).max().unwrap_or(0);
    (0..n).map(|i| {
        let s: f32 = l.iter().map(|x| x.0.get(i).copied().unwrap_or(0) as f32 / 32768.0 * x.1).sum();
        // ate 0,8 passa igual; acima disso, dobra devagar em vez de cortar
        let a = s.abs();
        let y = if a <= 0.8 { a } else { 0.8 + 0.2 * (1.0 - (-(a - 0.8) / 0.2).exp()) };
        (y.copysign(s) * 32767.0) as i16
    }).collect()
}

/// Quanto aumentar um som que ficou baixo demais. Nunca abaixa, e nao mexe no que ja esta bom.
/// `chao`: abaixo desse volume (em dB) e so ruido, entao nao aumenta. `teto`: o maximo, em dB.
pub fn ganho(l: &[&[i16]], chao: f32, teto: f32) -> f32 {
    const ALVO: f32 = -20.0;
    let n = l.iter().map(|x| x.len()).max().unwrap_or(0);
    let v = |i: usize| l.iter().map(|x| x.get(i).copied().unwrap_or(0) as f32 / 32768.0).sum::<f32>();
    // o volume de cada meio segundo, e o ponto mais alto de cada 10 ms
    let (mut vol, mut alto) = (vec![], vec![]);
    let mut i = 0;
    while i < n {
        let f = (i + 48_000).min(n);
        vol.push(((i..f).map(|k| v(k).powi(2)).sum::<f32>() / (f - i) as f32).sqrt());
        i = f;
    }
    alto.extend((0..n.div_ceil(960)).map(|b| (b * 960..((b + 1) * 960).min(n)).map(|k| v(k).abs()).fold(0.0, f32::max)));
    vol.sort_by(f32::total_cmp);
    alto.sort_by(f32::total_cmp);
    let (Some(a), Some(p)) = (vol.get(vol.len() * 9 / 10), alto.get(alto.len() * 98 / 100)) else { return 1.0 };
    let db = 20.0 * a.max(1e-7).log10();
    if db < chao || db > ALVO - 3.0 {
        return 1.0;
    }
    let g = 10f32.powf((ALVO - db).min(teto) / 20.0);
    g.min(0.9 / p.max(1e-6)).max(1.0)
}

/// Os sons de um clipe viram as faixas do arquivo. A primeira e a que todo mundo ouve: tudo junto.
/// `pc`: vale o som inteiro dos fones; se ele nao veio, usa o jogo e a conversa.
pub fn faixas(l: &[(&'static str, Grupo, Vec<i16>)], pc: bool) -> Vec<(&'static str, Vec<i16>)> {
    let do_grupo = |g: &[Grupo]| l.iter().filter(|x| g.contains(&x.1)).map(|x| &x.2[..]).collect::<Vec<_>>();
    let (saida, mic) = (do_grupo(&[Grupo::Pc]), do_grupo(&[Grupo::Mic]));
    let inteiro = pc && !saida.is_empty();
    let base = if inteiro { saida } else { do_grupo(&[Grupo::Jogo, Grupo::Voz, Grupo::Outro]) };
    // o jogo, a conversa e o resto sobem juntos, para continuar na proporcao que a pessoa ouviu
    let (gb, gm) = (ganho(&base, -75.0, 36.0), ganho(&mic, -50.0, 18.0));
    let com = |v: &[&'_ [i16]], g: f32| v.iter().map(|x| (x.to_vec(), g)).collect::<Vec<_>>();
    let soma = |v: Vec<(Vec<i16>, f32)>| mistura(&v.iter().map(|x| (&x.0[..], x.1)).collect::<Vec<_>>());
    let mut r = vec![];
    if base.is_empty() && mic.is_empty() {
        return r;
    }
    r.push(("Tudo", soma([com(&base, gb), com(&mic, gm)].concat())));
    for (n, g, v) in l.iter().filter(|x| ![Grupo::Pc, Grupo::Outro].contains(&x.1)) {
        r.push((*n, mistura(&[(&v[..], if *g == Grupo::Mic { gm } else { gb })])));
    }
    // todos os outros programas numa faixa so
    let outros = do_grupo(&[Grupo::Outro]);
    if !outros.is_empty() {
        r.push(("PC", soma(com(&outros, gb))));
    }
    if inteiro && !mic.is_empty() {
        r.push(("Tudo sem o microfone", soma(com(&base, gb))));
    }
    // com um som so, "Tudo" e ele: nao repete
    if r.len() == 2 && !inteiro {
        r.remove(0);
    }
    r
}

#[derive(Default)]
pub struct Estado {
    pub para: AtomicBool,
    /// O jogo fechou ou a captura caiu.
    pub acabou: AtomicBool,
    pub video: Mutex<VecDeque<Quadro>>,
    pub sons: Mutex<Vec<Arc<Mutex<Trilha>>>>,
    pub cab: Mutex<Vec<u8>>,
    pub tam: Mutex<(u32, u32)>,
    pub quem: Mutex<String>,
    pub placa: AtomicBool,
    pub erro: Mutex<Option<String>>,
    pub quadros: AtomicU64,
    pub perdidos: AtomicU64,
    /// Quadros novos que o jogo entregou.
    pub novos: AtomicU64,
    pub bytes: AtomicU64,
    pub ultimo: AtomicI64,
    pub desligados: AtomicU32,
    /// O clipe leva o som inteiro dos fones.
    pub pc: AtomicBool,
    /// O jogo estava na frente no ultimo segundo.
    pub frente: AtomicBool,
    /// Um clipe esta sendo escrito agora.
    pub salvando: AtomicBool,
    /// Quando a captura deu o ultimo sinal de vida.
    pub pulso: AtomicI64,
    /// 0 = leve; 1 = a qualidade escolhida.
    pub nivel: AtomicU32,
    /// Por que baixou ou desligou.
    pub freio: Mutex<String>,
    /// Linhas para o relatorio.
    pub linhas: Mutex<Vec<String>>,
}

impl Estado {
    pub fn linha(&self, t: String) {
        self.linhas.lock().unwrap().push(t);
    }
    /// Outro tamanho de video: o que estava guardado nao cabe no mesmo arquivo.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn recomeca(&self, tam: (u32, u32)) {
        let mut v = self.video.lock().unwrap();
        v.clear();
        self.cab.lock().unwrap().clear();
        *self.tam.lock().unwrap() = tam;
    }
    pub fn poe_quadro(&self, q: Quadro, guarda: i64) {
        self.quadros.fetch_add(1, SeqCst);
        self.bytes.fetch_add(q.dados.len() as u64, SeqCst);
        let mut v = self.video.lock().unwrap();
        self.ultimo.store(q.t, SeqCst);
        let lim = q.t - guarda * SEG;
        if v.is_empty() && !q.chave {
            return;
        }
        v.push_back(q);
        // sem quadro-chave novo, a fila cresceria para sempre
        if v[0].t < lim - 60 * SEG {
            v.clear();
            return;
        }
        // o primeiro da fila e sempre um quadro-chave
        while let Some(p) = v.iter().skip(1).position(|x| x.chave).map(|x| x + 1).filter(|p| v[*p].t <= lim) {
            v.drain(..p);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Salvo {
    pub seg: f64,
    /// Quantas faixas de som.
    pub faixas: usize,
}

/// A gravacao de verdade. No app, ela roda num processo separado (gravador.rs).
pub struct Gravador {
    pub st: Arc<Estado>,
    fios: Vec<std::thread::JoinHandle<()>>,
}

impl Gravador {
    pub fn liga(alvo: Alvo, cfg: Cfg) -> Gravador {
        let st: Arc<Estado> = Default::default();
        st.pc.store(cfg.pc, SeqCst);
        let fios = imp::fios(alvo, &cfg, &st);
        Gravador { st, fios }
    }
    pub fn para(&mut self) {
        self.st.para.store(true, SeqCst);
        for f in self.fios.drain(..) {
            let _ = f.join();
        }
    }
}
impl Drop for Gravador {
    fn drop(&mut self) {
        self.para();
    }
}

/// Grava em `path` o trecho pedido (comeca no quadro-chave mais perto, antes do pedido).
pub fn salva(st: &Estado, de: i64, ate: i64, path: &Path) -> Result<Salvo, String> {
    st.salvando.store(true, SeqCst);
    let r = escreve(st, de, ate, path);
    st.salvando.store(false, SeqCst);
    r
}

fn escreve(st: &Estado, de: i64, ate: i64, path: &Path) -> Result<Salvo, String> {
    #[cfg(not(windows))]
    if let Ok(f) = std::env::var("TG_GRAVA") {
        let _ = path.parent().map(std::fs::create_dir_all);
        std::fs::copy(f, path).map_err(|e| e.to_string())?;
        return Ok(Salvo { seg: (ate - de) as f64 / SEG as f64, faixas: 2 });
    }
    let (q, (w, h), cab): (Vec<Quadro>, _, _) = {
        let v = st.video.lock().unwrap();
        let i = v.iter().rposition(|x| x.chave && x.t <= de).or_else(|| v.iter().position(|x| x.chave)).ok_or("Ainda não tem nada gravado.")?;
        (v.iter().skip(i).take_while(|x| x.t <= ate).map(|x| Quadro { dados: x.dados.clone(), t: x.t, chave: x.chave }).collect(), *st.tam.lock().unwrap(), st.cab.lock().unwrap().clone())
    };
    let (Some(a), Some(b)) = (q.first().map(|x| x.t), q.last().map(|x| x.t)) else { return Err("Ainda não tem nada gravado.".into()) };
    if b - a < SEG {
        return Err("Ainda não tem nada gravado.".into());
    }
    let fim = b + (b - a) / (q.len() as i64 - 1).max(1);
    let l: Vec<Arc<Mutex<Trilha>>> = st.sons.lock().unwrap().clone();
    let pcm: Vec<_> = l.iter().filter_map(|t| { let t = t.lock().unwrap(); t.tira(a, fim).map(|v| (t.nome, t.grupo, v)) }).collect();
    let mut sons = vec![];
    for (nome, p) in faixas(&pcm, st.pc.load(SeqCst)) {
        let (asc, pacotes, pula) = imp::aac(&p)?;
        sons.push(Som { nome, asc, pacotes, pula });
    }
    drop(pcm);
    let quantas = sons.len();
    st.linha(format!("clipe salvo com: {}", if quantas == 0 { "nenhum som".into() } else { sons.iter().map(|x| x.nome).collect::<Vec<_>>().join(", ") }));
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|_| "Não consegui criar a pasta dos clipes.")?;
    }
    // com outro nome ate terminar: a tela nao mostra clipe pela metade
    let tmp = path.with_extension("gravando");
    let r = (|| {
        let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
        mp4::grava(&mut f, w, h, &q, fim, &sons, &cab)?;
        f.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Não consegui salvar o clipe: {e}"));
    }
    Ok(Salvo { seg: (fim - a) as f64 / SEG as f64, faixas: quantas })
}

#[cfg(windows)]
#[path = "grava_win.rs"]
mod imp;
#[cfg(windows)]
#[path = "grava_som.rs"]
mod som;
#[cfg(windows)]
pub use som::microfones;
#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn fios(_: Alvo, c: &Cfg, st: &Arc<Estado>) -> Vec<std::thread::JoinHandle<()>> {
        let (st, c) = (st.clone(), c.clone());
        *st.tam.lock().unwrap() = (1920, 1080);
        *st.quem.lock().unwrap() = "NVIDIA de teste".into();
        st.placa.store(true, SeqCst);
        st.frente.store(true, SeqCst);
        let n = c.niveis().len() as u32 - 1;
        for (nome, g, id, de) in [("Som do PC", Grupo::Pc, "s1", "Fones (HyperX)"), ("Jogo", Grupo::Jogo, "", ""), ("Microfone", Grupo::Mic, "m1", "Microfone (HyperX)"), ("Microfone", Grupo::Mic, "m2", "Microfone (JBL)"), ("Discord", Grupo::Voz, "", ""), ("TeamSpeak", Grupo::Voz, "", "")] {
            if g == Grupo::Mic && (!c.mic || !c.so_som && id != if c.mic_id.is_empty() { "m1" } else { &c.mic_id }) {
                continue;
            }
            let mut t = Trilha::nova(nome, g, 5);
            (t.id, t.de) = (id.into(), de.into());
            t.aviso = match nome { "TeamSpeak" => Some("Fechado".into()), "Microfone" if id == "m2" => Some("O microfone está mudo.".into()), _ => None };
            st.sons.lock().unwrap().push(Arc::new(Mutex::new(t)));
        }
        if c.so_som {
            return vec![std::thread::spawn(move || while !st.para.load(SeqCst) {
                for t in st.sons.lock().unwrap().iter() {
                    let mut t = t.lock().unwrap();
                    if t.aviso.is_none() { t.alto = 3000 + (agora() / 1_000_000 % 9) as u16 * 900; }
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            })];
        }
        vec![std::thread::spawn(move || while !st.para.load(SeqCst) {
            // de mentira: sobe depois de 3 s; com o arquivo, pesa e desliga
            if st.quadros.load(SeqCst) == 30 {
                st.nivel.store(n, SeqCst);
            }
            if std::path::Path::new("/tmp/tg-pesa").exists() && !c.direto {
                *st.freio.lock().unwrap() = "a placa demorou 30 ms por quadro".into();
                *st.erro.lock().unwrap() = Some(PESOU.into());
                st.acabou.store(true, SeqCst);
                return;
            }
            st.poe_quadro(Quadro { dados: Arc::new(vec![0; 100]), t: agora(), chave: true }, c.guarda);
            st.linha(format!("n{} imagens 60", st.nivel.load(SeqCst)));
            st.novos.fetch_add(1, SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(100));
        })]
    }
    pub fn aac(_: &[i16]) -> Result<(Vec<u8>, Vec<Vec<u8>>, u32), String> { Err("Só no Windows.".into()) }
    pub fn agora() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64 / 100 }
    pub fn janela(_: &[String]) -> Option<Alvo> { std::env::var("TG_GRAVA").ok().map(|_| Alvo { pid: 1, hwnd: 1 }) }
    pub fn toca(_: bool) {}
    pub fn hora() -> String { "00:00:00".into() }
    pub fn janela_steam() -> Option<Alvo> { janela(&[]) }
    /// (codigo, nome)
    pub fn microfones() -> Vec<(String, String)> { vec![("m1".into(), "Microfone (HyperX)".into()), ("m2".into(), "Microfone (JBL)".into())] }
}
#[allow(unused_imports)] // a prova do gravador usa
pub use imp::aac;
#[cfg(not(windows))]
pub use imp::microfones;
pub use imp::{agora, hora, janela, janela_steam, toca};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trilha_no_tempo_certo() {
        let mut t = Trilha::nova("x", Grupo::Jogo, 10);
        t.poe(0, &vec![1000; 96_000]); // 1 s
        t.poe(SEG + 1000, &vec![2000; 9_600]); // quase colado: emenda
        assert_eq!(t.fim(), SEG + SEG / 10);
        t.poe(2 * SEG, &vec![3000; 96_000]); // buraco vira silencio
        let v = t.tira(SEG, 3 * SEG).unwrap();
        assert!(v.len() == 192_000 && v[0] == 2000 && v[20_000] == 0 && v[96_000] == 3000 && v[191_999] == 3000);
        t.poe(2 * SEG + SEG / 2, &vec![4000; 96_000]); // repetido: joga fora o que ja tinha
        assert_eq!(t.fim(), 3 * SEG + SEG / 2);
        assert!(t.tira(50 * SEG, 51 * SEG).is_none());
        t.poe(20 * SEG, &vec![5; 9_600]);
        assert!(t.ini == 20 * SEG && t.buf.len() == 9_600);
        for i in 0..200 {
            t.poe(20 * SEG + (i + 1) * SEG / 10, &vec![7; 9_600]);
        }
        assert!(t.buf.len() <= 960_000 && t.fim() - t.ini <= 10 * SEG);
        assert!((t.fim() - (40 * SEG + SEG / 10)).abs() < 1000);
    }
    #[test]
    fn mistura_nao_estoura() {
        let v = mistura(&[(&[30_000, 100, -30_000], 1.0), (&[30_000, 100, -30_000], 1.0)]);
        assert!(v[0] > 26_000 && v[1] >= 199 && v[1] <= 200 && v[2] < -26_000);
    }
    #[test]
    fn som_baixo_sobe_e_o_bom_fica() {
        let tom = |v: f32, n: usize| (0..n).flat_map(|i| { let x = ((i as f32 * 0.05).sin() * v * 32767.0) as i16; [x, x] }).collect::<Vec<i16>>();
        let db = |v: &[i16]| 10.0 * (v.iter().map(|x| (*x as f64 / 32768.0).powi(2)).sum::<f64>() / v.len() as f64).log10();
        // como nos clipes dele: o jogo perto de -50 dB
        let baixo = tom(0.0045, 240_000);
        assert!((-51.0..-49.0).contains(&db(&baixo)));
        let g = ganho(&[&baixo], -75.0, 36.0);
        assert!((-21.0..-19.0).contains(&db(&mistura(&[(&baixo, g)]))), "{g}");
        assert_eq!(ganho(&[&tom(0.3, 240_000)], -75.0, 36.0), 1.0);
        assert_eq!(ganho(&[&tom(0.0005, 240_000)], -50.0, 18.0), 1.0, "chiado de microfone nao sobe");
        assert_eq!(ganho(&[], -75.0, 36.0), 1.0);
        // um grito no meio nao pode estourar
        let mut m = tom(0.02, 240_000);
        let p = m.len() / 2;
        m[p..p + 40_000].copy_from_slice(&tom(0.8, 20_000));
        assert!(ganho(&[&m], -75.0, 36.0) < 1.2);
    }
    #[test]
    fn faixas_do_clipe() {
        let v = |x: i16| vec![x; 96_000];
        let n = |l: &[(&'static str, Grupo, Vec<i16>)], pc| faixas(l, pc).into_iter().map(|x| (x.0, x.1[500])).collect::<Vec<_>>();
        let (p, j, m, d) = (("Som do PC", Grupo::Pc, v(7000)), ("Jogo", Grupo::Jogo, v(4000)), ("Microfone", Grupo::Mic, v(5000)), ("Discord", Grupo::Voz, v(3000)));
        let perto = |a: Vec<(&str, i16)>, b: &[(&str, i16)]| assert!(a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.0 == y.0 && (x.1 - y.1).abs() <= 2), "{a:?} {b:?}");
        // o som do PC ja tem o jogo e o Discord dentro: nao soma duas vezes
        perto(n(&[p.clone(), j.clone(), m.clone(), d.clone()], true), &[("Tudo", 12000), ("Jogo", 4000), ("Microfone", 5000), ("Discord", 3000), ("Tudo sem o microfone", 7000)]);
        // o Windows nao separou o Discord: ele continua no "Tudo"
        perto(n(&[p.clone(), j.clone()], true), &[("Tudo", 7000), ("Jogo", 4000)]);
        perto(n(&[p.clone(), j.clone(), m.clone(), d.clone()], false), &[("Tudo", 12000), ("Jogo", 4000), ("Microfone", 5000), ("Discord", 3000)]);
        perto(n(&[j.clone(), d.clone()], true), &[("Tudo", 7000), ("Jogo", 4000), ("Discord", 3000)]);
        perto(n(&[j.clone()], false), &[("Jogo", 4000)]);
        perto(n(&[p], true), &[("Tudo", 7000)]);
        let (p, o) = (("Som do PC", Grupo::Pc, v(9000)), ("PC", Grupo::Outro, v(1000)));
        perto(n(&[p, j.clone(), d, o.clone(), o.clone()], true), &[("Tudo", 9000), ("Jogo", 4000), ("Discord", 3000), ("PC", 2000)]);
        perto(n(&[j, o], true), &[("Tudo", 5000), ("Jogo", 4000), ("PC", 1000)]);
        assert!(faixas(&[], true).is_empty());
    }
    #[test]
    fn fila_comeca_no_quadro_chave() {
        let e = Estado::default();
        for i in 0..600i64 {
            e.poe_quadro(Quadro { dados: Arc::new(vec![0]), t: i * SEG / 60, chave: i % 60 == 0 }, 4);
        }
        let v = e.video.lock().unwrap();
        assert!(v[0].chave && v[0].t == 5 * SEG && v.len() == 300);
        drop(v);
        for i in 600..60_000i64 {
            e.poe_quadro(Quadro { dados: Arc::new(vec![0]), t: i * SEG / 60, chave: false }, 4);
        }
        assert!(e.video.lock().unwrap().len() < 4_000, "sem quadro-chave, nao cresce sem parar");
    }

    #[test]
    fn freio_sobe_desce_e_para() {
        let bom = Medida { novos: 60, quadros: 60, placa: 0.5, atraso: 0.4, cpu: 4.0, frente: true, ..Default::default() };
        let roda = |f: &mut Freio, m: &Medida, n: usize, nivel| (0..n).map(|_| f.passo(m, 60, nivel, 1)).find(|a| *a != Acao::Nada);
        let mut f = Freio::default();
        assert_eq!(roda(&mut f, &bom, 19, 0), None);
        assert_eq!(roda(&mut f, &bom, 1, 0), Some(Acao::Sobe));
        f.troca();
        // um engasgo solto nao faz nada; tres segundos seguidos, sim
        let ruim = Medida { placa: 14.0, ..bom.clone() };
        assert_eq!(roda(&mut f, &bom, 30, 1), None);
        assert_eq!(roda(&mut f, &ruim, 2, 1), None);
        assert_eq!(roda(&mut f, &bom, 5, 1), None);
        assert_eq!(roda(&mut f, &ruim, 3, 1), Some(Acao::Desce));
        f.troca();
        assert_eq!(roda(&mut f, &bom, 120, 0), None, "depois de frear, nao sobe mais");
        assert_eq!(roda(&mut f, &ruim, 3, 0), Some(Acao::Para));
        assert!(f.motivo.contains("14 ms"));
        // o jogo despencou, mesmo com o gravador leve
        let mut f = Freio { freou: true, ..Default::default() };
        assert_eq!(roda(&mut f, &bom, 30, 1), None);
        assert_eq!(roda(&mut f, &Medida { novos: 0, ..bom.clone() }, 60, 1), None, "tela parada nao conta");
        assert_eq!(roda(&mut f, &Medida { novos: 5, frente: false, ..bom.clone() }, 60, 1), None);
        assert_eq!(roda(&mut f, &Medida { novos: 12, ..bom.clone() }, 3, 1), Some(Acao::Desce));
        assert_eq!(Cfg { altura: 1080, fps: 60, mbps: 16, mic: true, mic_id: String::new(), voz: true, pc: true, so_som: false, guarda: 1, so_leve: true, direto: false }.niveis(), [(720, 30, 6)]);
    }
}
