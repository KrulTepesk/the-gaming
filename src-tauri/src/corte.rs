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
    let mut c = Command::new(mpv);
    c.args(FIXO).args(["--vo=null", "--ao=null", "--frames=1", "--term-status-msg=<I|${=duration}|${=width}|${=height}|${=container-fps}|${=track-list}|I>"]).arg("--").arg(path);
    let mut t = String::new();
    roda(c, None, |x| { t.push_str(x); le_info(&t).is_some() }).ok()?;
    le_info(&t)
}

fn le_info(t: &str) -> Option<Info> {
    let t = t.rsplit("<I|").find(|x| x.contains("|I>"))?.split("|I>").next()?.to_string();
    let p: Vec<&str> = t.splitn(5, '|').collect();
    let n = |i: usize| p.get(i).and_then(|x| x.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let i = Info { dur: n(0), w: n(1) as u32, h: n(2) as u32, fps: n(3), sons: p.get(4).map(|x| x.matches("\"type\":\"audio\"").count()).unwrap_or(0) };
    (i.dur > 0.0 && i.w > 0 && i.h > 0).then_some(i)
}

/// Altura, quadros por segundo e taxa do video (kbps) para caber no limite. Sem limite, taxa 0.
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

/// Corta um pedaco ou junta varios num arquivo temporario. `limite` em MB (0 = sem limite). Devolve o arquivo e o tamanho.
fn grava(mpv: &Path, tmp: &Path, partes: &[Parte], limite: u64, mudo: bool, para: &AtomicBool, diz: &dyn Fn(i32, bool)) -> R<(PathBuf, u64)> {
    if partes.is_empty() || partes.len() > 60 {
        return Err("Escolha de 1 a 60 clipes.".into());
    }
    let mut l = vec![];
    let (mut w, mut h, mut fps, mut sons) = (0, 0, 0.0f64, 0);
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
        if i.h > h {
            (w, h) = (i.w, i.h);
        }
        fps = fps.max(i.fps);
        sons = sons.max(i.sons);
        l.push((p.path.clone(), de, ate - de));
    }
    let total: f64 = l.iter().map(|x| x.2).sum();
    let som = sons > 0 && !mudo;
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let t = tmp.join("fazendo.mp4");
    let mut alvo = limite;
    for tentativa in 0..4 {
        let (ah, q, v) = plano(total, alvo, som, h, fps)?;
        let mut c = Command::new(mpv);
        c.args(FIXO).args(["--term-status-msg=<P|${=time-pos}|P>", "--of=mp4", "--ofopts=movflags=+faststart", "--ovc=libx264", "--audio-samplerate=48000", "--audio-channels=stereo"]);
        c.arg(format!("--o={}", t.display()));
        c.arg(if v == 0 { "--ovcopts=crf=19,preset=veryfast".to_string() } else { format!("--ovcopts=b={v}k,maxrate={}k,bufsize={}k,preset=medium", v * 3 / 2, v * 2) });
        let par = |x: u32| x / 2 * 2;
        let ini;
        if l.len() == 1 {
            ini = l[0].1;
            c.arg(format!("--vf=lavfi=[scale=-2:{},fps={q:.3},format=yuv420p]", par(ah))).arg(format!("--start={:.3}", l[0].1)).arg(format!("--length={total:.3}"));
            if som && sons > 1 {
                // o NVIDIA App pode gravar o microfone numa faixa separada: junta tudo
                let f: String = (1..=sons).map(|n| format!("[aid{n}]")).collect();
                c.arg(format!("--lavfi-complex={f}amix=inputs={sons}:normalize=0[ao]"));
            }
        } else {
            ini = 0.0;
            // todos no mesmo tamanho, com barra preta no que tiver outro formato; onde nao tem som, silencio
            let aw = par((w as f64 * ah as f64 / h as f64).round() as u32);
            let ah = par(ah);
            c.arg(format!("--vf=lavfi=[scale={aw}:{ah}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={aw}:{ah}:(ow-iw)/2:(oh-ih)/2:eval=frame,setsar=1,fps={q:.3},format=yuv420p]"));
            if som {
                c.arg("--af=lavfi=[aresample=async=1:first_pts=0]");
            }
        }
        if som {
            c.args(["--oac=aac", "--oacopts=b=128k"]);
        } else {
            c.arg("--no-audio");
        }
        c.arg("--").arg(if l.len() == 1 { l[0].0.clone() } else { edl(&l) });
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
        if !ok || tam < 500 {
            let _ = std::fs::write(tmp.join("erro.txt"), fim);
            let _ = std::fs::remove_file(&t);
            return Err("Não consegui gravar esse vídeo. Veja se tem espaço no disco e tente de novo.".into());
        }
        if limite > 0 && tam > limite * 1_000_000 {
            // passou um pouco: aperta e repete
            alvo = ((alvo as f64) * (limite as f64 * 1e6 / tam as f64) * 0.97).floor().max(1.0) as u64;
            continue;
        }
        return Ok((t, tam));
    }
    let _ = std::fs::remove_file(&t);
    Err(format!("Não consegui fazer caber em {limite} MB. Escolha um trecho menor."))
}

/// Grava, guarda na pasta dos cortes e deixa copiado.
pub fn faz(app: &AppHandle, a: &App, partes: Vec<Parte>, limite: u64, mudo: bool, nome: String, jogo: String) -> R<Value> {
    let st = app.state::<Arc<Corte>>().inner().clone();
    let _um = st.um.try_lock().map_err(|_| "Já tem um vídeo sendo feito. Espere ele terminar.")?;
    st.para.store(false, Ordering::SeqCst);
    let mpv = player::baixa(app, a)?;
    let (t, tam) = grava(&mpv, &a.dir.join("cortes"), &partes, limite, mudo, &st.para, &|p, de_novo| { let _ = app.emit("corte", json!({"pct": p, "de_novo": de_novo})); })?;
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
fn pasta(app: &AppHandle, a: &App) -> PathBuf {
    let c = a.db.lock().unwrap();
    db::setting(&c, "clip_tsuzuku").filter(|x| !x.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::videos_dir(app).unwrap_or(a.dir.clone()).join("Tsuzuku"))
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let g = |p: &[Parte], lim: u64, mudo: bool| { let u = std::cell::Cell::new(0); let i = std::time::Instant::now(); let r = grava(&m, &tmp, p, lim, mudo, &AtomicBool::new(false), &|x, _| u.set(x)).unwrap(); let s = sonda(&m, &r.0.display().to_string()).unwrap(); println!("corte {:.1} MB {:.2} s {}x{} {} fps, {} som, foi ate {}%, em {:?}", r.1 as f64 / 1e6, s.dur, s.w, s.h, s.fps, s.sons, u.get(), i.elapsed()); assert!(u.get() > 50, "andamento"); (r.1, s) };
        let (t, s) = g(&[v("um.mp4", 10.0, 0.0)], 20, false);
        assert!(t < 20_000_000 && t > 8_000_000 && (s.dur - 50.0).abs() < 0.2 && s.h == 720 && s.sons == 1);
        let (_, s) = g(&[v("um.mp4", 12.5, 16.0)], 0, false);
        assert!((s.dur - 3.5).abs() < 0.1 && s.h == 1080);
        assert_eq!(g(&[v("dois.mp4", 1.0, 4.0)], 20, false).1.sons, 1);
        assert_eq!(g(&[v("um.mp4", 1.0, 4.0)], 20, true).1.sons, 0);
        let (_, s) = g(&[v("mudo.mp4", 0.0, 0.0), v("um.mp4", 1.0, 4.0), v("largo.mp4", 0.0, 0.0)], 20, false);
        assert!((s.dur - 13.0).abs() < 0.3 && s.sons == 1, "{}", s.dur);
        assert!(grava(&m, &tmp, &[v("nada.mp4", 0.0, 0.0)], 20, false, &AtomicBool::new(false), &|_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
