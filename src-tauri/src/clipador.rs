//! Quem decide quando gravar, e quando o que foi gravado vira clipe.
use crate::grava::{self, Alvo, Cfg, PESOU, SEG};
use crate::gravador::Gravador;
use crate::lol::{self, Lance, Lol, Regras, Talvez};
use crate::{corte, db, fps, local, sys, App, R};
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const TECLA: &str = "Alt+F8";

struct Vivo {
    g: Arc<Gravador>,
    jogo: String,
    lol: bool,
    direto: bool,
}
impl Drop for Vivo {
    fn drop(&mut self) {
        // o que esta na fila ainda pode ser salvo: o processo so fecha depois
        self.g.para();
    }
}

static VIVO: Mutex<Option<Vivo>> = Mutex::new(None);
/// O jogo da estante que esta aberto agora.
static JOGO: AtomicI64 = AtomicI64::new(0);
/// 0 = normal; 1 = teste de FPS, sem gravar; 2 = teste, gravando.
static TESTE: AtomicU8 = AtomicU8::new(0);
static MUDOU: AtomicBool = AtomicBool::new(true);
static TESTANDO: AtomicBool = AtomicBool::new(false);
static ERRO: Mutex<Option<String>> = Mutex::new(None);
static FILA: Mutex<Vec<(Arc<Gravador>, Lance, String, &'static str)>> = Mutex::new(vec![]);

/// Em que pe esta o teste e por que nao esta gravando agora.
static AVISO: Mutex<Option<&'static str>> = Mutex::new(None);
/// Segundos que faltam no teste.
static FALTA: AtomicI64 = AtomicI64::new(-1);

pub fn jogo(id: Option<i64>) {
    JOGO.store(id.unwrap_or(0), SeqCst);
}
/// A pessoa ligou a gravacao: esquece o que deu errado antes.
pub fn de_novo() {
    LIGOU.store(true, SeqCst);
    mudou();
}
static LIGOU: AtomicBool = AtomicBool::new(false);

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
    /// Passou no teste de 3 minutos.
    testado: bool,
}

/// Quanto dura o teste, em segundos.
fn dura_teste() -> i64 {
    static T: OnceLock<i64> = OnceLock::new();
    *T.get_or_init(|| std::env::var("TG_GRAVA_TESTE").ok().and_then(|x| x.parse().ok()).unwrap_or(180))
}

/// O gravador novo chega desligado, uma vez so: ele precisa passar no teste primeiro.
pub fn prepara(c: &rusqlite::Connection) {
    if db::setting(c, "g_v").as_deref() != Some("2") {
        let _ = db::set_setting(c, "g_v", "2");
        let _ = db::set_setting(c, "grava", "0");
        let _ = c.execute("DELETE FROM settings WHERE k IN ('g_visto','g_teste')", []);
    }
}

fn opcoes(a: &App) -> Opc {
    let c = a.db.lock().unwrap();
    let s = |k: &str| db::setting(&c, k);
    let seg = s("g_seg").and_then(|x| x.parse().ok()).unwrap_or(30i64).clamp(10, 180);
    let t: Value = s("g_teste").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
    let (altura, mbps) = match s("g_q").as_deref() { Some("leve") => (720, 8), Some("alta") => (1440, 30), _ => (1080, 16) };
    Opc {
        liga: s("grava").as_deref() == Some("1"),
        seg,
        cfg: Cfg { altura, mbps, fps: 60, mic: s("g_mic").as_deref() != Some("0"), mic_id: s("g_micid").unwrap_or_default(), voz: s("g_voz").as_deref() != Some("0"), pc: s("g_pc").as_deref() != Some("0"), so_som: false, guarda: seg.max(90) + 15, so_leve: t["leve"] == true, direto: false },
        regras: Regras::le(s("g_lol")),
        talvez: s("g_talvez").as_deref() != Some("0"),
        som: s("g_som").as_deref() != Some("0"),
        testado: t["ok"] == true,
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

/// Encerra a gravacao. Esperar o processo fechar nao pode segurar a tela do app.
fn solta() {
    let v = VIVO.lock().unwrap().take();
    drop(v);
}

pub fn roda(app: AppHandle, a: App) {
    sys::init();
    let rel = a.dir.join("gravacao.txt");
    let mut o = opcoes(&a);
    let (mut t_acha, mut t_opc, mut t_seg) = (None::<Instant>, Instant::now(), Instant::now());
    let passou = |t: &Option<Instant>, s: u64| t.is_none_or(|x| x.elapsed() >= Duration::from_secs(s));
    let (mut lo, mut quieto, mut sem_api, mut tv) = (Lol::default(), None::<Instant>, 0, Talvez::default());
    // a janela vista e desde quando; a que deu errado e quantas vezes
    let (mut vista, mut falhou): (Option<(Alvo, Instant)>, Option<(Alvo, Instant, u32)>) = (None, None);
    // o teste: segundos ja gravados com o jogo na frente
    let mut prova: Option<f64> = None;
    let mut volta = Instant::now();
    let mut dito = Value::Null;
    let espera = if std::env::var("TG_AUTOTESTE").is_ok() || cfg!(not(windows)) { 2 } else { 15 };
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let passo = volta.elapsed().as_secs_f64();
        volta = Instant::now();
        if MUDOU.swap(false, SeqCst) || t_opc.elapsed() > Duration::from_secs(10) {
            t_opc = Instant::now();
            let n = opcoes(&a);
            if n.cfg != o.cfg {
                solta(); // recomeca com as escolhas novas
                t_acha = None;
            }
            if LIGOU.swap(false, SeqCst) {
                (falhou, t_acha) = (None, None);
                *ERRO.lock().unwrap() = None;
            }
            o = n;
        }
        let teste = TESTE.load(SeqCst);
        let quer = teste == 2 || o.liga && teste == 0;
        if !quer {
            *AVISO.lock().unwrap() = None;
        }

        // terminou, caiu ou nao e mais para gravar
        let g = VIVO.lock().unwrap().as_ref().map(|v| (v.g.clone(), v.jogo.clone(), v.direto));
        if let Some((g, nome, direto)) = &g {
            let caiu = g.acabou();
            if let Some(e) = g.erro().filter(|_| caiu) {
                // se o freio desligou, nesta partida nao tenta de novo
                let n = if e == PESOU { 3 } else { falhou.filter(|f| f.0 == g.alvo).map(|f| f.2).unwrap_or(0) + 1 };
                falhou = Some((g.alvo, Instant::now(), n));
                if !o.testado && !*direto && n >= 3 {
                    resultado(&app, &a, false, false, &e, g.estado()["freio"].as_str().unwrap_or(""));
                }
                *ERRO.lock().unwrap() = Some(e);
            }
            if caiu || !quer || *direto != (teste == 2) {
                if let Some(l) = lo.fecha() {
                    FILA.lock().unwrap().push((g.clone(), l, nome.clone(), "auto"));
                }
                solta();
                prova = None;
            }
        }
        let tem = VIVO.lock().unwrap().is_some();

        if quer && passou(&t_acha, if tem { 5 } else if teste == 2 { 0 } else { 3 }) {
            t_acha = Some(Instant::now());
            let atual = VIVO.lock().unwrap().as_ref().map(|v| v.g.alvo);
            match procura(&a) {
                Some((al, nome, e_lol)) if atual != Some(al) => {
                    local::EM_JOGO.store(true, SeqCst);
                    if vista.is_none_or(|v| v.0 != al) {
                        vista = Some((al, Instant::now()));
                    }
                    let desde = vista.unwrap().1.elapsed().as_secs();
                    // tentou e nao deu: espera antes de insistir, e desiste depois de 3
                    let descansa = falhou.is_some_and(|f| f.0 == al && (f.2 >= 3 || f.1.elapsed() < Duration::from_secs(20)));
                    let pode = teste == 2 || !descansa && pronto(&o, e_lol, desde, espera);
                    if pode {
                        solta();
                        if falhou.is_none_or(|f| f.0 != al) {
                            *ERRO.lock().unwrap() = None;
                        }
                        lo = Lol::default();
                        tv = Talvez::default();
                        (sem_api, quieto, prova) = (0, None, None);
                        let cfg = Cfg { direto: teste == 2, ..o.cfg.clone() };
                        match Gravador::liga(al, &cfg, Some(&rel)) {
                            Ok(g) => *VIVO.lock().unwrap() = Some(Vivo { g, jogo: nome, lol: e_lol, direto: teste == 2 }),
                            Err(e) => {
                                falhou = Some((al, Instant::now(), 3));
                                *ERRO.lock().unwrap() = Some(e);
                            }
                        }
                    }
                }
                Some(_) => {}
                None => {
                    vista = None;
                    *AVISO.lock().unwrap() = None;
                }
            }
        }

        let vivo = VIVO.lock().unwrap().as_ref().map(|v| (v.g.clone(), v.jogo.clone(), v.lol));
        if let Some((g, nome, e_lol)) = &vivo {
            // o teste: gravar um tempo sem o freio precisar desligar
            if teste == 0 && !o.testado && g.quadros() > 0 {
                let e = g.estado();
                let p = prova.get_or_insert(0.0);
                if e["frente"] == true {
                    *p += passo;
                }
                let t = dura_teste() - *p as i64;
                FALTA.store((t.max(0) + 9) / 10 * 10, SeqCst);
                if t <= 0 {
                    let leve = e["nivel"] == 0 && e["freio"].as_str().is_some_and(|x| !x.is_empty());
                    resultado(&app, &a, true, leve, "", e["freio"].as_str().unwrap_or(""));
                    prova = None;
                    // continua gravando: so a proxima partida usa a escolha nova
                    let n = opcoes(&a);
                    o.testado = true;
                    o.cfg = n.cfg;
                }
            }
            if teste == 0 && t_seg.elapsed() >= Duration::from_secs(1) {
                t_seg = Instant::now();
                if *e_lol && quieto.is_none_or(|q| q.elapsed() > Duration::from_secs(10)) {
                    match jogada(&mut lo, &o.regras) {
                        Ok(l) => {
                            (sem_api, quieto) = (0, None);
                            if let Some(l) = l {
                                tv.descansa(grava::agora());
                                FILA.lock().unwrap().push((g.clone(), l, nome.clone(), "auto"));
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
                                    FILA.lock().unwrap().push((g.clone(), l, nome.clone(), "auto"));
                                }
                                lo = Lol::default();
                            }
                        }
                    }
                }
                if o.talvez && !lo.tem_aberto() {
                    if let Some(l) = tv.passo(grava::agora(), &g.picos("Jogo"), &g.picos("Microfone")) {
                        FILA.lock().unwrap().push((g.clone(), l, nome.clone(), "talvez"));
                    }
                }
            }
        }
        if prova.is_none() {
            FALTA.store(-1, SeqCst);
        }

        // so salva quando o fim do clipe ja aconteceu
        let agora = grava::agora();
        let prontos: Vec<_> = { let mut f = FILA.lock().unwrap(); let (p, r) = std::mem::take(&mut *f).into_iter().partition(|x| x.1.ate <= agora || x.0.acabou()); *f = r; p };
        for (g, l, nome, tipo) in prontos {
            guarda(&app, &a, g, l, nome, tipo, o.som);
        }

        let e = estado();
        if e != dito {
            dito = e.clone();
            let _ = app.emit("gravando", e);
        }
    }
}

/// Ja da para comecar a gravar esta janela? `desde`: ha quantos segundos ela esta aberta.
fn pronto(o: &Opc, e_lol: bool, desde: u64, espera: u64) -> bool {
    let diz = |t: Option<&'static str>| *AVISO.lock().unwrap() = t;
    if !e_lol {
        // nos outros jogos nao da para saber: espera a abertura passar
        diz(None);
        return desde >= espera;
    }
    // no LoL, o proprio jogo diz quando a partida esta rolando: o carregamento ja acabou
    let g = lol::pede("gamestats");
    let rolando = g.as_ref().is_some_and(|g| g["gameTime"].as_f64().is_some_and(|t| t > 3.0));
    if !o.testado {
        let treino = g.as_ref().is_some_and(|g| g["gameMode"] == "PRACTICETOOL");
        diz(if rolando && !treino { Some("treino") } else { None });
        return rolando && treino;
    }
    diz(None);
    // se o jogo nunca responder, grava mesmo assim depois de um bom tempo: o atalho continua servindo
    rolando || g.is_none() && desde > 240
}

/// Guarda o resultado do teste de 3 minutos e avisa.
fn resultado(app: &AppHandle, a: &App, ok: bool, leve: bool, erro: &str, freio: &str) {
    let v = json!({"ok": ok, "leve": leve, "erro": erro, "freio": freio, "quando": db::now()});
    {
        let c = a.db.lock().unwrap();
        let _ = db::set_setting(&c, "g_teste", &v.to_string());
        if !ok {
            let _ = db::set_setting(&c, "grava", "0");
            let _ = c.execute("DELETE FROM settings WHERE k='g_visto'", []);
        }
    }
    mudou();
    if !ok {
        let _ = crate::teclas(app, a); // solta o atalho
    }
    let (t, b) = match (ok, leve) {
        (true, false) => ("A gravação passou no teste", "Agora ela liga sozinha nas suas partidas."),
        (true, true) => ("A gravação passou no teste, em 720p", "Na qualidade maior ela pesou, então vai gravar em 720p a 30 quadros."),
        _ => ("A gravação não passou no teste", "Deixei ela desligada. Abra o Tsuzuku em Clipes para ver o motivo."),
    };
    sys::toast(t, b);
    let _ = app.emit("g_teste", v);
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
    let mut e = json!({"grava": false, "erro": *ERRO.lock().unwrap(), "testando": TESTANDO.load(SeqCst), "aviso": *AVISO.lock().unwrap(), "falta": FALTA.load(SeqCst)});
    if let Some(x) = v.as_ref() {
        let g = x.g.estado();
        if g["quadros"].as_u64().unwrap_or(0) > 0 {
            e["grava"] = json!(true);
            e["jogo"] = json!(x.jogo);
            for k in ["quem", "placa", "tam", "nivel", "freio"] {
                e[k] = g[k].clone();
            }
            // programa fechado nao e problema
            e["avisos"] = g["sons"].as_array().into_iter().flatten().filter_map(|s| s["aviso"].as_str()).filter(|a| *a != "Fechado").collect();
        }
    }
    e
}

/// Tudo o que ajuda a entender um problema.
pub fn detalhes() -> Value {
    VIVO.lock().unwrap().as_ref().map(|x| x.g.estado()).unwrap_or(Value::Null)
}

/// O medidor das opcoes: ouve tudo por um tempo e manda o volume de cada som para a tela.
static MEDE: AtomicI64 = AtomicI64::new(0);
pub fn medidor(app: AppHandle, a: App, liga: bool) -> Result<(), String> {
    let vez = MEDE.fetch_add(1, SeqCst) + 1; // o que estiver medindo para
    if !liga {
        return Ok(());
    }
    let alvo = procura(&a).map(|x| x.0).unwrap_or(Alvo { pid: 0, hwnd: 0 });
    let cfg = Cfg { so_som: true, mic: true, voz: true, pc: true, mic_id: String::new(), ..opcoes(&a).cfg };
    let g = Gravador::liga(alvo, &cfg, None)?;
    std::thread::spawn(move || {
        let t = Instant::now();
        while MEDE.load(SeqCst) == vez && t.elapsed() < Duration::from_secs(90) && !g.acabou() {
            let _ = app.emit("sons", json!({"sons": g.estado()["sons"], "jogo": alvo.pid != 0}));
            std::thread::sleep(Duration::from_millis(120));
        }
        if MEDE.load(SeqCst) == vez {
            let _ = app.emit("sons", Value::Null);
        }
    });
    Ok(())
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
    let v = VIVO.lock().unwrap().as_ref().filter(|x| x.g.desde().is_some()).map(|x| (x.g.clone(), x.jogo.clone()));
    let Some((st, nome)) = v else {
        if o.som {
            std::thread::spawn(|| grava::toca(false));
        }
        return Err(ERRO.lock().unwrap().clone().unwrap_or(if o.liga && !o.testado { "Falta o teste de 3 minutos para a gravação funcionar.".into() } else { "Nenhum jogo sendo gravado agora.".into() }));
    };
    guarda(app, a, st, Lance { de: t - o.seg * SEG, ate: t, nome: String::new() }, nome, "manual", o.som);
    Ok(())
}

fn guarda(app: &AppHandle, a: &App, st: Arc<Gravador>, l: Lance, jogo: String, tipo: &'static str, som: bool) {
    let (app, a) = (app.clone(), a.clone());
    std::thread::spawn(move || {
        sys::init();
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

fn salva(app: &AppHandle, a: &App, st: &Gravador, l: &Lance, jogo: &str, tipo: &str) -> R<Option<Value>> {
    let ini = st.desde().unwrap_or(i64::MAX);
    if l.ate - SEG * 2 < ini {
        // aconteceu antes de comecar a gravar
        return if tipo == "manual" { Err("A gravação acabou de começar. Tente de novo em alguns segundos.".into()) } else { Ok(None) };
    }
    let quando: String = a.db.lock().unwrap().query_row("SELECT strftime('%Y.%m.%d - %H.%M.%S','now','localtime')", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    let nj = corte::limpo(jogo);
    let d = corte::pasta(app, a).join(&nj);
    let p = (1..).map(|n| d.join(format!("{nj} {quando}{}.mp4", if n > 1 { format!(" ({n})") } else { String::new() }))).find(|p| !p.exists()).unwrap();
    let s = st.salva(l.de, l.ate, &p)?;
    let tam = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    let ps = p.display().to_string();
    let nome = Some(&l.nome).filter(|x| !x.is_empty() && tipo == "auto");
    a.db.lock().unwrap().execute("INSERT INTO clips(key,nome,tipo) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET nome=?2, tipo=?3", params![local::clip_chave(&ps, tam), nome, tipo]).map_err(|e| e.to_string())?;
    Ok(Some(json!({"path": ps, "jogo": jogo, "nome": nome, "tipo": tipo, "seg": s.seg, "faixas": s.faixas})))
}

/// Alterna a gravacao e conta os quadros do jogo. Leva pouco mais de um minuto.
pub fn testa_fps(app: AppHandle, a: App) -> R<()> {
    if !opcoes(&a).testado {
        return Err("Primeiro faça o teste de 3 minutos da gravação.".into());
    }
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
        if g && !VIVO.lock().unwrap().as_ref().is_some_and(|v| v.g.quadros() > 0) {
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
