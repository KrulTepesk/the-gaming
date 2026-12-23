//! Status no Discord: conta para o Discord aberto neste PC o que esta sendo visto ou lido no app.
//! A conversa e por um canal local, sem senha e sem tocar na conta.
use crate::{db, player, reader, App, MangaPc, R};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Codigo do cadastro do Tsuzuku no Discord. E publico. Vazio = a pessoa poe o dela em Ajustes.
const ID: &str = "";

/// O que o app reconheceu no navegador: obra, episodio e quando viu pela ultima vez.
pub static NAVEGADOR: Mutex<Option<(i64, Option<f64>, Instant)>> = Mutex::new(None);

#[cfg(windows)]
type Fio = std::fs::File;
#[cfg(not(windows))]
type Fio = std::os::unix::net::UnixStream;

struct Canal(Fio);

fn abre() -> Option<Fio> {
    for i in 0..10 {
        #[cfg(windows)]
        let f = std::fs::OpenOptions::new().read(true).write(true).open(format!("{}{i}", std::env::var("TG_DISCORD").unwrap_or(r"\\.\pipe\discord-ipc-".into())));
        #[cfg(not(windows))]
        let f = std::os::unix::net::UnixStream::connect(format!("{}{i}", std::env::var("TG_DISCORD").unwrap_or("/tmp/discord-ipc-".into())));
        if let Ok(f) = f {
            return Some(f);
        }
    }
    None
}

impl Canal {
    fn manda(&mut self, op: u32, v: &Value) -> std::io::Result<()> {
        let b = v.to_string().into_bytes();
        let mut q = op.to_le_bytes().to_vec();
        q.extend((b.len() as u32).to_le_bytes());
        q.extend(b);
        self.0.write_all(&q)
    }
    fn le(&mut self) -> std::io::Result<(u32, Value)> {
        let mut h = [0u8; 8];
        self.0.read_exact(&mut h)?;
        let (op, n) = (u32::from_le_bytes(h[..4].try_into().unwrap()), u32::from_le_bytes(h[4..].try_into().unwrap()));
        if n > 1 << 20 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut b = vec![0; n as usize];
        self.0.read_exact(&mut b)?;
        Ok((op, serde_json::from_slice(&b).unwrap_or(Value::Null)))
    }
    fn liga(id: &str) -> R<Canal> {
        let mut c = Canal(abre().ok_or("Não achei o Discord aberto neste PC. Abra o Discord e tente de novo.")?);
        let caiu = |_| "O Discord não respondeu. Tente de novo.".to_string();
        c.manda(0, &json!({"v": 1, "client_id": id})).map_err(caiu)?;
        let (op, v) = c.le().map_err(caiu)?;
        if op == 2 || v["evt"] == "ERROR" {
            return Err("O Discord não reconheceu esse código. Confira se copiou o Application ID.".into());
        }
        Ok(c)
    }
    fn poe(&mut self, at: &Value) -> std::io::Result<()> {
        let n = db::now().to_string();
        self.manda(1, &json!({"cmd": "SET_ACTIVITY", "nonce": n, "args": {"pid": std::process::id(), "activity": at}}))?;
        loop {
            match self.le()? {
                (3, v) => self.manda(4, &v)?,
                (2, _) => return Err(std::io::ErrorKind::ConnectionAborted.into()),
                (_, v) if v["nonce"] == json!(n) => return Ok(()),
                _ => {}
            }
        }
    }
}

fn codigo(a: &App) -> Option<String> {
    let c = a.db.lock().unwrap();
    db::setting(&c, "discord_id").filter(|x| !x.is_empty()).or_else(|| (!ID.is_empty()).then(|| ID.into()))
}

/// Confere o codigo com o Discord aberto e guarda.
pub fn ligar(a: &App, id: Option<String>) -> R<()> {
    let id = match id {
        Some(i) => i.trim().to_string(),
        None => codigo(a).ok_or("Falta o Application ID.")?,
    };
    if !(17..=20).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("O Application ID é um número comprido, só com algarismos.".into());
    }
    Canal::liga(&id)?;
    let c = a.db.lock().unwrap();
    db::set_setting(&c, "discord_id", &id).and_then(|_| db::set_setting(&c, "discord", "1")).map_err(|e| e.to_string())
}

/// (obra, numero, posicao, duracao, pausado)
type Vendo = (i64, Option<f64>, f64, f64, bool);

fn vendo(app: &AppHandle) -> Option<Vendo> {
    if let Some(v) = player::vendo(app) {
        return Some(v);
    }
    if app.get_webview_window("mangapc").is_some() {
        let e = app.state::<MangaPc>().0.lock().unwrap().clone();
        if let Some(id) = e["item"].as_i64() {
            return Some((id, e["caps"][e["idx"].as_u64().unwrap_or(0) as usize]["num"].as_f64(), 0.0, 0.0, false));
        }
    }
    if app.get_webview_window("leitor").is_some() {
        if let Some((id, n)) = reader::lendo(app) {
            return Some((id, n, 0.0, 0.0, false));
        }
    }
    let n = NAVEGADOR.lock().unwrap();
    n.filter(|x| x.2.elapsed() < Duration::from_secs(20)).map(|x| (x.0, x.1, 0.0, 0.0, false))
}

/// O que aparece no perfil.
fn atividade(i: &Value, v: &Vendo, desde: i64, agora: f64) -> Value {
    let corta = |s: &str| { let s: String = s.chars().take(120).collect(); if s.chars().count() < 2 { format!("{s} ") } else { s } };
    let t = corta(i["title"].as_str().unwrap_or(""));
    let kind = i["kind"].as_str().unwrap_or("");
    let ler = matches!(kind, "manga" | "manhua" | "manhwa");
    let num = v.1.map(|n| n.to_string().replace('.', ","));
    let mut e = match (ler, num) {
        (true, Some(n)) => format!("Lendo o capítulo {n}"),
        (true, None) => "Lendo".into(),
        (_, _) if kind == "filme" => "Vendo o filme".into(),
        (_, Some(n)) if kind == "serie" => format!("Episódio {n} da temporada {}", i["season"].as_i64().unwrap_or(1)),
        (_, Some(n)) => format!("Episódio {n}"),
        _ => "Vendo agora".to_string(),
    };
    if v.4 {
        e.push_str(", pausado");
    }
    // tipo 3 = Assistindo; o 2 mostra o nome da obra na lista de amigos
    let mut a = json!({"type": 3, "status_display_type": 2, "details": t, "state": e});
    if let Some(c) = i["cover"].as_str().filter(|c| c.starts_with("https://") && c.len() < 256) {
        a["assets"] = json!({"large_image": c, "large_text": t});
    }
    if v.3 > 1.0 && !v.4 {
        let ini = agora - v.2;
        a["timestamps"] = json!({"start": (ini * 1000.0) as i64, "end": ((ini + v.3) * 1000.0) as i64});
    } else if !v.4 {
        a["timestamps"] = json!({"start": desde * 1000});
    }
    a
}

pub fn roda(app: AppHandle, a: App) {
    let mut canal: Option<Canal> = None;
    let mut antes: Option<(i64, Option<String>, bool, i64)> = None; // o que ja esta no Discord
    let mut desde = db::now();
    let mut tenta = Instant::now() - Duration::from_secs(60);
    let mut enviado = Instant::now();
    let rapido = std::env::var("TG_TESTE_SEG").is_ok();
    loop {
        std::thread::sleep(Duration::from_secs(if rapido { 1 } else { 5 }));
        let on = db::setting(&a.db.lock().unwrap(), "discord").as_deref() == Some("1");
        let v = if on { vendo(&app) } else { None };
        // o fim previsto muda quando a pessoa avanca ou volta o video
        let agora = db::now();
        let k = v.as_ref().map(|v| (v.0, v.1.map(|n| n.to_string()), v.4, if v.3 > 1.0 && !v.4 { agora - v.2 as i64 } else { 0 }));
        let igual = match (&antes, &k) {
            (None, None) => true,
            (Some(x), Some(y)) => x.0 == y.0 && x.1 == y.1 && x.2 == y.2 && (x.3 - y.3).abs() <= 6,
            _ => false,
        };
        // de vez em quando repete, para voltar sozinho se o Discord foi reaberto
        if igual && (antes.is_none() || enviado.elapsed() < Duration::from_secs(60)) {
            continue;
        }
        if canal.is_none() {
            if k.is_none() {
                antes = None; // o Discord fechou: nao tem o que limpar
                continue;
            }
            if tenta.elapsed() < Duration::from_secs(if rapido { 1 } else { 30 }) {
                continue;
            }
            tenta = Instant::now();
            canal = codigo(&a).and_then(|id| Canal::liga(&id).ok());
        }
        let Some(c) = canal.as_mut() else { continue };
        if antes.as_ref().map(|x| (x.0, &x.1)) != k.as_ref().map(|x| (x.0, &x.1)) {
            desde = agora;
        }
        let at = v.as_ref().and_then(|v| {
            let l = db::rows(&a.db.lock().unwrap(), "SELECT title, kind, cover, season FROM items WHERE id=?1", &[&v.0]).ok()?;
            Some(atividade(l.first()?, v, desde, agora as f64))
        }).unwrap_or(Value::Null);
        if c.poe(&at).is_ok() {
            antes = k;
            enviado = Instant::now();
        } else {
            canal = None;
            antes = None;
        }
    }
}

#[cfg(test)]
#[test]
fn texto_do_status() {
    let i = json!({"title": "Frieren", "kind": "anime", "cover": "https://x/y.jpg", "season": 1});
    let a = atividade(&i, &(1, Some(5.0), 60.0, 1440.0, false), 1000, 2000.0);
    assert_eq!((a["details"].as_str(), a["state"].as_str()), (Some("Frieren"), Some("Episódio 5")));
    assert_eq!((a["timestamps"]["start"].as_i64(), a["timestamps"]["end"].as_i64()), (Some(1_940_000), Some(3_380_000)));
    assert_eq!(a["assets"]["large_image"], "https://x/y.jpg");
    let p = atividade(&i, &(1, Some(5.0), 60.0, 1440.0, true), 1000, 2000.0);
    assert!(p["timestamps"].is_null() && p["state"] == "Episódio 5, pausado");
    let m = atividade(&json!({"title": "X", "kind": "manga", "cover": "data:image/png;base64,AA"}), &(1, Some(12.5), 0.0, 0.0, false), 1000, 2000.0);
    assert!(m["assets"].is_null() && m["state"] == "Lendo o capítulo 12,5" && m["details"] == "X ");
}

/// Com um Discord de mentira do outro lado do canal (TG_DISCORD).
#[cfg(test)]
#[test]
#[ignore]
fn canal_de_verdade() {
    let mut c = Canal::liga("112345678901234567").unwrap();
    c.poe(&json!({"type": 3, "details": "ação"})).unwrap();
    c.poe(&Value::Null).unwrap();
    println!("canal ok");
}
