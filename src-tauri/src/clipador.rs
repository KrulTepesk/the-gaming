//! Quem decide quando gravar, e quando o que foi gravado vira clipe.
use crate::grava::{self, Alvo, Cfg, Estado, Gravador, SEG};
use crate::lol::{self, Lance, Lol, Regras, Talvez};
use crate::{corte, db, fps, local, sys, App, R};
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const TECLA: &str = "Alt+F8";

struct Vivo {
    g: Gravador,
    jogo: String,
    lol: bool,
}

static VIVO: Mutex<Option<Vivo>> = Mutex::new(None);
/// O jogo da estante que esta aberto agora.
static JOGO: AtomicI64 = AtomicI64::new(0);
/// 0 = normal; 1 = teste de FPS, sem gravar; 2 = teste, gravando.
static TESTE: AtomicU8 = AtomicU8::new(0);
static MUDOU: AtomicBool = AtomicBool::new(true);
static TESTANDO: AtomicBool = AtomicBool::new(false);
static ERRO: Mutex<Option<String>> = Mutex::new(None);
static FILA: Mutex<Vec<(Arc<Estado>, Lance, String, &'static str)>> = Mutex::new(vec![]);

pub fn jogo(id: Option<i64>) {
    JOGO.store(id.unwrap_or(0), SeqCst);
}
pub fn mudou() {
    MUDOU.store(true, SeqCst);
}

struct Opc {
    liga: bool,
    seg: i64,
    cfg: Cfg,
    regras: Regras,
    talvez: bool,
    som: bool,
}

fn opcoes(a: &App) -> Opc {
    let c = a.db.lock().unwrap();
    let s = |k: &str| db::setting(&c, k);
    let seg = s("g_seg").and_then(|x| x.parse().ok()).unwrap_or(30i64).clamp(10, 180);
    let (altura, mbps) = match s("g_q").as_deref() { Some("leve") => (720, 8), Some("alta") => (1440, 30), _ => (1080, 16) };
    Opc {
        liga: s("grava").as_deref() == Some("1"),
        seg,
        cfg: Cfg { altura, mbps, fps: 60, mic: s("g_mic").as_deref() != Some("0"), voz: s("g_voz").as_deref() != Some("0"), guarda: seg.max(90) + 15, sem_placa: false },
        regras: Regras::le(s("g_lol")),
        talvez: s("g_talvez").as_deref() != Some("0"),
        som: s("g_som").as_deref() != Some("0"),
    }
}

const LOL: &str = "league of legends.exe";

/// A janela a gravar, o nome do jogo e se e o LoL.
fn procura(a: &App) -> Option<(Alvo, String, bool)> {
    // na partida, o LoL e outro programa, diferente do cliente
    if let Some(x) = grava::janela(&[LOL.into()]) {
        let n: Option<String> = a.db.lock().unwrap().query_row("SELECT title FROM items WHERE kind='jogo' AND title LIKE 'league of legends%' LIMIT 1", [], |r| r.get(0)).ok();
        return Some((x, n.unwrap_or("League of Legends".into()), true));
    }
    let id = JOGO.load(SeqCst);
    if id == 0 {
        return None;
    }
    let (t, exe, steam): (String, String, bool) = a.db.lock().unwrap().query_row("SELECT title, COALESCE(exe,''), COALESCE(source,'')='steam' FROM items WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?;
    if local::chave(&t) == "leagueoflegends" {
        return None; // so o cliente esta aberto
    }
    let l: Vec<String> = exe.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
    let x = if l.is_empty() && steam { grava::janela_steam() } else { grava::janela(&l) }?;
    Some((x, t, false))
}

pub fn roda(app: AppHandle, a: App) {
    sys::init();
    let mut o = opcoes(&a);
    let (mut t_acha, mut t_opc, mut t_seg) = (None::<Instant>, Instant::now(), Instant::now());
    let passou = |t: &Option<Instant>, s: u64| t.is_none_or(|x| x.elapsed() >= Duration::from_secs(s));
    let (mut lo, mut quieto, mut sem_api, mut tv) = (Lol::default(), None::<Instant>, 0, Talvez::default());
    let (mut antes, mut falhou): (Option<Alvo>, Option<(Alvo, Instant, u32)>) = (None, None);
    let mut dito = Value::Null;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        if MUDOU.swap(false, SeqCst) || t_opc.elapsed() > Duration::from_secs(10) {
            t_opc = Instant::now();
            let n = opcoes(&a);
            if n.cfg != o.cfg {
                *VIVO.lock().unwrap() = None; // recomeca com as escolhas novas
                t_acha = None;
            }
            o = n;
        }
        let teste = TESTE.load(SeqCst);
        let quer = teste == 2 || o.liga && teste == 0;

        // terminou, caiu ou nao e mais para gravar
        let mut v = VIVO.lock().unwrap();
        if let Some(x) = v.as_ref() {
            let caiu = x.g.st.acabou.load(SeqCst);
            if caiu {
                if let Some(e) = x.g.erro() {
                    let n = falhou.filter(|f| f.0 == x.g.alvo).map(|f| f.2).unwrap_or(0) + 1;
                    falhou = Some((x.g.alvo, Instant::now(), n));
                    *ERRO.lock().unwrap() = Some(e);
                }
            }
            if caiu || !quer {
                let x = v.take().unwrap();
                drop(v);
                if let Some(l) = lo.fecha() {
                    FILA.lock().unwrap().push((x.g.st.clone(), l, x.jogo.clone(), "auto"));
                }
                drop(x); // espera os fios fecharem
                v = VIVO.lock().unwrap();
                antes = None;
            }
        }
        let tem = v.is_some();
        drop(v);

        if quer && passou(&t_acha, if tem { 5 } else if teste == 2 { 0 } else { 3 }) {
            t_acha = Some(Instant::now());
            let x = procura(&a);
            let atual = VIVO.lock().unwrap().as_ref().map(|v| v.g.alvo);
            match x {
                Some((al, nome, e_lol)) if atual != Some(al) => {
                    // tentou e nao deu: espera antes de insistir, e desiste depois de 3
                    let descansa = falhou.is_some_and(|f| f.0 == al && (f.2 >= 3 || f.1.elapsed() < Duration::from_secs(20)));
                    // a mesma janela duas vezes seguidas: nao e so a tela de abertura
                    if (antes == Some(al) || teste == 2) && !descansa {
                        let velho = VIVO.lock().unwrap().take();
                        drop(velho);
                        if falhou.is_none_or(|f| f.0 != al) {
                            *ERRO.lock().unwrap() = None;
                        }
                        lo = Lol::default();
                        tv = Talvez::default();
                        (sem_api, quieto) = (0, None);
                        *VIVO.lock().unwrap() = Some(Vivo { g: Gravador::liga(al, o.cfg.clone()), jogo: nome, lol: e_lol });
                    }
                    antes = Some(al);
                }
                Some(_) => {}
                None => antes = None,
            }
        }

        let vivo = VIVO.lock().unwrap().as_ref().map(|v| (v.g.st.clone(), v.jogo.clone(), v.lol));
        if let Some((st, nome, e_lol)) = &vivo {
            if teste == 0 && t_seg.elapsed() >= Duration::from_secs(1) {
                t_seg = Instant::now();
                if *e_lol && quieto.is_none_or(|q| q.elapsed() > Duration::from_secs(10)) {
                    match jogada(&mut lo, &o.regras) {
                        Ok(l) => {
                            (sem_api, quieto) = (0, None);
                            if let Some(l) = l {
                                tv.descansa(grava::agora());
                                FILA.lock().unwrap().push((st.clone(), l, nome.clone(), "auto"));
                            }
                        }
                        Err(assistindo) => {
                            sem_api += 1;
                            if assistindo {
                                quieto = Some(Instant::now());
                            }
                            // a partida acabou no meio da jogada
                            if sem_api == 3 {
                                if let Some(l) = lo.fecha() {
                                    FILA.lock().unwrap().push((st.clone(), l, nome.clone(), "auto"));
                                }
                                lo = Lol::default();
                            }
                        }
                    }
                }
                if o.talvez && !lo.tem_aberto() {
                    let p = |n: &str| -> Vec<(i64, f32)> { st.sons.lock().unwrap().iter().map(|t| t.lock().unwrap()).find(|t| t.nome == n).map(|t| t.picos.iter().copied().collect()).unwrap_or_default() };
                    if let Some(l) = tv.passo(grava::agora(), &p("Jogo"), &p("Microfone")) {
                        FILA.lock().unwrap().push((st.clone(), l, nome.clone(), "talvez"));
                    }
                }
            }
        }

        // so salva quando o fim do clipe ja aconteceu
        let agora = grava::agora();
        let prontos: Vec<_> = { let mut f = FILA.lock().unwrap(); let (p, r) = std::mem::take(&mut *f).into_iter().partition(|x| x.1.ate <= agora || x.0.acabou.load(SeqCst) || x.0.para.load(SeqCst)); *f = r; p };
        for (st, l, nome, tipo) in prontos {
            guarda(&app, &a, st, l, nome, tipo, o.som);
        }

        let e = estado();
        if e != dito {
            dito = e.clone();
            let _ = app.emit("gravando", e);
        }
    }
}

/// Pergunta ao LoL o que aconteceu. `Err(true)` = replay ou assistindo.
fn jogada(lo: &mut Lol, r: &Regras) -> Result<Option<Lance>, bool> {
    let g = lol::pede("gamestats").ok_or(false)?;
    let agora = grava::agora();
    let t = g["gameTime"].as_f64().ok_or(false)?;
    if lo.eu.is_empty() {
        let n = lol::pede("activeplayername").ok_or(false)?;
        let Some(n) = n.as_str().filter(|x| !x.is_empty()) else { return Err(true) };
        let l = lol::pede("playerlist").ok_or(false)?;
        lo.jogadores(n, &l);
    }
    let e = lol::pede("eventdata").ok_or(false)?;
    Ok(lo.passo(agora, t, &e, r))
}

pub fn estado() -> Value {
    let v = VIVO.lock().unwrap();
    let mut e = json!({"grava": false, "erro": *ERRO.lock().unwrap(), "testando": TESTANDO.load(SeqCst)});
    if let Some(x) = v.as_ref().filter(|x| x.g.st.quadros.load(SeqCst) > 0) {
        e["grava"] = json!(true);
        e["jogo"] = json!(x.jogo);
        e["quem"] = json!(*x.g.st.quem.lock().unwrap());
        e["placa"] = json!(x.g.st.placa.load(SeqCst));
        e["tam"] = json!(*x.g.st.tam.lock().unwrap());
    }
    e
}

/// Tudo o que ajuda a entender um problema.
pub fn detalhes() -> Value {
    let v = VIVO.lock().unwrap();
    let Some(x) = v.as_ref() else { return Value::Null };
    let s = &x.g.st;
    json!({"quadros": s.quadros.load(SeqCst), "novos": s.novos.load(SeqCst), "perdidos": s.perdidos.load(SeqCst), "mb": s.bytes.load(SeqCst) / 1_000_000, "passos": *s.passos.lock().unwrap(), "som": s.desligados.load(SeqCst),
        "faixas": s.sons.lock().unwrap().iter().map(|t| { let t = t.lock().unwrap(); json!([t.nome, t.picos.len()]) }).collect::<Vec<_>>()})
}

/// O atalho: guarda os ultimos segundos.
pub fn agora(app: &AppHandle, a: &App) -> R<()> {
    static ULT: AtomicI64 = AtomicI64::new(0);
    let o = opcoes(a);
    let t = grava::agora();
    // apertou duas vezes sem querer
    if t - ULT.swap(t, SeqCst) < SEG * 3 / 2 {
        return Ok(());
    }
    let v = VIVO.lock().unwrap().as_ref().filter(|x| x.g.tem().is_some()).map(|x| (x.g.st.clone(), x.jogo.clone()));
    let Some((st, nome)) = v else {
        if o.som {
            std::thread::spawn(|| grava::toca(false));
        }
        return Err(ERRO.lock().unwrap().clone().unwrap_or("Nenhum jogo sendo gravado agora.".into()));
    };
    guarda(app, a, st, Lance { de: t - o.seg * SEG, ate: t, nome: String::new() }, nome, "manual", o.som);
    Ok(())
}

fn guarda(app: &AppHandle, a: &App, st: Arc<Estado>, l: Lance, jogo: String, tipo: &'static str, som: bool) {
    let (app, a) = (app.clone(), a.clone());
    std::thread::spawn(move || {
        sys::init();
        grava::calmo();
        // um de cada vez, para nao pesar no jogo
        static VEZ: Mutex<()> = Mutex::new(());
        let _v = VEZ.lock().unwrap_or_else(|e| e.into_inner());
        match salva(&app, &a, &st, &l, &jogo, tipo) {
            Ok(Some(v)) => {
                if som && tipo != "talvez" {
                    grava::toca(true);
                }
                let _ = app.emit("clipou", v);
            }
            Ok(None) => {}
            Err(e) => {
                if som && tipo == "manual" {
                    grava::toca(false);
                }
                let _ = app.emit("clipou", json!({"erro": e}));
            }
        }
    });
}

fn salva(app: &AppHandle, a: &App, st: &Estado, l: &Lance, jogo: &str, tipo: &str) -> R<Option<Value>> {
    let ini = st.video.lock().unwrap().front().map(|x| x.t).unwrap_or(i64::MAX);
    if l.ate - SEG * 2 < ini {
        // aconteceu antes de comecar a gravar
        return if tipo == "manual" { Err("A gravação acabou de começar. Tente de novo em alguns segundos.".into()) } else { Ok(None) };
    }
    let quando: String = a.db.lock().unwrap().query_row("SELECT strftime('%Y.%m.%d - %H.%M.%S','now','localtime')", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    let nj = corte::limpo(jogo);
    let d = corte::pasta(app, a).join(&nj);
    let p = (1..).map(|n| d.join(format!("{nj} {quando}{}.mp4", if n > 1 { format!(" ({n})") } else { String::new() }))).find(|p| !p.exists()).unwrap();
    let s = grava::salva(st, l.de, l.ate, &p)?;
    let tam = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    let ps = p.display().to_string();
    let nome = Some(&l.nome).filter(|x| !x.is_empty() && tipo == "auto");
    a.db.lock().unwrap().execute("INSERT INTO clips(key,nome,tipo) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET nome=?2, tipo=?3", params![local::clip_chave(&ps, tam), nome, tipo]).map_err(|e| e.to_string())?;
    Ok(Some(json!({"path": ps, "jogo": jogo, "nome": nome, "tipo": tipo, "seg": s.seg, "faixas": s.faixas})))
}

/// Alterna a gravacao e conta os quadros do jogo. Leva pouco mais de um minuto.
pub fn testa_fps(app: AppHandle, a: App) -> R<()> {
    if TESTANDO.swap(true, SeqCst) {
        return Err("O teste já está rodando.".into());
    }
    let x = procura(&a);
    let Some((alvo, nome, _)) = x else {
        TESTANDO.store(false, SeqCst);
        return Err("Abra um jogo da sua estante primeiro e entre numa partida.".into());
    };
    std::thread::spawn(move || {
        sys::init();
        let r = mede(&app, &a, alvo).map(|mut v| { v["jogo"] = json!(nome); v });
        TESTE.store(0, SeqCst);
        TESTANDO.store(false, SeqCst);
        if let Ok(v) = &r {
            let _ = db::set_setting(&a.db.lock().unwrap(), "g_fps", &v.to_string());
        }
        if std::env::var("TG_AUTOTESTE").is_ok() {
            let _ = std::fs::write(a.dir.join("fps.json"), format!("{r:?}"));
        }
        grava::toca(r.is_ok());
        let _ = app.emit("fps", match r { Ok(v) => v, Err(e) => json!({"erro": e}) });
    });
    Ok(())
}

fn mede(app: &AppHandle, a: &App, alvo: Alvo) -> R<Value> {
    let rapido = cfg!(debug_assertions);
    let (vai, fase, pula) = if rapido { (1, 3, 1) } else { (6, 14, 4) };
    let arq = a.dir.join("fps.bin");
    let _ = (std::fs::remove_file(&arq), std::fs::remove_file(arq.with_extension("vai")));
    TESTE.store(1, SeqCst);
    fps::chama(alvo.pid, vai + fase * 4 + 2, &arq)?;
    let t = Instant::now();
    let ok = loop {
        if let Ok(x) = std::fs::read_to_string(arq.with_extension("vai")) {
            break x;
        }
        if t.elapsed() > Duration::from_secs(20) {
            return Err("O Windows não deixou contar os quadros.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if ok != "ok" {
        return Err(format!("O Windows não deixou contar os quadros ({ok})."));
    }
    std::thread::sleep(Duration::from_secs(vai));
    let mut fases = vec![];
    for n in 0..4u8 {
        let g = n % 2 == 1;
        TESTE.store(1 + g as u8, SeqCst);
        let _ = app.emit("fps", json!({"fase": n, "seg": fase}));
        let ini = grava::agora();
        std::thread::sleep(Duration::from_secs(fase));
        if g && !VIVO.lock().unwrap().as_ref().is_some_and(|v| v.g.st.quadros.load(SeqCst) > 0) {
            return Err(ERRO.lock().unwrap().clone().unwrap_or("A gravação não começou durante o teste.".into()));
        }
        fases.push((g, ini + pula * SEG, grava::agora()));
    }
    TESTE.store(0, SeqCst);
    let t = Instant::now();
    let b = loop {
        if let Ok(b) = std::fs::read(&arq) {
            break b;
        }
        if t.elapsed() > Duration::from_secs(20) {
            return Err("A contagem não terminou. Tente de novo.".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = (std::fs::remove_file(&arq), std::fs::remove_file(arq.with_extension("vai")));
    let l: Vec<i64> = b.chunks_exact(8).map(|x| i64::from_le_bytes(x.try_into().unwrap())).collect();
    fps::resultado(&l, &fases)
}
