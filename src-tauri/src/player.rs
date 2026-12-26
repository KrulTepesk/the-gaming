//! Player de video: o mpv mostra a imagem dentro da janela e a pagina player.html, transparente e por
//! cima, tem os controles. Os dois conversam por um canal local (IPC do mpv).
use crate::{api, local, sys, update, App, R};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{atomic::{AtomicBool, AtomicU64, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Copia fixa do mpv numa Release deste repositorio (veja .github/workflows/player.yml).
const URL: &str = "https://github.com/KrulTepesk/tsuzuku/releases/download/player-1/mpv-windows.zip";
const SHA: &str = "ffb592bb54dcde8002193cdc9663a5f846f8b97b068bac8bfac8a0e427eb3307";
const TAM: u64 = 46_117_411;

#[derive(Clone, Default)]
pub struct Fila {
    pub item: Option<i64>,
    pub titulo: String,
    pub kind: String,
    pub videos: Vec<Value>, // path, nome, temp, num
    pub idx: usize,
}

struct Run {
    child: Child,
    cmd: Arc<Mutex<Canal>>,
}

#[derive(Default)]
pub struct Player {
    fila: Mutex<Fila>,
    run: Mutex<Option<Run>>,
    /// posicao, duracao e se este video ja foi marcado como visto
    tempo: Mutex<(f64, f64, bool)>,
    busy: Mutex<()>,
    pausado: AtomicBool,
    /// Episodio visto que ainda espera a nota. Se o player fechar antes, a pergunta vai para o app.
    pub nota: Mutex<Option<Value>>,
}

/* ---------- canal com o mpv ---------- */

#[cfg(windows)]
type Fio = std::fs::File;
#[cfg(not(windows))]
type Fio = std::os::unix::net::UnixStream;

struct Canal {
    w: Fio,
    r: BufReader<Fio>,
}

static N: AtomicU64 = AtomicU64::new(1);

fn liga(nome: &str) -> Option<Canal> {
    for _ in 0..200 {
        #[cfg(windows)]
        let f = std::fs::OpenOptions::new().read(true).write(true).open(nome);
        #[cfg(not(windows))]
        let f = std::os::unix::net::UnixStream::connect(nome);
        if let Ok(f) = f {
            return Some(Canal { w: f.try_clone().ok()?, r: BufReader::new(f) });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

impl Canal {
    fn manda(&mut self, args: &Value) -> R<Value> {
        let id = N.fetch_add(1, Ordering::Relaxed);
        let caiu = |_| "O player fechou.".to_string();
        self.w.write_all(format!("{}\n", json!({"command": args, "request_id": id})).as_bytes()).map_err(caiu)?;
        let mut l = String::new();
        loop {
            l.clear();
            if self.r.read_line(&mut l).map_err(caiu)? == 0 {
                return Err("O player fechou.".into());
            }
            let v: Value = serde_json::from_str(&l).unwrap_or(Value::Null);
            if v["request_id"].as_u64() == Some(id) && v.get("error").is_some() {
                return if v["error"] == "success" { Ok(v["data"].clone()) } else { Err(v["error"].as_str().unwrap_or("erro").into()) };
            }
        }
    }
}

/// No Windows, um programa de console abriria uma janela preta.
pub fn sem_janela(_c: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(_c, 0x0800_0000);
}

/// Sem janela e com prioridade baixa, para nao atrapalhar o jogo.
pub fn discreto(_c: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(_c, 0x0800_0000 | 0x0000_4000);
}

pub fn mpv(a: &App) -> Option<PathBuf> {
    if !cfg!(windows) {
        return Some("mpv".into());
    }
    Some(a.dir.join("player").join("mpv.exe")).filter(|p| p.exists())
}

/// Primeira vez: baixa o mpv, confere e guarda na pasta de dados.
pub fn baixa(app: &AppHandle, a: &App) -> R<PathBuf> {
    if let Some(p) = mpv(a) {
        return Ok(p);
    }
    let r = api::agent().get(URL).timeout(Duration::from_secs(1800)).call().map_err(|_| "Não consegui baixar o player. Confira a internet e tente de novo.")?;
    let mut f = std::io::Read::take(r.into_reader(), TAM + 1);
    let (mut b, mut part, mut pct) = (Vec::with_capacity(TAM as usize), vec![0; 128 << 10], 999);
    loop {
        let n = std::io::Read::read(&mut f, &mut part).map_err(|_| "O download do player parou no meio. Tente de novo.")?;
        if n == 0 {
            break;
        }
        b.extend_from_slice(&part[..n]);
        let p = b.len() as u64 * 100 / TAM;
        if p != pct {
            pct = p;
            let _ = app.emit("pl_pct", p);
        }
    }
    if update::sha(&b) != SHA {
        return Err("O player baixado não confere com o original, então não usei. Tente mais tarde.".into());
    }
    let d = a.dir.join("player");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).map_err(|e| e.to_string())?;
    for n in ["LICENSE-mpv.txt", "LEIA-ME.txt", "mpv.exe"] {
        let mut e = z.by_name(n).map_err(|e| e.to_string())?;
        let t = d.join(format!("{n}.novo"));
        std::io::copy(&mut e, &mut std::fs::File::create(&t).map_err(|e| e.to_string())?).map_err(|_| "Faltou espaço no disco para o player.")?;
        std::fs::rename(&t, d.join(n)).map_err(|e| e.to_string())?;
    }
    mpv(a).ok_or_else(|| "O antivírus apagou o player. Libere a pasta dele e tente de novo.".into())
}

/// Abre a janela do player com a fila dada. O mpv comeca quando a pagina pede.
pub fn abre(app: &AppHandle, fila: Fila) -> R<()> {
    let s = app.state::<Player>();
    visto(app);
    salva(app); // o que estava aberto antes
    let titulo = titulo(&fila);
    *s.fila.lock().unwrap() = fila;
    if let Some(w) = app.get_webview_window("player") {
        let _ = w.set_title(&titulo);
        let _ = (w.unminimize(), w.show(), w.set_focus());
        let _ = app.emit_to("player", "pl_fila", ());
        if s.run.lock().unwrap().is_some() {
            toca(app)?;
        }
        return Ok(());
    }
    let (w, h) = app.get_webview_window("main").and_then(|m| Some(m.inner_size().ok()?.to_logical::<f64>(m.scale_factor().ok()?))).map(|x| (x.width.max(1100.0), x.height.max(680.0))).unwrap_or((1180.0, 720.0));
    let j = WebviewWindowBuilder::new(app, "player", WebviewUrl::App("player.html".into()))
        .title(titulo).inner_size(w, h).min_inner_size(420.0, 240.0).center().transparent(cfg!(windows)).build().map_err(|e| e.to_string())?;
    crate::janela_lembra(&j, "janela_player");
    let h = app.clone();
    j.on_window_event(move |ev| if let tauri::WindowEvent::Destroyed = ev {
        let h = h.clone();
        std::thread::spawn(move || para(&h));
    });
    Ok(())
}

fn titulo(f: &Fila) -> String {
    let v = &f.videos[f.idx.min(f.videos.len().saturating_sub(1))];
    let ep = v["num"].as_f64().filter(|_| f.item.is_some() && f.kind != "filme").map(|n| format!(" - Ep. {n}")).unwrap_or_default();
    format!("{}{ep} - Tsuzuku", f.titulo)
}

pub fn para(app: &AppHandle) {
    let s = app.state::<Player>();
    visto(app);
    salva(app);
    let r = s.run.lock().unwrap().take();
    if let Some(mut r) = r {
        // direto no processo: se o mpv travou, o canal tambem travaria
        let _ = r.child.kill();
        let _ = r.child.wait();
    }
    if let Some(v) = s.nota.lock().unwrap().take() {
        crate::pede_nota(app, v);
    }
    let _ = app.emit("changed", ());
}

fn salva(app: &AppHandle) {
    let s = app.state::<Player>();
    let (pos, dur, visto) = *s.tempo.lock().unwrap();
    let f = s.fila.lock().unwrap().clone();
    if let (true, Some(v)) = (dur > 1.0, f.videos.get(f.idx)) {
        // chegou no fim: da proxima vez comeca do inicio
        let p = if visto && pos > dur - 20.0 { 0.0 } else { pos };
        local::guarda(&app.state::<App>().db.lock().unwrap(), v["path"].as_str().unwrap_or(""), f.item, p, dur, visto);
    }
}

/// Carrega o video atual da fila, de onde parou.
fn toca(app: &AppHandle) -> R<()> {
    let s = app.state::<Player>();
    let f = s.fila.lock().unwrap().clone();
    let v = f.videos.get(f.idx).ok_or("Não tem vídeo para tocar.")?;
    let p = v["path"].as_str().unwrap_or("");
    if !std::path::Path::new(p).is_file() {
        return Err(format!("Não achei o arquivo {p}. Ele foi movido ou apagado?"));
    }
    let pos: f64 = {
        let a = app.state::<App>();
        let c = a.db.lock().unwrap();
        c.query_row("SELECT CASE WHEN pos>15 AND pos<dur-20 AND (item IS NOT NULL OR dur>600) THEN pos ELSE 0 END FROM videos WHERE path=?1", [p], |r| r.get(0)).unwrap_or(0.0)
    };
    *s.tempo.lock().unwrap() = (0.0, 0.0, false);
    let c = s.run.lock().unwrap().as_ref().map(|r| r.cmd.clone()).ok_or("O player não está aberto.")?;
    let mut c = c.lock().unwrap();
    c.manda(&json!(["set_property", "start", format!("{pos:.1}")]))?;
    c.manda(&json!(["loadfile", p, "replace"]))?;
    c.manda(&json!(["set_property", "pause", false]))?;
    if let Some(w) = app.get_webview_window("player") {
        let _ = w.set_title(&titulo(&f));
    }
    Ok(())
}

const OBSERVA: [&str; 24] = ["pause", "time-pos", "duration", "track-list", "volume", "mute", "speed", "sid", "aid", "sub-delay", "audio-delay", "sub-scale", "sub-pos",
    "chapter-list", "eof-reached", "paused-for-cache", "panscan", "video-aspect-override", "sub-visibility", "sub-ass-override", "af", "video-params", "hwdec-current", "idle-active"];

/// A pagina carregou: garante o mpv, abre dentro da janela e comeca.
pub fn inicia(app: &AppHandle, a: &App) -> R<()> {
    let s = app.state::<Player>();
    let _um = s.busy.lock().unwrap();
    if s.run.lock().unwrap().is_some() {
        return toca(app);
    }
    let exe = baixa(app, a)?;
    let w = app.get_webview_window("player").ok_or("A janela do player fechou.")?;
    let n = format!("tsuzuku-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let nome = if cfg!(windows) { format!(r"\\.\pipe\{n}") } else { format!("/tmp/{n}") };
    let fotos = app.path().picture_dir().unwrap_or(a.dir.clone()).join("Tsuzuku");
    let _ = std::fs::create_dir_all(&fotos);
    let mut c = Command::new(exe);
    c.args(["--no-config", "--load-scripts=no", "--ytdl=no", "--idle=yes", "--keep-open=yes", "--osc=no", "--osd-level=0", "--no-input-default-bindings", "--input-vo-keyboard=no", "--input-cursor=no",
        "--cursor-autohide=no", "--hwdec=auto-safe", "--volume-max=150", "--sub-auto=fuzzy", "--audio-file-auto=fuzzy", "--sub-font=Segoe UI Semibold", "--sub-font-size=48", "--sub-border-size=2.5",
        "--slang=pt-BR,pb,pob,pt,por", "--subs-with-matching-audio=yes", "--save-position-on-quit=no", "--screenshot-format=png", "--screenshot-template=%F %P", "--reset-on-next-file=sub-delay,audio-delay,speed,lavfi-complex"]);
    let sep = if cfg!(windows) { ";" } else { ":" };
    c.arg(format!("--sub-file-paths={}", ["legendas", "legenda", "Legendas", "subs", "Subs", "subtitles", "sub"].join(sep)));
    c.arg(format!("--audio-file-paths={}", ["dublagem", "Dublagem", "audio", "Audio"].join(sep)));
    c.arg(format!("--screenshot-directory={}", fotos.display())).arg(format!("--input-ipc-server={nome}"));
    c.arg(format!("--log-file={}", a.dir.join("player.log").display()));
    #[cfg(windows)]
    let pai = w.hwnd().map_err(|e| e.to_string())?.0 as isize;
    #[cfg(windows)]
    c.args(["--force-window=immediate", "--media-controls=no", "--gpu-api=d3d11"]).arg(format!("--wid={pai}"));
    #[cfg(not(windows))]
    c.args(["--vo=null", "--ao=null"]);
    sem_janela(&mut c);
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_| "O Windows não deixou abrir o player. O antivírus pode ter bloqueado.")?;
    sys::tie(&child);
    let canais = liga(&nome).and_then(|x| Some((x, liga(&nome)?)));
    let Some((cmd, eventos)) = canais else {
        let _ = child.kill();
        return Err("O player não respondeu. Tente abrir de novo.".into());
    };
    #[cfg(windows)]
    for _ in 0..100 {
        if sys::mpv_behind(pai) {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = (&w, sys::reveal as fn(&str) -> bool);
    let cmd = Arc::new(Mutex::new(cmd));
    let _ = cmd.lock().unwrap().manda(&json!(["disable_event", "all"]));
    *s.run.lock().unwrap() = Some(Run { child, cmd });
    let h = app.clone();
    std::thread::spawn(move || ouve(h, eventos));
    toca(app)
}

/// Repassa o estado do mpv para a pagina, guarda onde parou e marca o que foi visto.
fn ouve(app: AppHandle, mut c: Canal) {
    for (i, p) in OBSERVA.iter().enumerate() {
        let _ = c.w.write_all(format!("{}\n", json!({"command": ["observe_property", i + 1, p]})).as_bytes());
    }
    let (mut l, mut t_env, mut t_salva) = (String::new(), Instant::now(), Instant::now());
    loop {
        l.clear();
        if c.r.read_line(&mut l).unwrap_or(0) == 0 {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        let ev = v["event"].as_str().unwrap_or("");
        if ev == "property-change" {
            let n = v["name"].as_str().unwrap_or("");
            let s = app.state::<Player>();
            match n {
                "time-pos" => {
                    let Some(p) = v["data"].as_f64() else { continue };
                    s.tempo.lock().unwrap().0 = p;
                    if t_salva.elapsed() > Duration::from_secs(5) {
                        t_salva = Instant::now();
                        visto(&app);
                        salva(&app);
                    }
                    if t_env.elapsed() < Duration::from_millis(200) {
                        continue;
                    }
                    t_env = Instant::now();
                }
                "pause" => s.pausado.store(v["data"] == true, Ordering::Relaxed),
                "duration" => s.tempo.lock().unwrap().1 = v["data"].as_f64().unwrap_or(0.0),
                "eof-reached" if v["data"] == true => {
                    // uma legenda mais comprida que o video deixa a duracao errada: acabou e acabou
                    {
                        let mut t = s.tempo.lock().unwrap();
                        t.1 = t.0.max(1.0);
                    }
                    visto(&app);
                    salva(&app);
                }
                _ => {}
            }
            let _ = app.emit_to("player", "pl", json!({"n": n, "v": v["data"]}));
        } else if ev == "file-loaded" || ev == "end-file" {
            let _ = app.emit_to("player", "pl", json!({"n": ev, "v": v["reason"], "erro": v["file_error"]}));
        }
    }
    let _ = app.emit_to("player", "pl", json!({"n": "fechou"}));
}

/// A obra que esta tocando agora: (obra, episodio, posicao, duracao, pausado).
pub fn vendo(app: &AppHandle) -> Option<(i64, Option<f64>, f64, f64, bool)> {
    let s = app.state::<Player>();
    if s.run.lock().unwrap().is_none() {
        return None;
    }
    let f = s.fila.lock().unwrap().clone();
    let t = *s.tempo.lock().unwrap();
    let n = f.videos.get(f.idx)?["num"].as_f64();
    Some((f.item?, n, t.0, t.1, s.pausado.load(Ordering::Relaxed)))
}

/// O episodio aberto agora: (obra, arquivo, todos os arquivos da fila).
pub fn atual(app: &AppHandle) -> Option<(i64, String, Vec<String>)> {
    let f = app.state::<Player>().fila.lock().unwrap().clone();
    let p = |v: &Value| v["path"].as_str().map(String::from);
    Some((f.item?, p(f.videos.get(f.idx)?)?, f.videos.iter().filter_map(p).collect()))
}

/// O arquivo aberto agora (o Windows nao deixa apagar).
pub fn tocando(app: &AppHandle) -> Option<String> {
    let s = app.state::<Player>();
    if s.run.lock().unwrap().is_none() {
        return None;
    }
    let f = s.fila.lock().unwrap();
    f.videos.get(f.idx)?["path"].as_str().map(String::from)
}

/// Passou de 90% (ou faltam menos de 2 minutos num video comprido): conta como visto.
fn visto(app: &AppHandle) {
    let s = app.state::<Player>();
    let (f, v) = {
        let mut t = s.tempo.lock().unwrap();
        if t.2 || t.1 < 1.0 || !(t.0 >= t.1 * 0.9 || t.1 > 900.0 && t.1 - t.0 < 120.0) {
            return;
        }
        t.2 = true;
        let f = s.fila.lock().unwrap().clone();
        let Some(v) = f.videos.get(f.idx).cloned() else { return };
        (f, v)
    };
    let Some(id) = f.item else { return };
    let n = if f.kind == "filme" { Some(1.0) } else { v["num"].as_f64() };
    if let Some(m) = n.and_then(|n| local::terminou(&app.state::<App>(), id, v["temp"].as_i64(), n)) {
        let _ = app.emit("marquei", m.clone());
        let _ = app.emit("changed", ());
    }
    let a = app.state::<App>();
    let c = a.db.lock().unwrap();
    if let Some(x) = n.filter(|_| crate::quer_nota(&c)).and_then(|n| crate::db::falta_nota(&c, id, v["temp"].as_i64(), n)) {
        drop(c);
        *s.nota.lock().unwrap() = Some(x.clone());
        let _ = app.emit_to("player", "pl_nota", x);
    }
}

/// So o que os controles usam. O mpv tem comandos que abrem programas, e esses nunca passam.
const PROPS: [&str; 22] = ["ab-loop-a", "ab-loop-b", "pause", "volume", "mute", "speed", "sid", "aid", "sub-delay", "audio-delay", "sub-scale", "sub-pos", "panscan", "video-aspect-override", "sub-visibility", "sub-ass-override", "af", "time-pos", "alang", "deband", "sub-color", "sub-back-color"];

pub fn comando(app: &AppHandle, args: Value) -> R<Value> {
    let g = |i: usize| args[i].as_str().unwrap_or("");
    // quais faixas de som tocam juntas: o app monta a mistura, a pagina so manda os numeros
    if g(0) == "faixas" {
        let l: Vec<usize> = args[1].as_array().into_iter().flatten().filter_map(|x| x.as_u64()).map(|x| x as usize).take(16).collect();
        let c = app.state::<Player>().run.lock().unwrap().as_ref().map(|r| r.cmd.clone()).ok_or("O player não está aberto.")?;
        let mut c = c.lock().unwrap();
        c.manda(&json!(["set_property", "lavfi-complex", ""]))?;
        if l.len() < 2 {
            return c.manda(&json!(["set_property", "aid", l.first().map(|n| json!(n)).unwrap_or(json!("no"))]));
        }
        c.manda(&json!(["set_property", "aid", "no"]))?;
        return c.manda(&json!(["set_property", "lavfi-complex", format!("{}[ao]", crate::corte::junta(&l))]));
    }
    let ok = match g(0) {
        "set_property" | "cycle" | "add" => PROPS.contains(&g(1)) && (g(1) != "af" || ["", "dynaudnorm=g=5:f=250:r=0.9:p=0.5"].contains(&g(2))),
        "get_property" => g(1) == "time-pos",
        "seek" | "sub-seek" | "frame-step" | "frame-back-step" | "screenshot" => true,
        _ => false,
    };
    if !ok {
        return Err("Comando não permitido.".into());
    }
    let c = app.state::<Player>().run.lock().unwrap().as_ref().map(|r| r.cmd.clone()).ok_or("O player não está aberto.")?;
    let r = c.lock().unwrap().manda(&args);
    r
}

/// Legenda ou dublagem que esta em outro arquivo.
pub fn junta(app: &AppHandle, legenda: bool, path: &str) -> R<()> {
    let c = app.state::<Player>().run.lock().unwrap().as_ref().map(|r| r.cmd.clone()).ok_or("O player não está aberto.")?;
    let r = c.lock().unwrap().manda(&json!([if legenda { "sub-add" } else { "audio-add" }, path, "select"]));
    r.map(|_| ()).map_err(|_| "Não consegui abrir esse arquivo.".into())
}

pub fn vai(app: &AppHandle, idx: usize) -> R<()> {
    visto(app);
    salva(app);
    {
        let s = app.state::<Player>();
        let mut f = s.fila.lock().unwrap();
        if idx >= f.videos.len() {
            return Err("Acabou a lista.".into());
        }
        f.idx = idx;
    }
    let _ = app.emit_to("player", "pl_fila", ());
    toca(app)
}

pub fn estado(app: &AppHandle) -> Value {
    let f = app.state::<Player>().fila.lock().unwrap().clone();
    json!({"item": f.item, "titulo": f.titulo, "kind": f.kind, "videos": f.videos, "idx": f.idx})
}
