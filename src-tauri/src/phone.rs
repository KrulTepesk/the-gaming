//! Estante no celular pelo Wi-Fi de casa: um site pequeno servido pelo proprio PC.
//! So responde a aparelhos da rede local e so com o codigo que esta no QR.
use crate::{db, App};
use serde_json::{json, Value};
use std::net::{IpAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tiny_http::{Header, Method, Response, Server};

pub const PORT: u16 = 47812;

#[derive(Default)]
pub struct Phone(pub Mutex<Option<Arc<Server>>>);

pub fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("sem numeros aleatorios");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(i) => i.is_private() || i.is_loopback() || i.is_link_local(),
        IpAddr::V6(i) => i.is_loopback() || i.to_ipv4_mapped().is_some_and(|x| local(IpAddr::V4(x))) || (i.segments()[0] & 0xfe00) == 0xfc00 || (i.segments()[0] & 0xffc0) == 0xfe80,
    }
}

/// Endereco deste PC na rede (nao envia nada: so pergunta qual placa seria usada).
pub fn my_ip() -> Option<IpAddr> {
    #[cfg(debug_assertions)]
    if let Ok(i) = std::env::var("TG_IP") {
        return i.parse().ok();
    }
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|i| local(*i) && !i.is_loopback())
}

pub fn token(a: &App, novo: bool) -> String {
    let c = a.db.lock().unwrap();
    if let (false, Some(t)) = (novo, db::setting(&c, "tel_token")) {
        return t;
    }
    let t = random_hex(16);
    let _ = db::set_setting(&c, "tel_token", &t);
    t
}

pub fn start(app: &AppHandle, a: &App, p: &Phone) -> Result<(), String> {
    let mut g = p.0.lock().unwrap();
    if g.is_some() {
        return Ok(());
    }
    let s = Arc::new(Server::http(("0.0.0.0", PORT)).map_err(|_| "Outro programa já usa a porta do celular. Reinicie o PC e tente de novo.")?);
    *g = Some(s.clone());
    let (app, a) = (app.clone(), a.clone());
    std::thread::spawn(move || {
        for mut r in s.incoming_requests() {
            let resp = answer(&app, &a, &mut r);
            let _ = r.respond(resp);
        }
    });
    Ok(())
}

pub fn stop(p: &Phone) {
    if let Some(s) = p.0.lock().unwrap().take() {
        s.unblock();
    }
}

type Resp = Response<std::io::Cursor<Vec<u8>>>;

fn reply(code: u16, ty: &str, body: Vec<u8>) -> Resp {
    let h = |k: &str, v: &str| Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap();
    Response::from_data(body).with_status_code(code).with_header(h("Content-Type", ty)).with_header(h("Cache-Control", "no-store"))
        .with_header(h("X-Content-Type-Options", "nosniff"))
        .with_header(h("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' https: data: blob:; connect-src 'self'"))
}

fn js(code: u16, v: Value) -> Resp {
    reply(code, "application/json; charset=utf-8", v.to_string().into_bytes())
}

fn answer(app: &AppHandle, a: &App, r: &mut tiny_http::Request) -> Resp {
    if !r.remote_addr().is_some_and(|x| local(x.ip())) {
        return js(403, json!({"erro": "Só funciona na rede de casa."}));
    }
    let url = r.url().split('?').next().unwrap_or("/").to_string();
    if url == "/" && *r.method() == Method::Get {
        return reply(200, "text/html; charset=utf-8", include_bytes!("../../ui/celular.html").to_vec());
    }
    if url == "/icone.png" && *r.method() == Method::Get {
        return reply(200, "image/png", include_bytes!("../../ui/celular.png").to_vec());
    }
    let t = r.headers().iter().find(|h| h.field.equiv("X-Codigo")).map(|h| h.value.as_str().to_string()).unwrap_or_default();
    let certo = token(a, false);
    let igual = t.len() == certo.len() && t.bytes().zip(certo.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0;
    if !igual {
        std::thread::sleep(std::time::Duration::from_millis(300)); // tentar adivinhar fica inviavel
        return js(401, json!({"erro": "Leia o QR code de novo no PC."}));
    }
    let c = a.db.lock().unwrap();
    match (r.method().clone(), url.as_str()) {
        (Method::Get, "/api/estante") => {
            let l = db::rows(&c, "SELECT id, kind, title, status, season, progress, total, seasons, latest, latest_s, link, score, updated,
                CASE WHEN cover LIKE 'https://%' THEN cover WHEN cover IS NULL THEN NULL ELSE '*' END AS cover,
                (SELECT COALESCE(SUM(seconds),0) FROM sessions x WHERE x.item=items.id)+base AS played FROM items ORDER BY updated DESC", &[]);
            js(200, json!(l.unwrap_or_default()))
        }
        (Method::Get, u) if u.starts_with("/api/capa/") => {
            let id: i64 = u[10..].parse().unwrap_or(0);
            let d: String = c.query_row("SELECT cover FROM items WHERE id=?1", [id], |r| r.get(0)).unwrap_or_default();
            js(200, json!({"d": d}))
        }
        (Method::Post, "/api/passo") => {
            drop(c);
            let mut b = String::new();
            let _ = std::io::Read::read_to_string(&mut std::io::Read::take(r.as_reader(), 2000), &mut b);
            let v: Value = serde_json::from_str(&b).unwrap_or_default();
            let id = v["id"].as_i64().unwrap_or(0);
            let c = a.db.lock().unwrap();
            let l = db::rows(&c, "SELECT * FROM items WHERE id=?1", &[&id]).unwrap_or_default();
            let Some((s, n, am, st)) = l.first().and_then(|i| db::next(i, if v["d"] == -1 { -1.0 } else { 1.0 })) else {
                return js(409, json!({"erro": "Esse já é o último."}));
            };
            if let Err(e) = db::bump(&c, id, s, n, am, &st) {
                return js(500, json!({"erro": e}));
            }
            crate::mal::enqueue(&c, id);
            drop(c);
            let _ = app.emit("changed", ());
            js(200, json!({"season": s, "progress": n, "status": st}))
        }
        _ => js(404, json!({"erro": "Não existe."})),
    }
}

/// QR code com o endereco e o codigo de acesso.
pub fn qr(a: &App) -> Result<Value, String> {
    let ip = my_ip().ok_or("Não achei a rede deste PC. Confira o Wi-Fi ou o cabo.")?;
    let u = format!("http://{ip}:{PORT}/#{}", token(a, false));
    let q = qrcode::QrCode::new(u.as_bytes()).map_err(|e| e.to_string())?;
    let svg = q.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build();
    Ok(json!({"url": format!("http://{ip}:{PORT}"), "svg": svg}))
}

#[cfg(test)]
#[test]
fn so_rede_local() {
    let l = |s: &str| local(s.parse().unwrap());
    assert!(l("192.168.0.5") && l("10.1.1.1") && l("::1") && l("fe80::1") && l("::ffff:192.168.1.2"));
    assert!(!l("8.8.8.8") && !l("172.32.0.1") && !l("2001:db8::1") && !l("::ffff:8.8.8.8"));
    assert_eq!(random_hex(16).len(), 32);
}
