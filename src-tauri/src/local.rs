//! Arquivos do PC: clipes, episodios, filmes e capitulos de manga baixados.
use crate::{db, sys, App, R};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;

pub const VIDEO: [&str; 15] = ["mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg", "ogv", "rmvb", "3gp"];
pub const LEGENDA: [&str; 7] = ["srt", "ass", "ssa", "vtt", "sub", "sup", "idx"];
pub const AUDIO: [&str; 10] = ["mka", "m4a", "mp3", "aac", "ac3", "eac3", "dts", "flac", "opus", "ogg"];
const IMAGEM: [&str; 7] = ["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp"];

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
fn nome(p: &Path) -> String {
    p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()
}
pub fn is_video(p: &Path) -> bool {
    VIDEO.contains(&ext(p).as_str())
}

/// Percorre a pasta ate `fundo` niveis. `f` recebe cada arquivo.
fn walk(d: &Path, fundo: usize, sobra: &mut usize, f: &mut dyn FnMut(&Path, &std::fs::Metadata)) {
    let Ok(l) = std::fs::read_dir(d) else { return };
    for e in l.flatten() {
        if *sobra == 0 {
            return;
        }
        *sobra -= 1;
        let (p, Ok(m)) = (e.path(), e.metadata()) else { continue };
        if m.is_dir() {
            if fundo > 0 {
                walk(&p, fundo - 1, sobra, f);
            }
        } else {
            f(&p, &m);
        }
    }
}

/// "ep 2" antes de "ep 10".
pub fn natural(a: &str, b: &str) -> Ordering {
    let k = |s: &str| {
        let (mut v, mut n) = (vec![], String::new());
        for c in s.to_lowercase().chars().chain([' ']) {
            if c.is_ascii_digit() {
                n.push(c);
            } else {
                if !n.is_empty() {
                    v.push((0u8, n.parse::<u64>().unwrap_or(u64::MAX), ' '));
                    n.clear();
                }
                v.push((1, 0, c));
            }
        }
        v
    };
    k(a).cmp(&k(b))
}

fn re(s: &str) -> regex_lite::Regex {
    regex_lite::Regex::new(s).unwrap()
}

/// Temporada e numero, pelo nome do arquivo (e da pasta onde ele esta).
pub fn numero(arquivo: &str, pasta: &str, ler: bool) -> (Option<i64>, Option<f64>) {
    // o que esta entre colchetes ou parenteses e grupo, resolucao e codigo
    let mut s = re(r"\[[^\]]*\]|\([^)]*\)|\{[^}]*\}").replace_all(arquivo, " ").replace('_', " ");
    s = re(r"(?i)\b(\d{3,4}[pi]|x26[45]|h\.?26[45]|10.?bits?|8bits?|hevc|av1|aac\d?|flac|ddp?\d?|[257][. ][01](ch)?|web|bd|v\d)\b").replace_all(&s, " ").to_string();
    let f = |c: &regex_lite::Captures, i: usize| c.get(i).and_then(|x| x.as_str().replace(',', ".").parse::<f64>().ok());
    let temp = |s: &str| re(r"(?i)(?:\bs(?:eason|easons)?|temporada|temp\.?)\s*[ ._-]?0*(\d{1,2})\b").captures(s).and_then(|c| f(&c, 1)).or_else(|| re(r"(?i)\b(\d{1,2})\s*[ªa]\s*temporada").captures(s).and_then(|c| f(&c, 1))).map(|x| x as i64);
    if !ler {
        if let Some(c) = re(r"(?i)\bs0*(\d{1,2})\s*[ ._-]?e(?:p)?0*(\d{1,4}(?:\.5)?)").captures(&s).or_else(|| re(r"(?i)\b(\d{1,2})x0*(\d{1,3})\b").captures(&s)) {
            return (f(&c, 1).map(|x| x as i64), f(&c, 2));
        }
    }
    let t = temp(&s).or_else(|| temp(pasta));
    let chave = if ler { r"(?i)(?:\bc(?:ap(?:[ií]tulo)?s?|h(?:apter|ap)?)?)[ ._#-]*0*(\d{1,4}(?:[.,]\d)?)\b" } else { r"(?i)(?:\bep(?:is[oó]d(?:io|e))?s?|\be|#)[ ._#-]*0*(\d{1,4}(?:\.5)?)\b" };
    let mut n = re(chave).captures(&s).and_then(|c| f(&c, 1));
    if n.is_none() {
        // "Nome - 05": o ultimo numero solto, depois de tirar a temporada e o volume
        let s = re(r"(?i)(?:\bs(?:eason)?|temporada|temp\.?|vol(?:ume)?\.?|\bv)\s*0*\d{1,3}\b").replace_all(&s, " ").to_string();
        n = re(r" - 0*(\d{1,4}(?:[.,]\d)?)\b").captures(&s).and_then(|c| f(&c, 1));
        if n.is_none() {
            n = re(r"(?:^|[^\d.,])0*(\d{1,4}(?:[.,]\d)?)(?:$|[^\d.,])").captures_iter(&s).filter_map(|c| f(&c, 1)).filter(|x| !(1950.0..2100.0).contains(x)).last();
        }
    }
    (t, n)
}

/// Arquivos da obra, em ordem, com o que ja foi visto.
pub fn lista(c: &Connection, id: i64) -> R<Vec<Value>> {
    let (kind, local): (String, Option<String>) = c.query_row("SELECT kind, local FROM items WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Essa obra saiu da estante.")?;
    let Some(local) = local.filter(|x| !x.is_empty()) else {
        let l = do_banco(c, id, &kind);
        let n = l.len();
        let l: Vec<Value> = l.into_iter().filter(|x| Path::new(x["path"].as_str().unwrap_or("")).exists()).collect();
        return if l.is_empty() && n > 0 { Err("Não achei os arquivos. O HD está ligado, ou a pasta mudou de lugar?".into()) } else { Ok(l) };
    };
    let raiz = PathBuf::from(&local);
    if !raiz.exists() {
        return Err(format!("Não achei {local}. O HD está ligado, ou a pasta mudou de lugar?"));
    }
    let ler = matches!(kind.as_str(), "manga" | "manhua" | "manhwa");
    let mut v: Vec<(PathBuf, &str, u64)> = vec![];
    if ler {
        let mut pastas = std::collections::BTreeSet::new();
        let mut um = |p: &Path, m: &std::fs::Metadata| {
            let e = ext(p);
            if IMAGEM.contains(&e.as_str()) {
                if let Some(d) = p.parent() {
                    pastas.insert(d.to_path_buf());
                }
            } else if e == "cbz" || e == "zip" {
                v.push((p.into(), "zip", m.len()));
            } else if ["cbr", "rar", "cb7", "pdf", "epub"].contains(&e.as_str()) {
                v.push((p.into(), "fora", m.len()));
            }
        };
        match std::fs::metadata(&raiz) {
            Ok(m) if m.is_file() => um(&raiz, &m),
            _ => walk(&raiz, 4, &mut 200_000, &mut um),
        }
        // pasta de capitulo com uma capa solta ao lado nao vira capitulo
        let com_sub: Vec<PathBuf> = pastas.iter().filter(|d| pastas.iter().any(|x| x != *d && x.starts_with(d))).cloned().collect();
        v.extend(pastas.into_iter().filter(|d| !com_sub.contains(d)).map(|d| (d, "pasta", 0)));
    } else if raiz.is_file() {
        v.push((raiz.clone(), "video", std::fs::metadata(&raiz).map(|m| m.len()).unwrap_or(0)));
    } else {
        walk(&raiz, 3, &mut 50_000, &mut |p, m| if is_video(p) { v.push((p.into(), "video", m.len())) });
    }
    Ok(monta(c, &kind, ler, v))
}

/// Poe os arquivos em ordem, com temporada, numero e o que ja foi visto.
fn monta(c: &Connection, kind: &str, ler: bool, v: Vec<(PathBuf, &str, u64)>) -> Vec<Value> {
    let um_so = v.len() == 1;
    let mut l: Vec<Value> = v.into_iter().map(|(p, tipo, tam)| {
        let (n, dir) = (if tipo == "pasta" { nome(&p) } else { p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default() }, p.parent().map(nome).unwrap_or_default());
        let (t, num) = if kind == "filme" { (None, um_so.then_some(1.0)) } else { numero(&n, &dir, ler) };
        let (pos, dur, visto) = c.query_row("SELECT pos, dur, visto FROM videos WHERE path=?1", [p.display().to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap_or((0.0f64, 0.0f64, 0i64));
        json!({"path": p.display().to_string(), "nome": n, "tipo": tipo, "tam": tam, "temp": t, "num": num, "pos": pos, "dur": dur, "visto": visto == 1})
    }).collect();
    let k = |x: &Value| (x["temp"].as_i64().unwrap_or(1), x["num"].as_f64().unwrap_or(f64::MAX));
    l.sort_by(|a, b| k(a).partial_cmp(&k(b)).unwrap_or(Ordering::Equal).then_with(|| natural(a["nome"].as_str().unwrap_or(""), b["nome"].as_str().unwrap_or(""))));
    l
}

/// Arquivos da obra que vieram da pasta unica (baixados.rs).
pub fn do_banco(c: &Connection, id: i64, kind: &str) -> Vec<Value> {
    let ler = matches!(kind, "manga" | "manhua" | "manhwa");
    let v = db::rows(c, "SELECT path FROM achados WHERE item=?1", &[&id]).unwrap_or_default().iter().filter_map(|x| x["path"].as_str()).map(|p| {
        let p = PathBuf::from(p);
        let e = ext(&p);
        let t = if is_video(&p) { "video" } else if e == "cbz" || e == "zip" { "zip" } else if QUADRINHO.contains(&e.as_str()) { "fora" } else { "pasta" };
        (p, t, 0)
    }).collect();
    monta(c, kind, ler, v)
}

const QUADRINHO: [&str; 5] = ["cbz", "cbr", "cb7", "zip", "rar"];

/// Videos e capitulos de uma pasta: caminho, se e de ler, e ha quantos segundos mudou.
pub fn midias(raiz: &Path) -> Vec<(PathBuf, bool, u64)> {
    let agora = std::time::SystemTime::now();
    let mut v = vec![];
    let mut pastas: std::collections::BTreeMap<PathBuf, u64> = Default::default();
    walk(raiz, 6, &mut 200_000, &mut |p, m| {
        let idade = m.modified().ok().and_then(|t| agora.duration_since(t).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let e = ext(p);
        // zip e pasta de imagem so entram se o nome disser qual e o capitulo: em Downloads tem de tudo
        let cap = |n: &str| numero(n, "", true).1.is_some();
        if is_video(p) {
            v.push((p.to_path_buf(), false, idade));
        } else if QUADRINHO.contains(&e.as_str()) {
            let n = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if e.starts_with("cb") || cap(&n) {
                v.push((p.to_path_buf(), true, idade));
            }
        } else if IMAGEM.contains(&e.as_str()) {
            if let Some(d) = p.parent().filter(|d| *d != raiz && cap(&nome(d))) {
                let x = pastas.entry(d.to_path_buf()).or_insert(idade);
                *x = idade.min(*x);
            }
        }
    });
    v.extend(pastas.into_iter().map(|(p, i)| (p, true, i)));
    v
}

/// Por onde continuar: o primeiro depois do que a pessoa ja marcou, ou o que ficou no meio.
pub fn proximo(c: &Connection, id: i64, l: &[Value]) -> usize {
    let (kind, season, p): (String, i64, f64) = c.query_row("SELECT kind, season, progress FROM items WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap_or_default();
    let serie = kind == "serie";
    l.iter().position(|x| {
        let n = x["num"].as_f64();
        let t = x["temp"].as_i64().unwrap_or(season);
        match n {
            Some(n) if serie => (t, n) > (season, p),
            Some(n) => n > p,
            None => x["visto"] == false,
        }
    }).unwrap_or(0)
}

/// Guarda onde parou.
pub fn guarda(c: &Connection, path: &str, item: Option<i64>, pos: f64, dur: f64, visto: bool) {
    let _ = c.execute(
        "INSERT INTO videos(path,item,pos,dur,visto,ts) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(path) DO UPDATE SET item=?2, pos=?3, dur=?4, visto=MAX(visto,?5), ts=?6",
        params![path, item, pos, dur, visto as i64, db::now()],
    );
}

/// Viu ou leu ate o fim: marca na estante, se for adiante do que ja estava.
pub fn terminou(a: &App, id: i64, temp: Option<i64>, num: f64) -> Option<Value> {
    let c = a.db.lock().unwrap();
    let (kind, title, season, p): (String, String, i64, f64) = c.query_row("SELECT kind, title, season, progress FROM items WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).ok()?;
    let t = temp.unwrap_or(season);
    let adiante = if kind == "serie" { (t, num) > (season, p) } else { num > p };
    if !adiante || db::mark(&c, id, if kind == "serie" { t } else { season }, num).is_err() {
        return None;
    }
    crate::mal::enqueue(&c, id);
    Some(json!({"title": title, "num": num, "kind": kind}))
}

/* ---------- clipes ---------- */

fn existe(p: Option<PathBuf>) -> Option<String> {
    p.filter(|p| p.is_dir()).map(|p| p.display().to_string())
}

/// De onde vem os clipes: o que a pessoa escolheu ou, se nao escolheu, o que da para descobrir.
pub fn fontes(c: &Connection, videos: Option<PathBuf>) -> Vec<Value> {
    let v = |s: &str| videos.as_ref().map(|d| d.join(s));
    let escolha = |k: &str| db::setting(c, k).filter(|x| !x.is_empty());
    let mut out = vec![];
    let nv = escolha("clip_nvidia");
    let auto = existe(sys::nvidia_dir().map(Into::into)).or_else(|| existe(v("NVIDIA")));
    out.push(json!({"id": "nvidia", "nome": "NVIDIA App", "auto": nv.is_none(), "pasta": nv.or(auto)}));
    let di = escolha("clip_discord");
    let auto = existe(v("Discord Clips")).or_else(|| existe(v("Clips")));
    out.push(json!({"id": "discord", "nome": "Discord", "auto": di.is_none(), "pasta": di.or(auto)}));
    let ts = escolha("clip_tsuzuku");
    out.push(json!({"id": "tsuzuku", "nome": "Tsuzuku", "auto": ts.is_none(), "pasta": ts.or(v("Tsuzuku").map(|p| p.display().to_string()))}));
    let ex: Vec<String> = db::setting(c, "clip_extras").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
    for p in ex {
        out.push(json!({"id": p, "nome": nome(Path::new(&p)), "auto": false, "pasta": p}));
    }
    for f in &mut out {
        f["existe"] = json!(f["pasta"].as_str().is_some_and(|p| Path::new(p).is_dir()));
    }
    out
}

/// Nome do jogo tirado do arquivo: "Aion 2 2026.12.20 - 21.33.10.05.DVR" -> "Aion 2".
fn jogo_do_nome(n: &str) -> String {
    // o Discord poe um codigo unico no fim: "League of Legends_26296f44-1135-465d-bc9b-eeb779f1f534"
    let n = &*re(r"(?i)[ _.-]*(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|[0-9a-f]{20,}).*$").replace(n, "");
    let s = re(r"(?i)[ _.-]*(?:\d{4}[-._]\d{2}[-._]\d{2}.*|\d{2}[-._]\d{2}[-._]\d{4}.*|\d{8,}.*|\.DVR)$").replace(n, "").replace('_', " ");
    s.trim_matches([' ', '-', '.']).to_string()
}

pub fn clipes(fs: &[Value], videos: Option<PathBuf>) -> Vec<Value> {
    let pastas: Vec<PathBuf> = fs.iter().filter_map(|f| f["pasta"].as_str().map(PathBuf::from)).collect();
    let (mut out, mut ja) = (vec![], std::collections::HashSet::new());
    for f in fs {
        let Some(raiz) = f["pasta"].as_str().map(PathBuf::from) else { continue };
        // a pasta Videos inteira: so vale o que tem cara de gravacao da NVIDIA
        let tudo = videos.as_ref() != Some(&raiz);
        walk(&raiz, 3, &mut 60_000, &mut |p, m| {
            let dentro = pastas.iter().any(|x| x != &raiz && x.starts_with(&raiz) && p.starts_with(x));
            let n = nome(p);
            if !is_video(p) || dentro || m.len() < 1024 || !(tudo || n.to_lowercase().contains(".dvr.")) || !ja.insert(p.to_path_buf()) {
                return;
            }
            let sub = p.strip_prefix(&raiz).ok().and_then(|r| (r.components().count() > 1).then(|| r.components().next().unwrap().as_os_str().to_string_lossy().to_string()));
            let stem = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            // copiar muda a data de criacao e editar muda a de alteracao: a mais antiga e a do clipe
            let ts = [m.modified(), m.created()].into_iter().flatten().filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).filter(|t| *t > 946_684_800).min().unwrap_or(0);
            out.push(json!({"path": p.display().to_string(), "nome": stem, "jogo": sub.map(|s| jogo_do_nome(&s)).filter(|s| !s.is_empty()).unwrap_or_else(|| jogo_do_nome(&stem)), "fonte": f["id"], "ts": ts, "tam": m.len()}));
        });
    }
    out.sort_by_key(|x| std::cmp::Reverse(x["ts"].as_u64()));
    out.truncate(5000);
    out
}

/// Reconhece o clipe pelo nome do arquivo e o tamanho: se ele mudar de pasta, o nome e a estrela vao junto.
pub fn clip_chave(path: &str, tam: u64) -> String {
    format!("{}|{tam}", nome(Path::new(path)))
}

/// Junta em cada clipe o nome que a pessoa deu e se e favorito.
pub fn com_nome(c: &Connection, l: &mut [Value]) {
    let m: std::collections::HashMap<String, Value> = db::rows(c, "SELECT * FROM clips", &[]).unwrap_or_default().into_iter().map(|x| (x["key"].as_str().unwrap_or("").to_string(), x)).collect();
    for x in l {
        let i = m.get(&clip_chave(x["path"].as_str().unwrap_or(""), x["tam"].as_u64().unwrap_or(0)));
        x["fav"] = json!(i.is_some_and(|i| i["fav"] == 1));
        x["tipo"] = i.map(|i| i["tipo"].clone()).unwrap_or(Value::Null);
        x["titulo"] = i.map(|i| i["nome"].clone()).filter(|v| !v.is_null()).unwrap_or(if x["fonte"] == "tsuzuku" && x["tipo"].is_null() { x["nome"].clone() } else { Value::Null });
    }
}

/// "League of Legends (TM) Client" e "league-of-legends" sao o mesmo jogo.
pub fn chave(n: &str) -> String {
    let s = n.to_lowercase().replace("(tm)", "").replace(['™', '®', '©'], "");
    let s = re(r"(?i)[ _-]*(?:client|win64|win32|shipping|x64|launcher)\s*$").replace(&s, "").to_string();
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Da a cada clipe o nome da sessao dele. Quando o arquivo nao diz o jogo, vale o que estava aberto na hora.
pub fn por_jogo(c: &Connection, l: &mut [Value], alias: &serde_json::Map<String, Value>, mover: &serde_json::Map<String, Value>) {
    let jogos = db::rows(c, "SELECT id, title FROM items WHERE kind='jogo'", &[]).unwrap_or_default();
    let na_estante: std::collections::HashMap<String, (&str, &Value)> = jogos.iter().map(|j| (chave(j["title"].as_str().unwrap_or("")), (j["title"].as_str().unwrap_or(""), &j["id"]))).collect();
    let mut nomes: std::collections::HashMap<String, String> = Default::default();
    for x in l.iter_mut() {
        let mut n = x["jogo"].as_str().unwrap_or("").to_string();
        let k = chave(&n);
        if k.is_empty() || ["discord", "clip", "clips", "clipes", "desktop", "video", "videos", "replay", "nvidia", "captures"].contains(&k.as_str()) || k.chars().all(|c| c.is_ascii_digit()) {
            let ts = x["ts"].as_i64().unwrap_or(0);
            // o arquivo e gravado durante o jogo ou logo depois de fechar
            n = c.query_row("SELECT i.title FROM sessions s JOIN items i ON i.id=s.item WHERE s.ts<=?1+120 AND s.ts+s.seconds>=?1-600 ORDER BY ABS(?1-s.ts) LIMIT 1", [ts], |r| r.get(0)).unwrap_or_else(|_| "Outros".into());
        }
        if let Some(a) = alias.get(&chave(&n)).and_then(|v| v.as_str()) {
            n = a.into();
        }
        if let Some(m) = x["path"].as_str().and_then(|p| mover.get(p)).and_then(|v| v.as_str()) {
            n = m.into();
        }
        let k = chave(&n);
        x["item"] = Value::Null;
        if let Some((t, id)) = na_estante.get(&k) {
            n = t.to_string();
            x["item"] = (*id).clone();
        }
        // a mesma chave usa sempre o mesmo nome
        x["jogo"] = json!(nomes.entry(k).or_insert(n));
    }
}

/// Nome da miniatura guardada. Se o video mudar de tamanho ou de data, o nome muda e ela e refeita.
fn mini_chave(path: &str, m: &std::fs::Metadata) -> String {
    use sha2::{Digest, Sha256};
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Sha256::digest(format!("{path}|{}|{t}", m.len())).iter().take(12).map(|x| format!("{x:02x}")).collect()
}

/// Um quadro do video, em JPG pequeno. Pega o quadro-chave mais perto: achar o ponto exato demora bem mais.
fn mini_mpv(mpv: &Path, path: &str, t: &Path, onde: &str) -> Option<Vec<u8>> {
    std::fs::create_dir_all(t).ok()?;
    let mut cmd = std::process::Command::new(mpv);
    cmd.args(["--no-config", "--no-terminal", "--load-scripts=no", "--ytdl=no", "--no-audio", "--no-sub", "--frames=1", "--hr-seek=no", "--vd-lavc-threads=2", "--vo=image", "--vo-image-format=jpg", "--vf=scale=480:-2", "--really-quiet"]).arg(format!("--start={onde}")).arg(format!("--vo-image-outdir={}", t.display()));
    crate::player::discreto(&mut cmd);
    // dentro do app (sem console), o mpv grava a imagem e nao fecha: por isso nao espera ele sair
    cmd.arg("--").arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let pronta = || std::fs::read_dir(t).ok().and_then(|mut l| l.next()).and_then(|x| x.ok()).and_then(|f| std::fs::read(f.path()).ok()).filter(|b| b.starts_with(&[0xff, 0xd8]) && b.ends_with(&[0xff, 0xd9]));
    let mut b = None;
    if let Ok(mut f) = cmd.spawn() {
        for _ in 0..1000 {
            let saiu = matches!(f.try_wait(), Ok(Some(_)) | Err(_));
            b = pronta();
            if saiu || b.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = f.kill();
        let _ = f.wait();
    }
    let _ = std::fs::remove_dir_all(t);
    b
}

/// Deixa a miniatura e a duracao guardadas no disco. Devolve onde ficaram.
fn mini_faz(dir: &Path, path: &str, mpv: Option<&Path>) -> Option<PathBuf> {
    static N: AtomicU64 = AtomicU64::new(0);
    let p = Path::new(path);
    let m = std::fs::metadata(p).ok().filter(|m| m.is_file() && is_video(p))?;
    let d = dir.join("minis");
    let k = mini_chave(path, &m);
    let arq = d.join(format!("{k}.jpg"));
    if arq.exists() {
        return Some(arq);
    }
    let _ = std::fs::create_dir_all(&d);
    let n = N.fetch_add(1, SeqCst);
    let t0 = std::time::Instant::now();
    let b = mpv.and_then(|x| mini_mpv(x, path, &d.join(format!("{k}-{n}")), "10%")).or_else(|| sys::video_thumb(path))?;
    let t1 = t0.elapsed();
    let _ = std::fs::write(d.join(format!("{k}.txt")), sys::video_dur(path).to_string());
    if std::env::var("TG_AUTOTESTE").is_ok() {
        use std::io::Write;
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(d.join("tempo.log")).and_then(|mut f| writeln!(f, "{} imagem {t1:?} duracao {:?}", db::now(), t0.elapsed() - t1));
    }
    // grava com outro nome e troca, para ninguem ler pela metade
    let t = d.join(format!("{k}-{n}.tmp"));
    std::fs::write(&t, b).ok()?;
    std::fs::rename(&t, &arq).ok()?;
    Some(arq)
}

/// A imagem do video num certo segundo, para escolher o pedaco na montagem.
pub fn quadro(dir: &Path, path: &str, s: f64, mpv: &Path) -> Option<String> {
    static N: AtomicU64 = AtomicU64::new(0);
    if !is_video(Path::new(path)) {
        return None;
    }
    let b = mini_mpv(mpv, path, &dir.join("minis").join(format!("q-{}", N.fetch_add(1, SeqCst))), &format!("{:.2}", s.max(0.0)))?;
    Some(format!("data:image/jpeg;base64,{}", sys::b64(&b)))
}

/// Momentos mais barulhentos do clipe, guardados junto da miniatura.
pub fn momentos(dir: &Path, path: &str, mpv: &Path) -> Vec<(f64, f64)> {
    let Some(m) = std::fs::metadata(path).ok().filter(|_| is_video(Path::new(path))) else { return vec![] };
    let arq = dir.join("minis").join(format!("{}.som", mini_chave(path, &m)));
    if let Some(v) = std::fs::read(&arq).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        return v;
    }
    let Some(p) = crate::som::pcm(mpv, &dir.join("cortes"), path, 0.0, Some(1200.0)) else { return vec![] };
    let v = crate::som::momentos(&p);
    let _ = std::fs::create_dir_all(dir.join("minis"));
    let _ = std::fs::write(&arq, json!(v).to_string());
    v
}

/// Miniatura (data URL) e duracao.
pub fn miniatura(dir: &Path, path: &str, mpv: Option<PathBuf>) -> Value {
    let Some(arq) = mini_faz(dir, path, mpv.as_deref()) else { return if is_video(Path::new(path)) { json!({"img": null, "dur": sys::video_dur(path)}) } else { Value::Null } };
    let dur = std::fs::read_to_string(arq.with_extension("txt")).ok().and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
    let img = std::fs::read(&arq).ok().map(|b| format!("data:image/{};base64,{}", if b.starts_with(&[0x89]) { "png" } else { "jpeg" }, sys::b64(&b)));
    json!({"img": img, "dur": dur})
}

/// Ha um jogo aberto: o adiantamento das miniaturas espera ele fechar.
pub static JOGANDO: AtomicBool = AtomicBool::new(false);
/// Uma partida esta rolando de verdade: nem miniatura e feita, para nao pesar.
pub static EM_JOGO: AtomicBool = AtomicBool::new(false);
/// A aba Clipes foi aberta: adianta ja, com jogo ou sem.
pub static ADIANTA: AtomicBool = AtomicBool::new(false);

/// Deixa prontas as miniaturas que faltam, uma por vez e com prioridade baixa.
pub fn adianta(dir: &Path, l: &[Value], mpv: Option<PathBuf>, ruins: &mut std::collections::HashSet<String>) {
    let agora = std::time::SystemTime::now();
    let velho = |m: &std::fs::Metadata, s: u64| m.modified().ok().and_then(|t| agora.duration_since(t).ok()).is_some_and(|d| d.as_secs() > s);
    let mut usadas = std::collections::HashSet::new();
    let aba = ADIANTA.swap(false, SeqCst);
    for c in l {
        let Some(p) = c["path"].as_str() else { continue };
        let Ok(m) = std::fs::metadata(p) else { continue };
        let k = mini_chave(p, &m);
        usadas.insert(k.clone());
        // o que acabou de mudar pode ainda estar sendo gravado
        if ruins.contains(&k) || !velho(&m, 10) || EM_JOGO.load(SeqCst) || (JOGANDO.load(SeqCst) && !aba) || dir.join("minis").join(format!("{k}.jpg")).exists() {
            continue;
        }
        if mini_faz(dir, p, mpv.as_deref()).is_none() {
            ruins.insert(k);
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    // sobra de clipe apagado sai depois de um mes
    for e in std::fs::read_dir(dir.join("minis")).into_iter().flatten().flatten() {
        let n = nome(&e.path());
        if !usadas.contains(n.split(['.', '-']).next().unwrap_or("")) && e.metadata().is_ok_and(|m| m.is_file() && velho(&m, 30 * 86400)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/* ---------- capitulos de manga ---------- */

pub struct Cap {
    pub path: PathBuf,
    pub zip: bool,
    pub pags: Vec<String>,
}

/// O capitulo aberto no leitor e o seguinte, ja adiantado, com a posicao de cada um na lista.
/// A pagina pede as imagens pelo numero, nunca por um caminho.
#[derive(Default)]
pub struct Manga(pub Mutex<Vec<(usize, Cap)>>);

impl Manga {
    /// Garante o capitulo `idx` na memoria e solta os que ficaram longe. Devolve quantas paginas ele tem.
    pub fn poe(&self, idx: usize, path: &str) -> R<usize> {
        let mut g = self.0.lock().unwrap();
        g.retain(|x| x.0.abs_diff(idx) <= 1);
        if let Some(x) = g.iter().find(|x| x.0 == idx && x.1.path == Path::new(path)) {
            return Ok(x.1.pags.len());
        }
        let c = abre_cap(Path::new(path))?;
        let n = c.pags.len();
        g.retain(|x| x.0 != idx);
        g.push((idx, c));
        Ok(n)
    }
}

pub fn abre_cap(path: &Path) -> R<Cap> {
    let img = |n: &str| IMAGEM.contains(&ext(Path::new(n)).as_str()) && !n.starts_with("__MACOSX") && !n.contains("/._");
    let zip = path.is_file();
    let mut pags: Vec<String> = if zip {
        let z = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(path).map_err(|_| "Não consegui abrir esse arquivo.")?)).map_err(|_| "Esse arquivo não é um .cbz ou .zip válido.")?;
        z.file_names().filter(|n| img(n)).map(String::from).collect()
    } else {
        std::fs::read_dir(path).map_err(|_| "Não achei a pasta desse capítulo.")?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| img(n)).collect()
    };
    if pags.is_empty() {
        return Err("Não tem nenhuma imagem nesse capítulo.".into());
    }
    pags.sort_by(|a, b| natural(a, b));
    Ok(Cap { path: path.into(), zip, pags })
}

pub fn pagina(cap: &Cap, n: usize) -> Option<(Vec<u8>, &'static str)> {
    let nome = cap.pags.get(n)?;
    let b = if cap.zip {
        let mut z = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(&cap.path).ok()?)).ok()?;
        let f = z.by_name(nome).ok()?;
        let mut b = vec![];
        f.take(80 << 20).read_to_end(&mut b).ok()?;
        b
    } else {
        std::fs::read(cap.path.join(nome)).ok()?
    };
    let t = match ext(Path::new(nome)).as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        _ => "image/jpeg",
    };
    Some((b, t))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// So mede (roda no Windows, em video.ps1): o mpv contra a miniatura do proprio Windows.
    #[test]
    #[ignore]
    fn mede_miniatura() {
        let (v, m, d) = (std::env::var("TG_MEDE").unwrap(), std::env::var("TG_MPV").unwrap(), std::env::temp_dir().join("mede"));
        for i in 0..3 {
            // copia nova a cada vez, para o Windows nao usar a miniatura que ja guardou
            let c = std::env::temp_dir().join(format!("mede{i}.mp4"));
            std::fs::copy(&v, &c).unwrap();
            let c = c.display().to_string();
            let t = std::time::Instant::now();
            let a = mini_mpv(Path::new(&m), &c, &d, "10%").map(|b| b.len());
            let (ta, t) = (t.elapsed(), std::time::Instant::now());
            let b = sys::video_thumb(&c).map(|b| b.len());
            let (tb, t) = (t.elapsed(), std::time::Instant::now());
            println!("mpv {ta:?} {a:?} | windows {tb:?} {b:?} | duracao {} {:?}", sys::video_dur(&c), t.elapsed());
            let _ = std::fs::remove_file(&c);
        }
    }

    #[test]
    fn numeros() {
        for (a, p, t, n) in [
            ("[SubsPlease] Sousou no Frieren - 05 (1080p) [ABCD1234]", "Frieren", None, Some(5.0)),
            ("Attack on Titan S04E12 1080p WEB x265", "", Some(4), Some(12.0)),
            ("One Piece - 1071", "One Piece", None, Some(1071.0)),
            ("86 - Eighty Six - 03v2", "86", None, Some(3.0)),
            ("Episódio 7", "Temporada 2", Some(2), Some(7.0)),
            ("Mob Psycho 100 II - 08", "", None, Some(8.0)),
            ("07", "Season 3", Some(3), Some(7.0)),
            ("Naruto_Ep_023_720p", "", None, Some(23.0)),
            ("Show 2x05", "", Some(2), Some(5.0)),
            ("Blade Runner 2049", "", None, None),
        ] {
            assert_eq!(numero(a, p, false), (t, n), "{a}");
        }
        for (a, n) in [("Capítulo 412", 412.0), ("Vol.03 Ch.021.5", 21.5), ("Chapter_0007", 7.0), ("012", 12.0), ("Solo Leveling - c110 [Asura]", 110.0), ("Vol 2 - 15", 15.0)] {
            assert_eq!(numero(a, "", true).1, Some(n), "{a}");
        }
        assert_eq!(natural("ep 2", "ep 10"), Ordering::Less);
    }
    #[test]
    fn nomes_de_clipe() {
        for (a, b) in [("Aion 2 2026.12.20 - 21.33.10.05.DVR", "Aion 2"), ("League of Legends 2026.01.02 - 03.04.05.06.DVR", "League of Legends"), ("Neverness_To_Everness_2026-12-01_10-20-30", "Neverness To Everness"),
            ("League of Legends_26296f44-1135-465d-bc9b-eeb779f1f534", "League of Legends"), ("League of Legends 4570f312-fdd9-4da0-93d4-2c38b6b2775a (1)", "League of Legends"), ("eaebac2c-3a44-4fb6-817c-e83c6c79ff45", ""), ("Counter-Strike 2", "Counter-Strike 2")] {
            assert_eq!(jogo_do_nome(a), b);
        }
    }
    #[test]
    fn pastas() {
        let d = std::env::temp_dir().join(format!("tz-local-{}", std::process::id()));
        let w = |p: &str| { let p = d.join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, vec![1; 2000]).unwrap(); };
        for n in [1, 2, 10] { w(&format!("anime/Show - {n:02} [x].mkv")); }
        w("anime/Show - 02 [x].srt");
        w("manga/capa.jpg"); w("manga/Cap 1/1.jpg"); w("manga/Cap 1/2.jpg"); w("manga/Cap 2/1.png"); w("manga/Cap 10/1.png");
        w("Videos/NVIDIA/Aion 2/a.mp4"); w("Videos/Discord Clips/LoL 2026-01-02_1.mp4"); w("Videos/NVIDIA/nota.txt");
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        let s = |k: &str, l: &str| db::save_item(&c, &json!({"kind": k, "title": l, "local": d.join(l).display().to_string(), "progress": 1})).unwrap();
        let (a, m) = (s("anime", "anime"), s("manga", "manga"));
        let l = lista(&c, a).unwrap();
        assert_eq!(l.iter().map(|x| x["num"].as_f64().unwrap()).collect::<Vec<_>>(), [1.0, 2.0, 10.0]);
        assert_eq!(proximo(&c, a, &l), 1);
        let l = lista(&c, m).unwrap();
        assert_eq!(l.iter().map(|x| x["num"].as_f64().unwrap()).collect::<Vec<_>>(), [1.0, 2.0, 10.0]);
        assert_eq!(abre_cap(Path::new(l[0]["path"].as_str().unwrap())).unwrap().pags, ["1.jpg", "2.jpg"]);
        let v = Some(d.join("Videos"));
        let f = fontes(&c, v.clone());
        let l = clipes(&f, v);
        let mut j: Vec<(&str, &str)> = l.iter().map(|x| (x["fonte"].as_str().unwrap(), x["jogo"].as_str().unwrap())).collect();
        j.sort();
        assert_eq!(j, [("discord", "LoL"), ("nvidia", "Aion 2")]);
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn sessao_de_cada_jogo() {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        let id = db::save_item(&c, &json!({"kind": "jogo", "title": "League of Legends"})).unwrap();
        let dota = db::save_item(&c, &json!({"kind": "jogo", "title": "Dota 2"})).unwrap();
        c.execute("INSERT INTO sessions(item,ts,seconds) VALUES(?1,10000,1800)", [dota]).unwrap();
        let x = |p: &str, j: &str, ts: i64| json!({"path": p, "jogo": j, "ts": ts});
        let mut l = vec![x("a", "League of Legends (TM) Client", 1), x("b", "league_of_legends", 2), x("c", "Discord", 11000), x("d", "", 90000), x("e", "Aion2", 5), x("f", "Aion 2", 6)];
        let m = |k: &str, v: &str| serde_json::from_value(json!({k: v})).unwrap();
        por_jogo(&c, &mut l, &m("outros", "Bagunça"), &m("f", "Dota 2"));
        let v: Vec<&str> = l.iter().map(|x| x["jogo"].as_str().unwrap()).collect();
        assert_eq!(v, ["League of Legends", "League of Legends", "Dota 2", "Bagunça", "Aion2", "Dota 2"]);
        assert_eq!(l[0]["item"], json!(id));
    }
}
