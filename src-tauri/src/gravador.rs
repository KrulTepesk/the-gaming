//! O gravador roda num processo separado, com prioridade baixa. Se ele travar ou pesar, o app fecha so ele.
//! Os dois conversam por linhas de JSON: o app manda "salva" e "para"; o gravador conta como esta.
use crate::grava::{self, Alvo, Cfg, Estado, Salvo};
use crate::sys;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// O gravador visto pelo app.
pub struct Gravador {
    pub alvo: Alvo,
    fala: Mutex<Option<ChildStdin>>,
    filho: Mutex<Child>,
    /// O ultimo estado contado.
    v: Mutex<Value>,
    picos: Mutex<HashMap<String, VecDeque<(i64, f32)>>>,
    espera: Mutex<HashMap<u64, mpsc::Sender<Result<Salvo, String>>>>,
    acabou: AtomicBool,
    visto: Mutex<Instant>,
    erro: Mutex<Option<String>>,
}

impl Gravador {
    pub fn liga(alvo: Alvo, cfg: &Cfg, relatorio: Option<&Path>) -> Result<Arc<Gravador>, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut c = Command::new(exe);
        c.arg("--grava").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        crate::player::discreto(&mut c);
        let mut f = c.spawn().map_err(|_| "O Windows não deixou abrir o gravador. O antivírus pode ter bloqueado.")?;
        sys::tie(&f);
        let (mut e, s) = (f.stdin.take().unwrap(), f.stdout.take().unwrap());
        let o = json!({"pid": alvo.pid, "hwnd": alvo.hwnd as i64, "altura": cfg.altura, "fps": cfg.fps, "mbps": cfg.mbps, "mic": cfg.mic, "mic_id": cfg.mic_id, "voz": cfg.voz, "pc": cfg.pc, "so_som": cfg.so_som, "guarda": cfg.guarda, "so_leve": cfg.so_leve, "direto": cfg.direto, "relatorio": relatorio});
        writeln!(e, "{o}").map_err(|_| "O gravador não respondeu.")?;
        let g = Arc::new(Gravador { alvo, fala: Mutex::new(Some(e)), filho: Mutex::new(f), v: Default::default(), picos: Default::default(), espera: Default::default(), acabou: AtomicBool::new(false), visto: Mutex::new(Instant::now()), erro: Mutex::new(None) });
        let w = Arc::downgrade(&g);
        std::thread::spawn(move || {
            for l in BufReader::new(s).lines().map_while(Result::ok) {
                let (Some(g), Ok(v)) = (w.upgrade(), serde_json::from_str::<Value>(&l)) else { break };
                g.ouve(v);
            }
            if let Some(g) = w.upgrade() {
                g.caiu("O gravador fechou sozinho.");
            }
        });
        Ok(g)
    }

    fn ouve(&self, mut v: Value) {
        *self.visto.lock().unwrap() = Instant::now();
        if let Some(id) = v["salvo"].as_u64() {
            if let Some(t) = self.espera.lock().unwrap().remove(&id) {
                let _ = t.send(match v["erro"].as_str() {
                    Some(e) => Err(e.into()),
                    None => Ok(Salvo { seg: v["seg"].as_f64().unwrap_or(0.0), faixas: v["faixas"].as_u64().unwrap_or(0) as usize }),
                });
            }
            return;
        }
        if let Value::Object(p) = v["picos"].take() {
            let mut m = self.picos.lock().unwrap();
            for (k, l) in p {
                let q = m.entry(k).or_default();
                q.extend(l.as_array().into_iter().flatten().filter_map(|x| Some((x[0].as_i64()?, x[1].as_f64()? as f32))));
                while q.len() > 480 {
                    q.pop_front();
                }
            }
        }
        if v["acabou"] == true {
            if let Some(e) = v["erro"].as_str() {
                *self.erro.lock().unwrap() = Some(e.into());
            }
            self.acabou.store(true, SeqCst);
        }
        *self.v.lock().unwrap() = v;
    }

    fn caiu(&self, e: &str) {
        if !self.acabou.swap(true, SeqCst) {
            self.erro.lock().unwrap().get_or_insert(e.into());
        }
        self.espera.lock().unwrap().clear();
    }

    /// Parou de gravar? Um gravador que nao da sinal e fechado aqui.
    pub fn acabou(&self) -> bool {
        if !self.acabou.load(SeqCst) && self.visto.lock().unwrap().elapsed() > Duration::from_secs(8) {
            let _ = self.filho.lock().unwrap().kill();
            self.caiu("O gravador travou, então fechei só ele.");
        }
        self.acabou.load(SeqCst)
    }
    pub fn erro(&self) -> Option<String> {
        self.erro.lock().unwrap().clone()
    }
    pub fn estado(&self) -> Value {
        self.v.lock().unwrap().clone()
    }
    pub fn picos(&self, n: &str) -> Vec<(i64, f32)> {
        self.picos.lock().unwrap().get(n).map(|q| q.iter().copied().collect()).unwrap_or_default()
    }
    pub fn quadros(&self) -> u64 {
        self.v.lock().unwrap()["quadros"].as_u64().unwrap_or(0)
    }
    /// A partir de quando da para salvar.
    pub fn desde(&self) -> Option<i64> {
        self.v.lock().unwrap()["desde"].as_i64()
    }
    fn diz(&self, v: Value) -> bool {
        self.fala.lock().unwrap().as_mut().is_some_and(|f| writeln!(f, "{v}").and_then(|_| f.flush()).is_ok())
    }
    /// Para de capturar. O que esta na memoria ainda pode ser salvo.
    pub fn para(&self) {
        self.diz(json!({"para": true}));
    }
    pub fn salva(&self, de: i64, ate: i64, path: &Path) -> Result<Salvo, String> {
        static N: AtomicU64 = AtomicU64::new(1);
        let (id, (tx, rx)) = (N.fetch_add(1, SeqCst), mpsc::channel());
        self.espera.lock().unwrap().insert(id, tx);
        if !self.diz(json!({"salva": id, "de": de, "ate": ate, "path": path})) {
            return Err("O gravador já tinha fechado.".into());
        }
        rx.recv_timeout(Duration::from_secs(120)).map_err(|_| "O gravador fechou antes de salvar o clipe.".to_string())?
    }
}

impl Drop for Gravador {
    fn drop(&mut self) {
        // fechar a conversa ja faz ele sair; se nao sair, e fechado
        *self.fala.lock().unwrap() = None;
        let mut f = self.filho.lock().unwrap();
        for _ in 0..30 {
            if matches!(f.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = f.kill();
        let _ = f.wait();
    }
}

/// O processo do gravador: `--grava`.
pub fn filho() {
    sys::init();
    let mut l = std::io::stdin().lock().lines().map_while(Result::ok);
    let Some(o) = l.next().and_then(|x| serde_json::from_str::<Value>(&x).ok()) else { return };
    let n = |k: &str| o[k].as_i64().unwrap_or(0);
    let b = |k: &str| o[k] == true;
    let cfg = Cfg { altura: n("altura") as u32, fps: n("fps") as u32, mbps: n("mbps") as u32, mic: b("mic"), mic_id: o["mic_id"].as_str().unwrap_or("").into(), voz: b("voz"), pc: b("pc"), so_som: b("so_som"), guarda: n("guarda"), so_leve: b("so_leve"), direto: b("direto") };
    let rel = o["relatorio"].as_str().map(PathBuf::from);
    let ritmo = if cfg.so_som { 120 } else { 500 };
    let mut g = grava::Gravador::liga(Alvo { pid: n("pid") as u32, hwnd: n("hwnd") as isize }, cfg);
    let st = g.st.clone();
    let fim = Arc::new(AtomicBool::new(false));
    let (s2, f2) = (st.clone(), fim.clone());
    let conta = std::thread::spawn(move || conta(&s2, &f2, rel, ritmo));
    for v in l.filter_map(|x| serde_json::from_str::<Value>(&x).ok()) {
        if v["para"] == true {
            g.para();
        } else if let Some(id) = v["salva"].as_u64() {
            // um de cada vez, aqui mesmo: a captura esta em outro fio
            let r = match (v["de"].as_i64(), v["ate"].as_i64(), v["path"].as_str()) {
                (Some(d), Some(a), Some(p)) => grava::salva(&st, d, a, Path::new(p)),
                _ => Err("Pedido estranho.".into()),
            };
            escreve(&match r {
                Ok(x) => json!({"salvo": id, "seg": x.seg, "faixas": x.faixas}),
                Err(e) => json!({"salvo": id, "erro": e}),
            });
        }
    }
    // o app fechou ou nao precisa mais
    g.para();
    fim.store(true, SeqCst);
    let _ = conta.join();
}

fn escreve(v: &Value) {
    let mut s = std::io::stdout().lock();
    let _ = writeln!(s, "{v}").and_then(|_| s.flush());
}

/// Conta para o app como esta a gravacao e escreve o relatorio.
fn conta(st: &Estado, fim: &AtomicBool, rel: Option<PathBuf>, ritmo: u64) {
    let mut ate: HashMap<&'static str, i64> = HashMap::new();
    if let Some(p) = &rel {
        // guarda as ultimas partidas, sem crescer para sempre
        if std::fs::metadata(p).is_ok_and(|m| m.len() > 1_500_000) {
            let _ = std::fs::rename(p, p.with_extension("antigo.txt"));
        }
    }
    let mut arq = rel.and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok());
    let mut anota = |l: Vec<String>| {
        if let Some(a) = arq.as_mut().filter(|_| !l.is_empty()) {
            let h = grava::hora();
            let _ = a.write_all(l.iter().map(|x| format!("{h} {x}\n")).collect::<String>().as_bytes());
        }
    };
    anota(vec![format!("---- Tsuzuku {} ----", env!("CARGO_PKG_VERSION"))]);
    let mut ultima = false;
    loop {
        // a captura parou no meio de um pedido a placa: desiste dela
        let p = st.pulso.load(SeqCst);
        if p > 0 && grava::agora() - p > 8 * grava::SEG && !st.acabou.load(SeqCst) {
            st.linha("a placa de vídeo não respondeu por 8 segundos: desliga".into());
            *st.erro.lock().unwrap() = Some("A placa de vídeo parou de responder à gravação.".into());
            st.acabou.store(true, SeqCst);
        }
        anota(std::mem::take(&mut *st.linhas.lock().unwrap()));
        let mut picos = serde_json::Map::new();
        let mut sons = vec![];
        for t in st.sons.lock().unwrap().iter() {
            let mut t = t.lock().unwrap();
            sons.push(json!({"nome": t.nome, "id": t.id, "de": t.de, "alto": std::mem::take(&mut t.alto), "aviso": t.aviso}));
            // so estes dois servem para achar os momentos barulhentos
            if !["Jogo", "Microfone"].contains(&t.nome) {
                continue;
            }
            let u = ate.entry(t.nome).or_insert(0);
            let l: Vec<Value> = t.picos.iter().filter(|x| x.0 > *u).map(|x| json!([x.0, x.1])).collect();
            *u = t.picos.back().map(|x| x.0).unwrap_or(*u);
            picos.insert(t.nome.into(), json!(l));
        }
        let acabou = st.acabou.load(SeqCst);
        let e = json!({"quadros": st.quadros.load(SeqCst), "novos": st.novos.load(SeqCst), "perdidos": st.perdidos.load(SeqCst), "mb": st.bytes.load(SeqCst) / 1_000_000,
            "quem": *st.quem.lock().unwrap(), "placa": st.placa.load(SeqCst), "tam": *st.tam.lock().unwrap(), "nivel": st.nivel.load(SeqCst), "frente": st.frente.load(SeqCst), "freio": *st.freio.lock().unwrap(),
            "erro": *st.erro.lock().unwrap(), "acabou": acabou, "desde": st.video.lock().unwrap().front().map(|x| x.t), "picos": picos, "sons": sons});
        escreve(&e);
        if ultima {
            return;
        }
        ultima = fim.load(SeqCst);
        std::thread::sleep(Duration::from_millis(if ultima { 0 } else { ritmo }));
    }
}
