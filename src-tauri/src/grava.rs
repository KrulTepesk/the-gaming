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
    pub voz: bool,
    /// Quanto fica na memoria, em segundos.
    pub guarda: i64,
    /// So para teste: codifica no processador mesmo tendo placa.
    pub sem_placa: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alvo {
    pub pid: u32,
    pub hwnd: isize,
}

/// Uma faixa de som, 48 kHz estereo, com a hora certa de cada amostra.
pub struct Trilha {
    pub nome: &'static str,
    buf: VecDeque<i16>,
    ini: i64,
    max: usize,
    pub picos: VecDeque<(i64, f32)>, // volume de cada quarto de segundo
    soma: (f64, u32, i64),
}

const FOLGA: i64 = SEG / 25; // 40 ms

impl Trilha {
    pub fn nova(nome: &'static str, guarda: i64) -> Self {
        Trilha { nome, buf: VecDeque::new(), ini: 0, max: guarda as usize * 96_000, picos: VecDeque::new(), soma: (0.0, 0, 0) }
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
                som |= y.unsigned_abs() > 8;
            }
        }
        som.then_some(v)
    }
}

/// Soma as faixas sem estourar.
pub fn mistura(l: &[Vec<i16>]) -> Vec<i16> {
    let n = l.iter().map(|x| x.len()).max().unwrap_or(0);
    (0..n).map(|i| {
        let s: f32 = l.iter().map(|x| x.get(i).copied().unwrap_or(0) as f32 / 32768.0).sum();
        // ate 0,8 passa igual; acima disso, dobra devagar em vez de cortar
        let a = s.abs();
        let y = if a <= 0.8 { a } else { 0.8 + 0.2 * (1.0 - (-(a - 0.8) / 0.2).exp()) };
        (y.copysign(s) * 32767.0) as i16
    }).collect()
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
    /// O que foi acontecendo, para entender um problema depois.
    pub passos: Mutex<Vec<String>>,
}

impl Estado {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn passo(&self, t: &str) {
        let mut v = self.passos.lock().unwrap();
        if v.len() < 40 {
            v.push(t.to_string());
        }
    }
    pub fn poe_quadro(&self, q: Quadro, guarda: i64) {
        self.quadros.fetch_add(1, SeqCst);
        self.bytes.fetch_add(q.dados.len() as u64, SeqCst);
        self.ultimo.store(q.t, SeqCst);
        let mut v = self.video.lock().unwrap();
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

pub struct Gravador {
    pub alvo: Alvo,
    pub st: Arc<Estado>,
    fios: Vec<std::thread::JoinHandle<()>>,
}

#[derive(Clone, Debug)]
pub struct Salvo {
    pub seg: f64,
    pub faixas: Vec<&'static str>,
}

impl Gravador {
    pub fn liga(alvo: Alvo, cfg: Cfg) -> Gravador {
        let st: Arc<Estado> = Default::default();
        let fios = imp::fios(alvo, &cfg, &st);
        Gravador { alvo, st, fios }
    }
    /// De quando ate quando da para salvar agora.
    pub fn tem(&self) -> Option<(i64, i64)> {
        let v = self.st.video.lock().unwrap();
        Some((v.front()?.t, v.back()?.t))
    }
    pub fn erro(&self) -> Option<String> {
        self.st.erro.lock().unwrap().clone()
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
    #[cfg(not(windows))]
    if let Ok(f) = std::env::var("TG_GRAVA") {
        let _ = path.parent().map(std::fs::create_dir_all);
        std::fs::copy(f, path).map_err(|e| e.to_string())?;
        return Ok(Salvo { seg: (ate - de) as f64 / SEG as f64, faixas: vec!["Tudo", "Jogo"] });
    }
    let q: Vec<Quadro> = {
        let v = st.video.lock().unwrap();
        let i = v.iter().rposition(|x| x.chave && x.t <= de).or_else(|| v.iter().position(|x| x.chave)).ok_or("Ainda não tem nada gravado.")?;
        v.iter().skip(i).take_while(|x| x.t <= ate).map(|x| Quadro { dados: x.dados.clone(), t: x.t, chave: x.chave }).collect()
    };
    let (Some(a), Some(b)) = (q.first().map(|x| x.t), q.last().map(|x| x.t)) else { return Err("Ainda não tem nada gravado.".into()) };
    if b - a < SEG {
        return Err("Ainda não tem nada gravado.".into());
    }
    let fim = b + (b - a) / (q.len() as i64 - 1).max(1);
    let l: Vec<Arc<Mutex<Trilha>>> = st.sons.lock().unwrap().clone();
    let (mut nomes, mut pcm) = (vec![], vec![]);
    for t in l {
        let t = t.lock().unwrap();
        if let Some(v) = t.tira(a, fim) {
            nomes.push(t.nome);
            pcm.push(v);
        }
    }
    let mut sons = vec![];
    if pcm.len() > 1 {
        nomes.insert(0, "Tudo");
        pcm.insert(0, mistura(&pcm));
    }
    for (n, p) in nomes.iter().zip(&pcm) {
        let (asc, pacotes, pula) = imp::aac(p)?;
        sons.push(Som { nome: n, asc, pacotes, pula });
    }
    drop(pcm);
    let (w, h) = *st.tam.lock().unwrap();
    let cab = st.cab.lock().unwrap().clone();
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
    Ok(Salvo { seg: (fim - a) as f64 / SEG as f64, faixas: nomes })
}

#[cfg(windows)]
#[path = "grava_win.rs"]
mod imp;
#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn fios(_: Alvo, c: &Cfg, st: &Arc<Estado>) -> Vec<std::thread::JoinHandle<()>> {
        let (st, c) = (st.clone(), c.clone());
        *st.tam.lock().unwrap() = (1920, 1080);
        *st.quem.lock().unwrap() = "NVIDIA de teste".into();
        st.placa.store(true, SeqCst);
        vec![std::thread::spawn(move || while !st.para.load(SeqCst) {
            st.poe_quadro(Quadro { dados: Arc::new(vec![0; 100]), t: agora(), chave: true }, c.guarda);
            st.novos.fetch_add(1, SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(100));
        })]
    }
    pub fn aac(_: &[i16]) -> Result<(Vec<u8>, Vec<Vec<u8>>, u32), String> { Err("Só no Windows.".into()) }
    pub fn agora() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64 / 100 }
    pub fn janela(_: &[String]) -> Option<Alvo> { std::env::var("TG_GRAVA").ok().map(|_| Alvo { pid: 1, hwnd: 1 }) }
    pub fn toca(_: bool) {}
    pub fn calmo() {}
    pub fn janela_steam() -> Option<Alvo> { janela(&[]) }
}
#[allow(unused_imports)] // a prova do gravador usa
pub use imp::aac;
pub use imp::{agora, calmo, janela, janela_steam, toca};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trilha_no_tempo_certo() {
        let mut t = Trilha::nova("x", 10);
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
        let v = mistura(&[vec![30_000, 100, -30_000], vec![30_000, 100, -30_000]]);
        assert!(v[0] > 26_000 && v[1] >= 199 && v[1] <= 200 && v[2] < -26_000);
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
}
