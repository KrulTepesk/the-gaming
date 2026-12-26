//! Corta, diminui e junta videos. Quem grava e o mesmo mpv do player, entao nao tem nada a mais para baixar.
use crate::{db, local, player, sys, App, R};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct Corte {
    para: AtomicBool,
    um: Mutex<()>,
}

/// Gravando algum corte agora?
pub fn ocupado(app: &AppHandle) -> bool {
    app.state::<Arc<Corte>>().um.try_lock().is_err()
}

pub struct Info {
    pub dur: f64,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub sons: usize,
}

/// Um pedaco de um video: arquivo, comeco e fim (0 = ate o fim).
#[derive(serde::Deserialize, Clone)]
pub struct Parte {
    pub path: String,
    pub de: f64,
    pub ate: f64,
}

/// O que muda na imagem do corte: em pe, texto e camera lenta. Os tempos sao os do arquivo original.
#[derive(serde::Deserialize, Clone, Default)]
#[serde(default)]
pub struct Fx {
    /// "" = deitado, "corta" = em pe com uma fatia da tela, "inteiro" = em pe com a tela toda e fundo desfocado
    pub pe: String,
    /// de onde vem a fatia: 0 = esquerda, 1 = direita
    pub x: f64,
    pub texto: String,
    /// "cima", "meio" ou "baixo"
    pub lugar: String,
    /// "todo", "comeco" (3 segundos) ou "lenta"
    pub quando: String,
    /// comeco, fim e velocidade (0.5 ou 0.25)
    pub lenta: Option<(f64, f64, f64)>,
}

/// Montagem de varios clipes: formato, passagem entre eles e musica de fundo.
#[derive(serde::Deserialize, Clone, Default)]
#[serde(default)]
pub struct Mont {
    /// "", "corta" ou "inteiro", como em `Fx`
    pub pe: String,
    /// "" = direto, "escuro" ou "claro"
    pub passa: String,
    pub musica: Option<String>,
    /// de onde a musica comeca, em segundos
    pub desde: f64,
    /// volume da musica e do jogo, de 0 a 1
    pub vol: f64,
    pub jogo: f64,
}

/// Imagem da montagem: todos os clipes no mesmo tamanho, o formato pedido e a passagem em cada emenda.
fn filme(m: &Mont, base: (u32, u32), saida: (u32, u32), q: f64, emendas: &[f64]) -> String {
    let ((bw, bh), (w, h)) = (base, saida);
    let mut g = format!("scale={bw}:{bh}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={bw}:{bh}:(ow-iw)/2:(oh-ih)/2:eval=frame,setsar=1");
    match m.pe.as_str() {
        "corta" => g += &format!(",crop=w='min(iw,ih*9/16)':h=ih,scale={w}:{h}"),
        "inteiro" => g += &format!(",split[g][f];[g]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},scale={}:{},boxblur=8:2,scale={w}:{h}[g1];[f]scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2[f1];[g1][f1]overlay=(W-w)/2:(H-h)/2", w / 8 * 2, h / 8 * 2),
        _ => {}
    }
    g += &format!(",setsar=1,fps={q:.3}");
    let cor = match m.passa.as_str() { "escuro" => "black", "claro" => "white", _ => "" };
    if !cor.is_empty() {
        for t in emendas {
            let (a, b) = ((t - 0.25).max(0.0), t + 0.25);
            g += &format!(",fade=t=out:st={a:.3}:d=0.25:c={cor}:enable='between(t,{a:.3},{t:.3})',fade=t=in:st={t:.3}:d=0.25:c={cor}:enable='between(t,{t:.3},{b:.3})'");
        }
    }
    g + ",format=yuv420p"
}

/// Ajuda da placa NVIDIA. Se ela falhar uma vez, o app nao insiste ate ser reaberto.
static SEM_PLACA: AtomicBool = AtomicBool::new(false);
fn placa() -> bool {
    static TEM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TEM.get_or_init(|| std::env::var("SystemRoot").is_ok_and(|r| Path::new(&r).join("System32").join("nvEncodeAPI64.dll").exists())) && !SEM_PLACA.load(Ordering::SeqCst)
}

fn codec(v: u64, nv: bool) -> [String; 2] {
    match (nv, v) {
        (true, 0) => ["--ovc=h264_nvenc".into(), "--ovcopts=preset=p5,tune=hq,rc=vbr,cq=20,b=0,spatial-aq=1".into()],
        (true, v) => ["--ovc=h264_nvenc".into(), format!("--ovcopts=preset=p6,tune=hq,rc=vbr,b={v}k,maxrate={}k,bufsize={}k,spatial-aq=1", v * 3 / 2, v * 2)],
        (false, 0) => ["--ovc=libx264".into(), "--ovcopts=crf=19,preset=veryfast".into()],
        (false, v) => ["--ovc=libx264".into(), format!("--ovcopts=b={v}k,maxrate={}k,bufsize={}k,preset=medium", v * 3 / 2, v * 2)],
    }
}

/// Como gravar.
#[derive(Default)]
struct Modo<'a> {
    /// em MB, 0 = sem limite
    limite: u64,
    mudo: bool,
    /// Quais faixas de som vao no corte (contadas de 1). Sem escolha, todas.
    faixas: Option<&'a [usize]>,
    fx: Option<&'a Fx>,
    mont: Option<&'a Mont>,
    /// altura maxima e taxa fixa em kbps, para diminuir clipes antigos
    taxa: Option<(u32, u64)>,
    placa: bool,
}

impl Fx {
    fn tem(&self) -> bool {
        !self.pe.is_empty() || !self.texto.trim().is_empty() || self.lenta.is_some()
    }
    /// A parte lenta dentro do corte, contada do comeco dele.
    fn trecho(&self, de: f64, dur: f64) -> Option<(f64, f64, f64)> {
        let (a, b, v) = self.lenta?;
        let (a, b) = ((a - de).clamp(0.0, dur), (b - de).clamp(0.0, dur));
        (b - a >= 0.1).then_some((a, b, if v < 0.4 { 0.25 } else { 0.5 }))
    }
}

/// O texto no formato de legenda. O mpv desenha com a mesma letra que aparece na previa.
fn letreiro(fx: &Fx, w: u32, h: u32, total: f64, lento: Option<(f64, f64, f64)>) -> Option<String> {
    let t = fx.texto.trim();
    if t.is_empty() {
        return None;
    }
    let t: String = t.chars().take(160).map(|c| match c { '{' => '(', '}' => ')', '\\' => '/', '\r' => ' ', c => c }).collect::<String>().replace('\n', "\\N");
    let hora = |s: f64| { let c = (s.max(0.0) * 100.0).round() as u64; format!("{}:{:02}:{:02}.{:02}", c / 360_000, c / 6000 % 60, c / 100 % 60, c % 100) };
    let (de, ate) = match (fx.quando.as_str(), lento) {
        ("comeco", _) => (0.0, total.min(3.0)),
        ("lenta", Some((a, b, v))) => (a, a + (b - a) / v),
        _ => (0.0, total + 1.0),
    };
    let m = w.min(h) as f64;
    let (al, mv) = match fx.lugar.as_str() { "meio" => (5, 0), "baixo" => (2, (h as f64 * if h > w { 0.16 } else { 0.08 }) as u32), _ => (8, (h as f64 * if h > w { 0.12 } else { 0.06 }) as u32) };
    Some(format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 0\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: T,Anton,{},&H00FFFFFF,&H00FFFFFF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,{:.1},{:.1},{al},{ml},{ml},{mv},1\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,{},{},T,,0,0,0,,{t}\n",
        (m * 0.1733) as u32, m * 0.008, m * 0.003, hora(de), hora(ate), ml = (w as f64 * 0.06) as u32))
}

/// O caminho da imagem e do som, do arquivo ate o video pronto.
/// Soma varias faixas do arquivo, cada uma no volume em que foi gravada.
pub fn junta(sons: &[usize]) -> String {
    format!("{}amix=inputs={}:normalize=0", sons.iter().map(|n| format!("[aid{n}]")).collect::<String>(), sons.len())
}

fn receita(fx: &Fx, w: u32, h: u32, q: f64, lento: Option<(f64, f64, f64)>, dur: f64, sons: &[usize], texto: bool) -> String {
    let mut g = vec![];
    let partes: Vec<(f64, f64, f64)> = match lento {
        Some((a, b, v)) => [(0.0, a, 1.0), (a, b, v), (b, dur + 1.0, 1.0)].into_iter().filter(|p| p.1 - p.0 > 0.04).collect(),
        None => vec![],
    };
    let n = partes.len();
    let nomes = |c: &str| (0..n).map(|i| format!("[{c}{i}]")).collect::<String>();
    let mut v0 = "[vid1]".to_string();
    if n > 0 {
        g.push(format!("[vid1]split={n}{}", nomes("a")));
        for (i, (a, b, v)) in partes.iter().enumerate() {
            g.push(format!("[a{i}]trim={a:.3}:{b:.3},setpts=(PTS-STARTPTS)/{v}[b{i}]"));
        }
        g.push(format!("{}concat=n={n}:v=1:a=0[v0]", nomes("b")));
        v0 = "[v0]".into();
    }
    let fim = format!("setsar=1,fps={q:.3}{},format=yuv420p[vo]", if texto { ",ass=filename=texto.ass:fontsdir=." } else { "" });
    match fx.pe.as_str() {
        "corta" => g.push(format!("{v0}crop=w='min(iw,ih*9/16)':h=ih:x='(iw-ow)*{:.4}':y=0,scale={w}:{h},{fim}", fx.x.clamp(0.0, 1.0))),
        "inteiro" => {
            // nada de gblur: ele derruba o mpv no Windows
            g.push(format!("{v0}split[g][f]"));
            g.push(format!("[g]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},scale={}:{},boxblur=8:2,scale={w}:{h}[g1]", w / 8 * 2, h / 8 * 2));
            g.push(format!("[f]scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2[f1]"));
            g.push(format!("[g1][f1]overlay=(W-w)/2:(H-h)/2,{fim}"));
        }
        _ => g.push(format!("{v0}scale={w}:{h},{fim}")),
    }
    if !sons.is_empty() {
        let mut a0 = format!("[aid{}]", sons[0]);
        if sons.len() > 1 {
            g.push(format!("{}[m0]", junta(sons)));
            a0 = "[m0]".into();
        }
        if n > 0 {
            g.push(format!("{a0}asplit={n}{}", nomes("p")));
            for (i, (a, b, v)) in partes.iter().enumerate() {
                let t = if *v < 0.4 { ",atempo=0.5,atempo=0.5" } else if *v < 1.0 { ",atempo=0.5" } else { "" };
                g.push(format!("[p{i}]atrim={a:.3}:{b:.3},asetpts=PTS-STARTPTS{t}[q{i}]"));
            }
            g.push(format!("{}concat=n={n}:v=0:a=1[ao]", nomes("q")));
        } else {
            g.push(format!("{a0}anull[ao]"));
        }
    }
    g.join(";")
}

const FIXO: [&str; 6] = ["--no-config", "--input-terminal=no", "--load-scripts=no", "--ytdl=no", "--no-sub", "--msg-level=all=error,statusline=status"];

/// Roda o mpv e entrega o que ele escreve, pedaco por pedaco. Se `diz` devolver true, ja basta e o mpv e fechado. Devolve se terminou bem e o final do texto.
fn roda(mut c: Command, para: Option<&AtomicBool>, mut diz: impl FnMut(&str) -> bool) -> R<(bool, String)> {
    player::discreto(&mut c);
    let mut f = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| "O Windows não deixou abrir o player. O antivírus pode ter bloqueado.")?;
    sys::tie(&f);
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    for mut s in [Box::new(f.stdout.take().unwrap()) as Box<dyn Read + Send>, Box::new(f.stderr.take().unwrap())] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = s.read(&mut b) {
                if n == 0 || tx.send(String::from_utf8_lossy(&b[..n]).into_owned()).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let mut fim = String::new();
    loop {
        if para.is_some_and(|p| p.load(Ordering::SeqCst)) {
            let _ = f.kill();
            let _ = f.wait();
            return Err("Cancelado.".into());
        }
        match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(t) => {
                let basta = diz(&t);
                fim.push_str(&t);
                if basta {
                    let _ = f.kill();
                    let _ = f.wait();
                    return Ok((true, fim));
                }
                if fim.len() > 8000 {
                    fim = fim.chars().skip(fim.chars().count().saturating_sub(4000)).collect();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let ok = f.wait().map(|s| s.success()).unwrap_or(false);
    Ok((ok, fim))
}

/// Duracao, tamanho da imagem, quadros por segundo e quantas faixas de som o arquivo tem.
pub fn sonda(mpv: &Path, path: &str) -> Option<Info> {
    sonda_tudo(mpv, path, true).filter(|i| i.w > 0 && i.h > 0)
}

/// Vale tambem para musica, que nao tem imagem (e por isso nao pode parar no primeiro quadro).
fn sonda_tudo(mpv: &Path, path: &str, imagem: bool) -> Option<Info> {
    let mut c = Command::new(mpv);
    c.args(FIXO).args(["--vo=null", "--ao=null", if imagem { "--frames=1" } else { "--length=0.5" }, "--term-status-msg=<I|${=duration}|${=width}|${=height}|${=container-fps}|${=track-list}|I>"]).arg("--").arg(path);
    let mut t = String::new();
    roda(c, None, |x| { t.push_str(x); le_info(&t).is_some() }).ok()?;
    le_info(&t)
}

fn le_info(t: &str) -> Option<Info> {
    let t = t.rsplit("<I|").find(|x| x.contains("|I>"))?.split("|I>").next()?.to_string();
    let p: Vec<&str> = t.splitn(5, '|').collect();
    let n = |i: usize| p.get(i).and_then(|x| x.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let sons = p.get(4).map(|x| x.matches("\"type\":\"audio\"").count()).unwrap_or(0);
    let i = Info { dur: n(0), w: n(1) as u32, h: n(2) as u32, fps: n(3), sons };
    (i.dur > 0.0).then_some(i)
}

/// Lado menor da imagem, quadros por segundo e taxa do video (kbps) para caber no limite. Sem limite, taxa 0.
fn plano(dur: f64, limite: u64, som: bool, h: u32, fps: f64) -> R<(u32, f64, u64)> {
    let fps = if fps < 10.0 { 60.0 } else { fps.min(120.0) };
    if limite == 0 {
        return Ok((h, fps, 0));
    }
    let v = (limite as f64 * 8000.0 * 0.96 / dur - if som { 132.0 } else { 0.0 }).min(24_000.0);
    if v < 260.0 {
        return Err(format!("É muito tempo para caber em {limite} MB. Escolha um trecho menor ou um tamanho maior."));
    }
    let (a, q) = match v as u64 {
        9000.. => (1440, 60.0),
        5500.. => (1080, 60.0),
        2200.. => (720, 60.0),
        1100.. => (720, 30.0),
        600.. => (480, 30.0),
        _ => (360, 30.0),
    };
    // 59,94 continua 59,94
    Ok((h.min(a), if fps > q * 1.02 { if fps > 100.0 { q } else { fps / (fps / q).round().max(1.0) } } else { fps }, v as u64))
}

/// Nome que o Windows aceita.
pub fn limpo(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.trim_matches(['.', ' ']).chars().take(90).collect();
    let s = s.trim_end_matches(['.', ' ']).to_string();
    let b = s.split('.').next().unwrap_or("").to_uppercase();
    if s.is_empty() || ["CON", "PRN", "AUX", "NUL"].contains(&b.as_str()) || (b.len() == 4 && (b.starts_with("COM") || b.starts_with("LPT")) && b.ends_with(|c: char| c.is_ascii_digit())) { format!("Clipe {s}").trim().to_string() } else { s }
}

fn livre(d: &Path, nome: &str) -> PathBuf {
    (1..).map(|n| d.join(if n == 1 { format!("{nome}.mp4") } else { format!("{nome} ({n}).mp4") })).find(|p| !p.exists()).unwrap()
}

/// Lista de pedacos no formato do mpv. O tamanho na frente evita problema com virgula no nome.
fn edl(l: &[(String, f64, f64)]) -> String {
    let p: Vec<String> = l.iter().map(|(p, de, dur)| format!("%{}%{p},{de:.3},{dur:.3}", p.len())).collect();
    format!("edl://!no_chapters;{}", p.join(";"))
}

/// Corta um pedaco ou junta varios num arquivo temporario. Devolve o arquivo e o tamanho.
fn grava(mpv: &Path, tmp: &Path, partes: &[Parte], m: &Modo, para: &AtomicBool, diz: &dyn Fn(i32, bool)) -> R<(PathBuf, u64)> {
    if partes.is_empty() || partes.len() > 60 {
        return Err("Escolha de 1 a 60 clipes.".into());
    }
    let (vazio, limite) = (Fx::default(), m.limite);
    let fx = m.fx.unwrap_or(&vazio);
    let mont = m.mont.filter(|_| partes.len() > 1);
    let mut l = vec![];
    let mut formas: Vec<(u32, f64)> = vec![]; // largura por altura (x1000) e duracao
    let (mut w, mut h, mut fps, mut sons) = (0, 0, 0.0f64, 0);
    let mut quais: Vec<usize> = vec![];
    for p in partes {
        let v = Path::new(&p.path);
        if !v.is_file() || !local::is_video(v) {
            return Err(format!("Não achei o arquivo {}. Ele foi movido ou apagado?", p.path));
        }
        let i = sonda(mpv, &p.path).ok_or_else(|| format!("Não consegui ler {}. O arquivo pode estar incompleto.", v.file_name().unwrap_or_default().to_string_lossy()))?;
        let de = p.de.clamp(0.0, i.dur);
        let ate = if p.ate > 0.0 { p.ate.min(i.dur) } else { i.dur };
        if ate - de < 0.3 {
            return Err("O fim precisa vir depois do começo.".into());
        }
        if i.w.min(i.h) > w.min(h) {
            (w, h) = (i.w, i.h);
        }
        formas.push((i.w * 1000 / i.h.max(1), ate - de));
        fps = fps.max(i.fps);
        // nos clipes do Tsuzuku a primeira faixa ja e a soma das outras: juntar de novo dobraria o jogo
        let soma = i.sons > 1 && crate::mp4::nomes(v).first().is_some_and(|n| n == "Tudo");
        sons = sons.max(if soma { 1 } else { i.sons });
        quais = match m.faixas.filter(|_| partes.len() == 1) {
            Some(q) => (1..=i.sons).filter(|n| q.contains(n)).collect(),
            None => (1..=if soma { 1 } else { i.sons }).collect(),
        };
        l.push((p.path.clone(), de, ate - de));
    }
    if l.len() > 1 && h > 0 {
        // formatos diferentes: vale o que ocupa mais tempo, para ter menos barra preta
        let mut f: Vec<(u32, f64)> = vec![];
        for (r, d) in &formas {
            match f.iter_mut().find(|x| x.0.abs_diff(*r) < 30) { Some(x) => x.1 += d, None => f.push((*r, *d)) }
        }
        if let Some((r, _)) = f.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            let m = w.min(h) as f64;
            (w, h) = if r >= 1000 { ((m * r as f64 / 1000.0).round() as u32, m as u32) } else { (m as u32, (m * 1000.0 / r as f64).round() as u32) };
        }
    }
    let mut total: f64 = l.iter().map(|x| x.2).sum();
    let efeito = l.len() == 1 && fx.tem();
    let lento = if efeito { fx.trecho(l[0].1, total) } else { None };
    let dur = total;
    if let Some((a, b, v)) = lento {
        total += (b - a) * (1.0 / v - 1.0);
    }
    let base = (w / 2 * 2, h / 2 * 2);
    if efeito && !fx.pe.is_empty() || mont.is_some_and(|x| !x.pe.is_empty()) {
        // em pe sai sempre no tamanho que TikTok, Shorts e Reels pedem
        (w, h) = (1080, 1920);
    }
    let musica = match mont.and_then(|x| x.musica.as_ref().map(|p| (x, p))) {
        Some((x, p)) => {
            let d = sonda_tudo(mpv, p, false).map(|i| i.dur).ok_or("Não consegui abrir essa música.")?;
            let de = if x.desde + 1.0 < d { x.desde.max(0.0) } else { 0.0 };
            // curta demais: repete ate o fim do video
            let (mut f, mut falta) = (vec![], total);
            while falta > 0.01 && f.len() < 400 {
                let n = (d - de).min(falta);
                f.push((p.clone(), de, n));
                falta -= n;
            }
            Some((x, edl(&f)))
        }
        None => None,
    };
    let som = (sons > 0 || musica.is_some()) && !m.mudo && (l.len() > 1 || !quais.is_empty());
    let mut nv = m.placa && placa();
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let t = tmp.join("fazendo.mp4");
    let mut alvo = limite;
    let mut tentativa = 0;
    while tentativa < 4 {
        let (ah, q, v) = match m.taxa {
            Some((a, v)) => (w.min(h).min(a), if fps > 60.5 { 60.0 } else if fps < 10.0 { 60.0 } else { fps }, v),
            None => plano(total, alvo, som, w.min(h), fps)?,
        };
        let par = |x: f64| (x / 2.0).round() as u32 * 2;
        let k = ah as f64 / w.min(h) as f64;
        let (aw, ah) = (par(w as f64 * k), par(h as f64 * k));
        let mut c = Command::new(mpv);
        c.current_dir(tmp).args(FIXO).args(["--term-status-msg=<P|${=time-pos}|P>", "--of=mp4", "--ofopts=movflags=+faststart", "--audio-samplerate=48000", "--audio-channels=stereo"]);
        c.arg(format!("--o={}", t.display()));
        c.args(codec(v, nv));
        let ini;
        if efeito {
            ini = 0.0;
            let t = letreiro(fx, aw, ah, total, lento);
            if let Some(t) = &t {
                // a letra vai junto: assim o video sai igual a previa em qualquer PC
                std::fs::write(tmp.join("texto.ass"), t).and_then(|_| std::fs::write(tmp.join("Anton.ttf"), include_bytes!("../fontes/Anton.ttf"))).map_err(|e| e.to_string())?;
            }
            c.arg(format!("--lavfi-complex={}", receita(fx, aw, ah, q, lento, dur, if som { &quais } else { &[] }, t.is_some())));
        } else if l.len() == 1 {
            ini = l[0].1;
            c.arg(format!("--vf=lavfi=[scale={aw}:{ah},fps={q:.3},format=yuv420p]")).arg(format!("--start={:.3}", l[0].1)).arg(format!("--length={total:.3}"));
            if som && quais.len() > 1 {
                // o NVIDIA App pode gravar o microfone numa faixa separada: junta tudo
                c.arg(format!("--lavfi-complex={}[ao]", junta(&quais)));
            } else if som {
                c.arg(format!("--aid={}", quais[0]));
            }
        } else {
            ini = 0.0;
            // todos no mesmo tamanho, com barra preta no que tiver outro formato; onde nao tem som, silencio
            let simples = Mont { jogo: 1.0, ..Default::default() };
            let x = mont.unwrap_or(&simples);
            let mut em = vec![];
            l.iter().take(l.len() - 1).fold(0.0, |t, p| { em.push(t + p.2); t + p.2 });
            let g = filme(x, if x.pe.is_empty() { (aw, ah) } else { base }, (aw, ah), q, &em);
            c.arg(format!("--vf=lavfi=%{}%{g}", g.len()));
            if let (Some((x, ed)), true) = (&musica, som) {
                c.arg(format!("--audio-files-append={ed}"));
                // quantas faixas os clipes tem juntos: a da musica vem depois delas
                let n = if sons > 0 { sonda(mpv, &edl(&l)).map(|i| i.sons).unwrap_or(1) } else { 0 };
                let mu = format!("[aid{}]volume={:.2},afade=t=out:st={:.2}:d=2", n + 1, x.vol.clamp(0.0, 1.5), (total - 2.0).max(0.0));
                c.arg(if n == 0 { format!("--lavfi-complex={mu}[ao]") } else {
                    format!("--lavfi-complex=[aid1]aresample=async=1:first_pts=0,volume={:.2}[j];{mu}[m];[j][m]amix=inputs=2:duration=longest:normalize=0[ao]", x.jogo.clamp(0.0, 1.5))
                });
            } else if som {
                c.arg("--af=lavfi=[aresample=async=1:first_pts=0]");
            }
        }
        if som {
            c.args(["--oac=aac", "--oacopts=b=128k"]);
        } else {
            c.arg("--no-audio");
        }
        c.arg("--").arg(if l.len() == 1 && !efeito { l[0].0.clone() } else { edl(&l) });
        let mut pct = 0;
        let r = roda(c, Some(para), |x| {
            if let Some(n) = x.rsplit("<P|").filter_map(|y| y.split("|P>").next()?.parse::<f64>().ok()).next() {
                let p = ((n - ini) / total * 100.0).clamp(0.0, 99.0) as i32;
                if p != pct {
                    pct = p;
                    diz(p, tentativa > 0);
                }
            }
            false
        });
        let (ok, fim) = r.inspect_err(|_| { let _ = std::fs::remove_file(&t); })?;
        let tam = std::fs::metadata(&t).map(|m| m.len()).unwrap_or(0);
        if nv && (!ok || tam < 500) {
            // a placa nao deu conta: faz de novo pelo processador
            SEM_PLACA.store(true, Ordering::SeqCst);
            nv = false;
            continue;
        }
        if !ok || tam < 500 {
            let _ = std::fs::write(tmp.join("erro.txt"), fim);
            let _ = std::fs::remove_file(&t);
            return Err("Não consegui gravar esse vídeo. Veja se tem espaço no disco e tente de novo.".into());
        }
        if limite > 0 && tam > limite * 1_000_000 {
            // passou um pouco: aperta e repete
            alvo = ((alvo as f64) * (limite as f64 * 1e6 / tam as f64) * 0.97).floor().max(1.0) as u64;
            tentativa += 1;
            continue;
        }
        return Ok((t, tam));
    }
    let _ = std::fs::remove_file(&t);
    Err(format!("Não consegui fazer caber em {limite} MB. Escolha um trecho menor."))
}

fn usa_placa(a: &App) -> bool {
    db::setting(&a.db.lock().unwrap(), "placa").as_deref() != Some("0")
}

/// Refaz clipes antigos num arquivo menor, no mesmo lugar e com o mesmo nome. O original vai para a Lixeira.
/// Devolve (quantos diminuiram, bytes liberados, quantos ficaram como estavam).
pub fn diminui(app: &AppHandle, a: &App, paths: Vec<String>, menor: bool) -> R<(usize, u64, usize)> {
    let st = app.state::<Arc<Corte>>().inner().clone();
    let _um = st.um.try_lock().map_err(|_| "Já tem um vídeo sendo feito. Espere ele terminar.")?;
    st.para.store(false, Ordering::SeqCst);
    let mpv = player::baixa(app, a)?;
    let (alt, taxa) = if menor { (720, 2000) } else { (1080, 3600) };
    let (mut n, mut livre, mut igual) = (0, 0u64, 0);
    for (i, p) in paths.iter().enumerate() {
        let aviso = |pct: i32| { let _ = app.emit("diminui", json!({"i": i, "de": paths.len(), "pct": pct, "livre": livre})); };
        aviso(0);
        // jogando: espera, para nao pesar no meio da partida
        while (local::JOGANDO.load(Ordering::SeqCst) || local::EM_JOGO.load(Ordering::SeqCst)) && !st.para.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        if st.para.load(Ordering::SeqCst) {
            break;
        }
        match um_menor(&mpv, &a.dir.join("cortes"), p, (alt, taxa), usa_placa(a), &st.para, &|x, _| aviso(x), &|v, novo| troca(a, v, novo)) {
            Ok(Some(b)) => { n += 1; livre += b; }
            Ok(None) => igual += 1,
            Err(_) if st.para.load(Ordering::SeqCst) => break,
            Err(_) => igual += 1,
        }
    }
    let _ = app.emit("diminui", Value::Null);
    let _ = app.emit("changed", ());
    Ok((n, livre, igual))
}

/// Um clipe. So troca se o novo estiver inteiro e valer a pena. Devolve quantos bytes liberou.
fn um_menor(mpv: &Path, tmp: &Path, p: &str, taxa: (u32, u64), placa: bool, para: &AtomicBool, diz: &dyn Fn(i32, bool), troca: &dyn Fn(&Path, &Path) -> R<()>) -> R<Option<u64>> {
    let v = Path::new(p);
    let antes = std::fs::metadata(v).map_err(|_| "O clipe não está mais aí.")?.len();
    let i = sonda(mpv, p).ok_or("Não consegui ler o clipe.")?;
    if (antes as f64) < i.dur * (taxa.1 + 130) as f64 * 125.0 * 1.35 {
        return Ok(None); // ja e pequeno
    }
    let (t, tam) = grava(mpv, tmp, &[Parte { path: p.into(), de: 0.0, ate: 0.0 }], &Modo { taxa: Some(taxa), placa, ..Default::default() }, para, diz)?;
    let bom = sonda(mpv, &t.display().to_string()).is_some_and(|n| (n.dur - i.dur).abs() < 0.7 && (i.sons == 0 || n.sons > 0));
    if !bom || tam as f64 > antes as f64 * 0.85 {
        let _ = std::fs::remove_file(&t);
        return Ok(None);
    }
    let r = troca(v, &t);
    let _ = std::fs::remove_file(&t);
    r.map(|_| Some(antes - tam))
}

/// Poe o arquivo novo no lugar do antigo, que vai para a Lixeira. O nome, a estrela e a data continuam.
fn troca(a: &App, v: &Path, novo: &Path) -> R<()> {
    let m = std::fs::metadata(v).map_err(|e| e.to_string())?;
    let p = v.display().to_string();
    // copia para o mesmo disco antes de mexer no original
    let ao_lado = v.with_extension("tsuzuku-novo");
    std::fs::copy(novo, &ao_lado).map_err(|_| "Faltou espaço no disco.")?;
    if let Err(e) = sys::lixeira(&[p.clone()]) {
        let _ = std::fs::remove_file(&ao_lado);
        return Err(e);
    }
    if v.exists() {
        let _ = std::fs::remove_file(&ao_lado);
        return Err("O clipe está aberto em outro programa.".into());
    }
    let v = if v.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) { v.to_path_buf() } else { v.with_extension("mp4") };
    std::fs::rename(&ao_lado, &v).map_err(|e| e.to_string())?;
    if let (Ok(t), Ok(f)) = (m.modified(), std::fs::File::options().write(true).open(&v)) {
        let _ = f.set_modified(t);
    }
    let tam = std::fs::metadata(&v).map(|m| m.len()).unwrap_or(0);
    let _ = a.db.lock().unwrap().execute("UPDATE OR REPLACE clips SET key=?2 WHERE key=?1", [local::clip_chave(&p, m.len()), local::clip_chave(&v.display().to_string(), tam)]);
    Ok(())
}

/// Grava, guarda na pasta dos cortes e deixa copiado.
pub fn faz(app: &AppHandle, a: &App, partes: Vec<Parte>, limite: u64, mudo: bool, faixas: Option<Vec<usize>>, fx: Fx, mont: Option<Mont>, nome: String, jogo: String) -> R<Value> {
    let st = app.state::<Arc<Corte>>().inner().clone();
    let _um = st.um.try_lock().map_err(|_| "Já tem um vídeo sendo feito. Espere ele terminar.")?;
    st.para.store(false, Ordering::SeqCst);
    let mpv = player::baixa(app, a)?;
    let (t, tam) = grava(&mpv, &a.dir.join("cortes"), &partes, &Modo { limite, mudo, faixas: faixas.as_deref(), fx: Some(&fx), mont: mont.as_ref(), taxa: None, placa: usa_placa(a) }, &st.para, &|p, de_novo| { let _ = app.emit("corte", json!({"pct": p, "de_novo": de_novo})); })?;
    let d = pasta(app, a).join(limpo(&jogo));
    std::fs::create_dir_all(&d).map_err(|_| "Não consegui criar a pasta dos cortes. O disco está ligado?")?;
    let fica = livre(&d, &limpo(&nome));
    if std::fs::rename(&t, &fica).is_err() {
        // outro disco
        std::fs::copy(&t, &fica).map_err(|_| "Faltou espaço no disco para guardar o vídeo.")?;
        let _ = std::fs::remove_file(&t);
    }
    let p = fica.display().to_string();
    let copiou = sys::copy_file(&p);
    let _ = app.emit("changed", ());
    Ok(json!({"path": p, "tam": tam, "copiou": copiou}))
}

pub fn para(app: &AppHandle) {
    app.state::<Arc<Corte>>().para.store(true, Ordering::SeqCst);
}

/// Onde ficam os cortes: Videos/Tsuzuku, ou a pasta que a pessoa escolheu.
pub fn pasta(app: &AppHandle, a: &App) -> PathBuf {
    let c = a.db.lock().unwrap();
    db::setting(&c, "clip_tsuzuku").filter(|x| !x.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::videos_dir(app).unwrap_or(a.dir.clone()).join("Tsuzuku"))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// O clipe do Tsuzuku ja traz a soma na primeira faixa: cortar nao pode somar de novo. Usa o arquivo do teste `ffmpeg_le`.
    #[test]
    #[ignore]
    fn nao_dobra_o_som() {
        let (d, m) = (std::env::temp_dir().join("tsu-mp4"), Path::new("/usr/bin/mpv"));
        let volume = |p: &Path, hz: u32| -> f64 {
            let o = std::process::Command::new("ffmpeg").args(["-hide_banner", "-nostats", "-i"]).arg(p).args(["-map", "0:a:0", "-af", &format!("bandpass=f={hz}:w=20,volumedetect"), "-f", "null", "-"]).output().unwrap();
            let t = String::from_utf8_lossy(&o.stderr).to_string();
            t.split("mean_volume: ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap()
        };
        let o = d.join("o.mp4");
        let p = [Parte { path: o.display().to_string(), de: 0.0, ate: 0.0 }];
        for fx in [None, Some(Fx { pe: "corta".into(), ..Default::default() })] {
            let r = grava(m, &d.join("tmp"), &p, &Modo { limite: 20, fx: fx.as_ref(), ..Default::default() }, &AtomicBool::new(false), &|_, _| {}).unwrap().0;
            assert_eq!(sonda(m, &r.display().to_string()).unwrap().sons, 1);
            // 440 Hz e o "Tudo", 880 Hz e a segunda faixa
            println!("440: {} -> {}, 880: {}", volume(&o, 440), volume(&r, 440), volume(&r, 880));
            assert!((volume(&o, 440) - volume(&r, 440)).abs() < 1.0 && volume(&r, 880) < volume(&r, 440) - 25.0);
            // a pessoa escolhe: so a segunda, as duas, nenhuma, e uma que nao existe
            let faz = |q: &[usize]| grava(m, &d.join("tmp"), &p, &Modo { limite: 20, faixas: Some(q), fx: fx.as_ref(), ..Default::default() }, &AtomicBool::new(false), &|_, _| {}).unwrap().0;
            let r = faz(&[2]);
            assert!(volume(&r, 880) > volume(&r, 440) + 20.0, "so a segunda");
            let r = faz(&[1, 2, 9]);
            assert!((volume(&r, 880) - volume(&r, 440)).abs() < 6.0, "as duas: {} {}", volume(&r, 440), volume(&r, 880));
            assert_eq!(sonda(m, &faz(&[]).display().to_string()).unwrap().sons, 0);
            assert_eq!(sonda(m, &faz(&[9]).display().to_string()).unwrap().sons, 0);
        }
    }
    #[test]
    fn contas() {
        // 1 minuto em 20 MB: 720p, com espaco para o som
        let (h, q, v) = plano(60.0, 20, true, 1080, 60.0).unwrap();
        assert_eq!((h, q), (720, 60.0));
        assert!((2300..2500).contains(&v), "{v}");
        assert_eq!(plano(10.0, 20, true, 1080, 60.0).unwrap().0, 1080);
        assert_eq!(plano(60.0, 20, true, 480, 30.0).unwrap().0, 480, "nunca aumenta");
        assert!((plano(10.0, 20, true, 1080, 59.94).unwrap().1 - 59.94).abs() < 0.01);
        assert!((plano(120.0, 20, true, 1080, 59.94).unwrap().1 - 29.97).abs() < 0.01);
        assert_eq!(plano(10.0, 20, true, 1080, 144.0).unwrap().1, 60.0);
        assert!(plano(1200.0, 20, true, 1080, 60.0).is_err());
        assert_eq!(plano(1200.0, 0, true, 1440, 60.0).unwrap(), (1440, 60.0, 0));
    }
    #[test]
    fn nomes() {
        assert_eq!(limpo("penta: Yasuo / Yone?"), "penta Yasuo Yone");
        assert_eq!(limpo("..\\..\\x"), "x");
        assert_eq!(limpo("con"), "Clipe con");
        assert_eq!(limpo(" "), "Clipe");
        assert_eq!(edl(&[("a,b.mp4".into(), 1.0, 2.5)]), "edl://!no_chapters;%7%a,b.mp4,1.000,2.500");
        assert_eq!(edl(&[("é.mp4".into(), 0.0, 1.0)]), "edl://!no_chapters;%6%é.mp4,0.000,1.000");
    }
    #[test]
    fn efeitos() {
        let mut f = Fx { pe: "corta".into(), x: 2.0, texto: " a{b}\\c\nd ".into(), lugar: "baixo".into(), quando: "comeco".into(), lenta: Some((5.0, 7.0, 0.5)) };
        assert_eq!(f.trecho(4.0, 10.0), Some((1.0, 3.0, 0.5)));
        assert_eq!(f.trecho(6.0, 10.0), Some((0.0, 1.0, 0.5)));
        assert_eq!(f.trecho(8.0, 10.0), None);
        let t = letreiro(&f, 1080, 1920, 12.0, None).unwrap();
        assert!(t.ends_with("0:00:00.00,0:00:03.00,T,,0,0,0,,a(b)/c\\Nd\n"), "{t}");
        let r = receita(&f, 1080, 1920, 60.0, Some((0.0, 1.0, 0.5)), 5.0, &[1], true);
        assert!(r.contains("split=2") && r.contains("*1.0000") && r.contains("ass=filename=texto.ass") && r.contains("atempo=0.5["), "{r}");
        f.texto = "  ".into();
        assert!(letreiro(&f, 1, 1, 1.0, None).is_none());
        assert!(!Fx::default().tem());
    }
    #[test]
    fn info() {
        let i = le_info("lixo\r<I|60.02|1920|1080|60.000|[{\"id\":1,\"type\":\"video\"},{\"type\":\"audio\"},{\"type\":\"audio\"}]|I>\r").unwrap();
        assert_eq!((i.dur, i.w, i.h, i.sons), (60.02, 1920, 1080, 2));
        assert!(le_info("nada").is_none());
    }
    /// Com o mpv de verdade: TG_MPV e uma pasta com um.mp4, dois.mp4 (duas faixas de som), mudo.mp4 e largo.mp4.
    #[test]
    #[ignore]
    fn grava_de_verdade() {
        let (m, d) = (PathBuf::from(std::env::var("TG_MPV").unwrap()), PathBuf::from(std::env::var("TG_CORTE").unwrap()));
        let v = |n: &str, de: f64, ate: f64| Parte { path: d.join(n).display().to_string(), de, ate };
        let tmp = std::env::temp_dir().join("tsz corte ção");
        let gx = |p: &[Parte], lim: u64, mudo: bool, fx: Fx| { let u = std::cell::Cell::new(0); let i = std::time::Instant::now(); let r = grava(&m, &tmp, p, &Modo { limite: lim, mudo, fx: Some(&fx), placa: true, ..Default::default() }, &AtomicBool::new(false), &|x, _| u.set(x)).unwrap(); let s = sonda(&m, &r.0.display().to_string()).unwrap(); println!("corte {:.1} MB {:.2} s {}x{} {} fps, {} som, foi ate {}%, em {:?}", r.1 as f64 / 1e6, s.dur, s.w, s.h, s.fps, s.sons, u.get(), i.elapsed()); assert!(u.get() > 50, "andamento"); (r.1, s) };
        let g = |p: &[Parte], lim: u64, mudo: bool| gx(p, lim, mudo, Fx::default());
        let (t, s) = g(&[v("um.mp4", 10.0, 0.0)], 20, false);
        assert!(t < 20_000_000 && t > 8_000_000 && (s.dur - 50.0).abs() < 0.2 && s.h == 720 && s.sons == 1);
        let (_, s) = g(&[v("um.mp4", 12.5, 16.0)], 0, false);
        assert!((s.dur - 3.5).abs() < 0.1 && s.h == 1080);
        assert_eq!(g(&[v("dois.mp4", 1.0, 4.0)], 20, false).1.sons, 1);
        assert_eq!(g(&[v("um.mp4", 1.0, 4.0)], 20, true).1.sons, 0);
        let (_, s) = g(&[v("mudo.mp4", 0.0, 0.0), v("um.mp4", 1.0, 4.0), v("largo.mp4", 0.0, 0.0)], 20, false);
        assert!((s.dur - 13.0).abs() < 0.3 && s.sons == 1, "{}", s.dur);
        let fx = |pe: &str, texto: &str, lenta| Fx { pe: pe.into(), x: 0.8, texto: texto.into(), lugar: "cima".into(), quando: "lenta".into(), lenta };
        let (_, s) = gx(&[v("um.mp4", 10.0, 15.0)], 50, false, fx("corta", "PENTA: ação, {x}\nlinha 2", Some((12.0, 13.0, 0.5))));
        assert!((s.dur - 6.0).abs() < 0.2 && (s.w, s.h, s.sons) == (1080, 1920, 1), "{}x{} {}", s.w, s.h, s.dur);
        let (t, s) = gx(&[v("dois.mp4", 1.0, 4.0)], 2, false, fx("inteiro", "", Some((0.0, 2.0, 0.25))));
        assert!(t < 2_000_000 && (s.dur - 6.0).abs() < 0.2 && s.h > s.w && s.sons == 1, "{}x{} {}", s.w, s.h, s.dur);
        let (_, s) = gx(&[v("mudo.mp4", 0.0, 3.0)], 20, false, fx("", "só texto", None));
        assert!((s.w, s.h, s.sons) == (1280, 720, 0));
        // montagem em pe, com pedacos, passagem e musica
        let mt = |pe: &str, mu: bool| Mont { pe: pe.into(), passa: "escuro".into(), musica: mu.then(|| d.join("musica.mp3").display().to_string()), desde: 1.0, vol: 0.4, jogo: 0.9 };
        let gm = |p: &[Parte], x: &Mont| { let i = std::time::Instant::now(); let r = grava(&m, &tmp, p, &Modo { limite: 20, mont: Some(x), placa: true, ..Default::default() }, &AtomicBool::new(false), &|_, _| {}).unwrap(); let s = sonda(&m, &r.0.display().to_string()).unwrap(); println!("montagem {:.1} MB {:.2} s {}x{} {} som em {:?}", r.1 as f64 / 1e6, s.dur, s.w, s.h, s.sons, i.elapsed()); s };
        let s = gm(&[v("mudo.mp4", 0.0, 3.0), v("um.mp4", 5.0, 9.0), v("largo.mp4", 0.0, 3.0)], &mt("inteiro", true));
        assert!((s.dur - 10.0).abs() < 0.3 && s.h > s.w && s.sons == 1);
        let s = gm(&[v("mudo.mp4", 0.0, 2.0), v("mudo.mp4", 3.0, 5.0)], &mt("", true));
        assert!((s.dur - 4.0).abs() < 0.3 && s.w > s.h && s.sons == 1, "so a musica");
        let s = gm(&[v("dois.mp4", 0.0, 2.0), v("um.mp4", 3.0, 5.0)], &mt("corta", false));
        assert!((s.dur - 4.0).abs() < 0.3 && s.h > s.w);
        // diminuir: o novo tem o mesmo tempo e e bem menor
        let u = v("um.mp4", 0.0, 0.0).path;
        let trocou = std::cell::Cell::new(0);
        let i = std::time::Instant::now();
        let b = um_menor(&m, &tmp, &u, (720, 2000), true, &AtomicBool::new(false), &|_, _| {}, &|_, n| { trocou.set(std::fs::metadata(n).unwrap().len()); Ok(()) }).unwrap();
        println!("diminuiu de {:.1} para {:.1} MB em {:?}", std::fs::metadata(&u).unwrap().len() as f64 / 1e6, trocou.get() as f64 / 1e6, i.elapsed());
        assert!(b.unwrap() > 40_000_000 && trocou.get() < 25_000_000);
        assert_eq!(um_menor(&m, &tmp, &v("mudo.mp4", 0.0, 0.0).path, (720, 2000), true, &AtomicBool::new(false), &|_, _| {}, &|_, _| panic!()).unwrap(), None, "ja era pequeno");
        // o som em numeros
        let i = std::time::Instant::now();
        let p = crate::som::pcm(&m, &tmp, &u, 0.0, None).unwrap();
        println!("som de {:.1} s lido em {:?}", p.len() as f64 / 8000.0, i.elapsed());
        assert!((p.len() as f64 / 8000.0 - 60.0).abs() < 2.0);
        assert!(grava(&m, &tmp, &[v("nada.mp4", 0.0, 0.0)], &Modo { limite: 20, ..Default::default() }, &AtomicBool::new(false), &|_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
