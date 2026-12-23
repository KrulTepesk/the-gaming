//! Manda o progresso para o MyAnimeList. A pessoa entra no site do MyAnimeList pelo navegador;
//! o app so recebe uma autorizacao, que fica guardada cifrada no PC.
use crate::{api, db, phone::random_hex, sys, App};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const REDIRECT: &str = "http://localhost:47813/mal";
static WAITING: AtomicBool = AtomicBool::new(false);

fn file(a: &App) -> PathBuf {
    a.dir.join("mal.bin")
}
fn load(a: &App) -> Option<Value> {
    serde_json::from_slice(&sys::protect(&std::fs::read(file(a)).ok()?, true)?).ok()
}
fn save(a: &App, v: &Value) -> Result<(), String> {
    let b = sys::protect(v.to_string().as_bytes(), false).ok_or("O Windows não guardou a autorização.")?;
    std::fs::write(file(a), b).map_err(|e| e.to_string())
}

/// So letras e numeros viram o endereco sem precisar de codificacao.
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn token(a: &App, cid: &str, form: &[(&str, &str)]) -> Result<Value, String> {
    let u = api::base("TG_MAL", "https://myanimelist.net");
    let r = api::agent().post(&format!("{u}/v1/oauth2/token")).send_form(form);
    let r = r.map_err(|e| match e {
        ureq::Error::Status(400 | 401, _) => "O MyAnimeList recusou. Confira o Client ID e o endereço de retorno no cadastro.".to_string(),
        _ => "Não consegui falar com o MyAnimeList.".into(),
    })?;
    let v: Value = r.into_json().map_err(|_| "Resposta estranha do MyAnimeList.")?;
    let (Some(at), Some(rt)) = (v["access_token"].as_str(), v["refresh_token"].as_str()) else { return Err("O MyAnimeList não deu a autorização.".into()) };
    let t = json!({"cid": cid, "at": at, "rt": rt, "exp": db::now() + v["expires_in"].as_i64().unwrap_or(3600)});
    save(a, &t)?;
    Ok(t)
}

/// Abre o navegador, espera a pessoa autorizar e guarda. Devolve o nome da conta.
pub fn connect(a: &App, cid: &str) -> Result<String, String> {
    let cid = cid.trim();
    if cid.len() < 16 || cid.len() > 64 || !cid.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Esse não parece um Client ID. Ele é uma sequência de letras e números.".into());
    }
    if WAITING.swap(true, Ordering::SeqCst) {
        return Err("Já estou esperando a autorização no navegador.".into());
    }
    let r = connect2(a, cid);
    WAITING.store(false, Ordering::SeqCst);
    r
}

fn connect2(a: &App, cid: &str) -> Result<String, String> {
    let l = std::net::TcpListener::bind("127.0.0.1:47813").map_err(|_| "Outro programa usa a porta 47813. Feche e tente de novo.")?;
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (ver, state) = (random_hex(48), random_hex(12));
    let u = api::base("TG_MAL", "https://myanimelist.net");
    sys::open(&format!("{u}/v1/oauth2/authorize?response_type=code&client_id={cid}&state={state}&code_challenge={ver}&code_challenge_method=plain&redirect_uri={}", enc(REDIRECT)));
    let t0 = Instant::now();
    let code = loop {
        if t0.elapsed() > Duration::from_secs(300) {
            return Err("Passou o tempo e a autorização não chegou.".into());
        }
        let Ok((mut s, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let _ = s.set_nonblocking(false);
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        let mut b = [0u8; 8192];
        let n = s.read(&mut b).unwrap_or(0);
        let req = String::from_utf8_lossy(&b[..n]).to_string();
        let q = req.split(' ').nth(1).unwrap_or("").to_string();
        let g = |k: &str| q.split_once('?').and_then(|x| x.1.split('&').find_map(|p| p.strip_prefix(&format!("{k}=")).map(String::from)));
        let ok = q.starts_with("/mal?") && g("state").as_deref() == Some(state.as_str());
        let msg = if !ok { "Nada por aqui." } else if g("code").is_some() { "Pronto! Pode fechar esta aba e voltar para o The Gaming." } else { "Você não autorizou. Pode fechar esta aba." };
        let body = format!("<!doctype html><meta charset=utf-8><title>The Gaming</title><body style='font:20px sans-serif;background:#191b22;color:#f3efe4;display:grid;place-items:center;height:90vh'>{msg}");
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        if ok {
            break g("code").ok_or("Você não autorizou no MyAnimeList.")?;
        }
    };
    // o codigo pode vir com %XX; volta ao normal antes do formulario codificar de novo
    let code = unenc(&code);
    let t = token(a, cid, &[("client_id", cid), ("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("code_verifier", &ver)])?;
    let api = api::base("TG_MAL_API", "https://api.myanimelist.net");
    let nome = api::agent().get(&format!("{api}/v2/users/@me")).set("Authorization", &format!("Bearer {}", t["at"].as_str().unwrap_or(""))).call().ok()
        .and_then(|r| r.into_json::<Value>().ok()).and_then(|v| v["name"].as_str().map(String::from)).unwrap_or_else(|| "sua conta".into());
    let c = a.db.lock().unwrap();
    let _ = db::set_setting(&c, "mal_cid", cid);
    let _ = db::set_setting(&c, "mal_nome", &nome);
    Ok(nome)
}

fn unenc(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        if let (b'%', Some(x)) = (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            o.push(x);
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&o).into()
}

pub fn disconnect(a: &App) {
    let _ = std::fs::remove_file(file(a));
    let c = a.db.lock().unwrap();
    let _ = c.execute("DELETE FROM settings WHERE k='mal_nome'", []);
    let _ = c.execute("DELETE FROM mal_fila", []);
}

/// Marca que este item mudou e precisa ir para o MyAnimeList (se a conta estiver ligada).
pub fn enqueue(c: &Connection, id: i64) {
    let _ = c.execute("INSERT OR IGNORE INTO mal_fila SELECT id FROM items WHERE id=?1 AND mal_id IS NOT NULL AND kind NOT IN ('jogo','serie') AND EXISTS(SELECT 1 FROM settings WHERE k='mal_nome')", params![id]);
}

/// Envia o que esta na fila. O que falhar por internet fica para depois.
pub fn push(a: &App) {
    let l = db::rows(&a.db.lock().unwrap(), "SELECT i.id, i.kind, i.mal_id, i.status, i.progress, i.score FROM mal_fila f JOIN items i ON i.id=f.item LIMIT 10", &[]).unwrap_or_default();
    if l.is_empty() {
        return;
    }
    let Some(mut t) = load(a) else { return };
    let u = api::base("TG_MAL_API", "https://api.myanimelist.net");
    for i in l {
        if t["exp"].as_i64().unwrap_or(0) < db::now() + 120 {
            let (cid, rt) = (t["cid"].as_str().unwrap_or("").to_string(), t["rt"].as_str().unwrap_or("").to_string());
            match token(a, &cid, &[("client_id", &cid), ("grant_type", "refresh_token"), ("refresh_token", &rt)]) {
                Ok(n) => t = n,
                Err(e) => {
                    if e.contains("recusou") {
                        disconnect(a); // a autorizacao venceu: pede para ligar de novo
                    }
                    return;
                }
            }
        }
        let ler = matches!(i["kind"].as_str(), Some("manga" | "manhua" | "manhwa"));
        let st = match (i["status"].as_str().unwrap_or(""), ler) {
            ("andamento", false) => "watching",
            ("andamento", true) => "reading",
            ("completo", _) => "completed",
            ("pausado", _) => "on_hold",
            ("largado", _) => "dropped",
            (_, false) => "plan_to_watch",
            _ => "plan_to_read",
        };
        let n = (i["progress"].as_f64().unwrap_or(0.0).floor() as i64).to_string();
        let nota = i["score"].as_f64().map(|s| (s.round() as i64).clamp(0, 10).to_string());
        let mut f = vec![("status", st), (if ler { "num_chapters_read" } else { "num_watched_episodes" }, n.as_str())];
        if let Some(s) = &nota {
            f.push(("score", s));
        }
        let r = api::agent().request("PATCH", &format!("{u}/v2/{}/{}/my_list_status", if ler { "manga" } else { "anime" }, i["mal_id"].as_str().unwrap_or("0")))
            .set("Authorization", &format!("Bearer {}", t["at"].as_str().unwrap_or(""))).send_form(&f);
        match r {
            Err(ureq::Error::Status(401, _)) => {
                t["exp"] = json!(0);
                let _ = save(a, &t);
                return; // renova na proxima volta
            }
            Err(ureq::Error::Status(429 | 500.., _)) | Err(ureq::Error::Transport(_)) => return,
            _ => {
                let _ = a.db.lock().unwrap().execute("DELETE FROM mal_fila WHERE item=?1", params![i["id"].as_i64()]);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
#[test]
fn codifica() {
    assert_eq!(enc(REDIRECT), "http%3A%2F%2Flocalhost%3A47813%2Fmal");
    assert_eq!(unenc("a%2Fb%zz"), "a/b%zz");
}
