//! Conversa com a extensao do navegador (pasta `extensao`): ela diz o episodio e em que ponto ele esta,
//! e este lado acha a obra na estante, marca e pergunta a nota. So atende este PC e so a extensao do Tsuzuku.
use crate::{db, App, R};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use tiny_http::{Header, Method, Response, Server};

pub const PORTA: u16 = 47814;
/// Vem da chave fixa do manifest.json: nenhum site consegue se passar por esta origem.
const ORIGEM: &str = "chrome-extension://inmbkihgejpnkpcfdedahfmdbkocjalj";
const ARQ: [(&str, &[u8]); 9] = [
    ("manifest.json", include_bytes!("../../extensao/manifest.json")),
    ("fundo.js", include_bytes!("../../extensao/fundo.js")),
    ("pagina.js", include_bytes!("../../extensao/pagina.js")),
    ("dentro.js", include_bytes!("../../extensao/dentro.js")),
    ("janela.html", include_bytes!("../../extensao/janela.html")),
    ("janela.js", include_bytes!("../../extensao/janela.js")),
    ("i32.png", include_bytes!("../../extensao/i32.png")),
    ("i128.png", include_bytes!("../../extensao/i128.png")),
    ("LEIA-ME.txt", "Esta pasta e a extensao do Tsuzuku para o navegador. Se ela for apagada, a extensao para de funcionar.\r\n".as_bytes()),
];

#[derive(Default)]
pub struct Ext {
    serv: Mutex<Option<Arc<Server>>>,
    abas: Mutex<HashMap<i64, Aba>>,
    /// ultima vez que a extensao deu noticia, em segundos
    vista: Mutex<i64>,
    /// ultima vez que ela mostrou um video, para o app nao perguntar em dobro pelo titulo da janela
    video: Mutex<Option<Instant>>,
}

#[derive(Clone)]
struct Aba {
    chave: String,
    obra: Value,
    pos: f64,
    dur: f64,
    seg: f64,
    ult: Instant,
    pediu: bool,
    avisou: bool,
}

fn versao() -> String {
    serde_json::from_slice::<Value>(ARQ[0].1).ok().and_then(|v| v["version"].as_str().map(String::from)).unwrap_or_default()
}

/// Escreve os arquivos na pasta de dados. O navegador le daqui.
pub fn pasta(a: &App) -> R<String> {
    let d = a.dir.join("extensao");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    for (n, b) in ARQ {
        if std::fs::read(d.join(n)).ok().as_deref() != Some(b) {
            std::fs::write(d.join(n), b).map_err(|_| "Não consegui gravar a pasta da extensão.")?;
        }
    }
    Ok(d.display().to_string())
}

pub fn liga(app: &AppHandle, a: &App) -> R<()> {
    let e = app.state::<Ext>();
    let mut g = e.serv.lock().unwrap();
    if g.is_some() {
        return Ok(());
    }
    let s = Arc::new(Server::http(("127.0.0.1", PORTA)).map_err(|_| "Outro programa já usa a porta da extensão. Reinicie o PC e tente de novo.")?);
    *g = Some(s.clone());
    let (app, a) = (app.clone(), a.clone());
    std::thread::spawn(move || {
        for mut r in s.incoming_requests() {
            let (code, v) = atende(&app, &a, &mut r);
            let h = |k: &str, v: &str| Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap();
            let _ = r.respond(Response::from_data(v.to_string()).with_status_code(code).with_header(h("Content-Type", "application/json; charset=utf-8")).with_header(h("Access-Control-Allow-Origin", ORIGEM)).with_header(h("Cache-Control", "no-store")));
        }
    });
    Ok(())
}

pub fn desliga(app: &AppHandle) {
    if let Some(s) = app.state::<Ext>().serv.lock().unwrap().take() {
        s.unblock();
    }
}

/// A extensao mostrou um video ha pouco?
pub fn viva(app: &AppHandle) -> bool {
    app.state::<Ext>().video.lock().unwrap().is_some_and(|t| t.elapsed().as_secs() < 60)
}

pub fn estado(app: &AppHandle, a: &App) -> Value {
    let on = app.state::<Ext>().serv.lock().unwrap().is_some();
    json!({"on": on, "vista": *app.state::<Ext>().vista.lock().unwrap(), "pasta": a.dir.join("extensao").display().to_string(), "falta": faltam(&a.db.lock().unwrap())})
}

fn atende(app: &AppHandle, a: &App, r: &mut tiny_http::Request) -> (u16, Value) {
    let origem = r.headers().iter().find(|h| h.field.equiv("Origin")).map(|h| h.value.as_str().to_string()).unwrap_or_default();
    if origem != ORIGEM || *r.method() != Method::Post || !r.remote_addr().is_some_and(|x| x.ip().is_loopback()) {
        return (403, json!({"erro": "Só a extensão do Tsuzuku."}));
    }
    let rota = r.url().to_string();
    let mut b = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::Read::take(r.as_reader(), 20_000), &mut b);
    let v: Value = serde_json::from_str(&b).unwrap_or_default();
    let e = app.state::<Ext>();
    let antes = std::mem::replace(&mut *e.vista.lock().unwrap(), db::now());
    if antes < db::now() - 60 {
        let _ = app.emit("ext_oi", ());
    }
    match rota.as_str() {
        "/oi" => (200, json!({"ok": true, "versao": versao()})),
        "/estado" => (200, recebe(app, a, &v)),
        "/saiu" => {
            let x = e.abas.lock().unwrap().remove(&v["aba"].as_i64().unwrap_or(0));
            if let Some(p) = x.and_then(|x| fechou(a, x)) {
                // a pagina se foi: a pergunta vai para o app e para o aviso do Windows
                crate::pergunta(app, a, p);
            }
            (200, json!({"ok": true}))
        }
        "/resposta" => {
            let (k, n, sim) = (v["k"].as_str().unwrap_or(""), v["nota"].as_f64(), v["sim"] == true);
            (200, json!({"ok": crate::responde(app, a, k, sim, n).is_ok()}))
        }
        _ => (404, json!({"erro": "Não existe."})),
    }
}

/// Viu o bastante para perguntar?
fn acabou(pos: f64, dur: f64, fim: bool) -> bool {
    fim || pos >= dur * 0.94 || dur > 900.0 && dur - pos < 100.0
}

/// Saiu do episodio: se faltava so o encerramento, conta como visto.
fn fechou(a: &App, x: Aba) -> Option<Value> {
    if x.pediu || x.dur < 240.0 || x.pos < x.dur * 0.8 {
        return None;
    }
    proposta(&a.db.lock().unwrap(), &x.obra)
}

fn recebe(app: &AppHandle, a: &App, v: &Value) -> Value {
    let e = app.state::<Ext>();
    let (pos, dur, tocando) = (v["pos"].as_f64().unwrap_or(0.0), v["dur"].as_f64().unwrap_or(0.0), v["tocando"] == true);
    let aba = v["aba"].as_i64().unwrap_or(0);
    let chave = format!("{}|{}|{}|{}|{}", v["nome"].as_str().unwrap_or(""), v["temp_nome"].as_str().unwrap_or(""), v["temp"], v["ep"], v["titulo"].as_str().unwrap_or(""));
    if v["nome"].as_str().unwrap_or("").trim().is_empty() || dur < 240.0 {
        return json!({"ok": true});
    }
    *e.video.lock().unwrap() = Some(Instant::now());
    let mut pede = None;
    let mut x = {
        let mut g = e.abas.lock().unwrap();
        g.retain(|_, x| x.ult.elapsed().as_secs() < 7200);
        match g.remove(&aba) {
            Some(x) if x.chave == chave => x,
            velho => {
                drop(g);
                // foi para o proximo sem ver o encerramento
                pede = velho.and_then(|x| fechou(a, x));
                Aba { chave, obra: v.clone(), pos: 0.0, dur: 0.0, seg: 0.0, ult: Instant::now(), pediu: false, avisou: false }
            }
        }
    };
    if tocando {
        x.seg += x.ult.elapsed().as_secs_f64().min(10.0);
    }
    (x.pos, x.dur, x.ult) = (pos, dur, Instant::now());
    let achou = {
        let c = a.db.lock().unwrap();
        let r = acha(&c, v);
        if let Some((i, _, n, _)) = &r {
            if tocando {
                *crate::discord::NAVEGADOR.lock().unwrap() = Some((i["id"].as_i64().unwrap_or(0), Some(*n), Instant::now()));
            }
            if !x.pediu && acabou(pos, dur, v["fim"] == true) && x.seg > if cfg!(debug_assertions) { 0.0 } else { 60.0 } {
                x.pediu = true;
                pede = pede.or_else(|| proposta(&c, v));
            }
        }
        r.map(|r| json!({"id": r.0["id"], "title": r.0["title"], "num": r.2, "temp": r.1}))
    };
    if achou.is_none() && !x.avisou && x.seg > if cfg!(debug_assertions) { 2.0 } else { 45.0 } {
        x.avisou = true;
        if anota(&a.db.lock().unwrap(), v) {
            let _ = app.emit("ext_falta", ());
        }
    }
    e.abas.lock().unwrap().insert(aba, x);
    json!({"ok": true, "achou": achou, "pede": pede.and_then(|p| crate::pergunta_ext(app, a, p))})
}

/* ---------- qual obra da estante e esta ---------- */

fn mapa(c: &Connection) -> serde_json::Map<String, Value> {
    db::setting(c, "ext_alias").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default()
}

/// Minusculas, sem acento, e tudo que nao e letra ou numero vira um espaco so.
fn norm(s: &str) -> String {
    let t: String = s.to_lowercase().chars().filter(|c| *c != '\'' && *c != '’').map(|c| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        c if c.is_alphanumeric() => c,
        _ => ' ',
    }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Nome do site sem o que varia: serve de chave para "Round 6" = "Squid Game". Na Crunchyroll, cada
/// temporada costuma ser uma obra separada na estante.
fn chave(v: &Value) -> String {
    let t = if v["site"] == "Crunchyroll" && v["temp"].as_i64().unwrap_or(1) > 1 { format!("|{}", v["temp"]) } else { String::new() };
    format!("{}{t}", norm(v["nome"].as_str().unwrap_or("")))
}

/// Numero de temporada dito no nome: "Kurogane 2", "Kurogane 2nd Season", "Kurogane II".
fn no_nome(resto: &str) -> Option<i64> {
    let r = format!(" {} ", resto.replace("season", " ").replace("temporada", " ").replace("part", " ").replace("cour", " "));
    for (n, l) in [(5, " v "), (4, " iv "), (3, " iii "), (2, " ii ")] {
        if r.contains(l) {
            return Some(n);
        }
    }
    r.split_whitespace().find_map(|p| p.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h', 'a']).parse::<i64>().ok()).filter(|n| (1..30).contains(n))
}

/// (obra, temporada, numero, certo). `certo` falso = o numero e o proximo da estante, e nao o do site.
fn acha(c: &Connection, v: &Value) -> Option<(Value, i64, f64, bool)> {
    let itens = db::rows(c, "SELECT id, kind, title, alt, source, season, progress, total, seasons, status, updated FROM items WHERE kind IN ('anime','serie','filme')", &[]).ok()?;
    let (temp, ep, filme) = (v["temp"].as_i64(), v["ep"].as_f64(), v["filme"] == true);
    let crunchy = v["site"] == "Crunchyroll";
    let m = mapa(c);
    let i = if let Some(id) = m.get(&chave(v)).and_then(|x| x.as_i64()) {
        itens.iter().find(|i| i["id"] == id)?.clone()
    } else {
        let (nome, tn) = (norm(v["nome"].as_str()?), norm(v["temp_nome"].as_str().unwrap_or("")));
        if nome.chars().count() < 2 {
            return None;
        }
        let mut melhor: Option<(i64, i64, &Value)> = None;
        for i in &itens {
            let k = i["kind"].as_str().unwrap_or("");
            // a Crunchyroll so tem anime; nas outras, filme e filme e serie e serie (ou anime)
            if (k == "filme") != filme && !(crunchy && filme) || crunchy && k == "serie" {
                continue;
            }
            let mut p = 0;
            for t in [&i["title"], &i["alt"]] {
                let n = norm(t.as_str().unwrap_or(""));
                if n.is_empty() || n.parse::<i64>().is_ok() && t != &i["title"] {
                    continue; // nas series, `alt` e o ano
                }
                let q = if !tn.is_empty() && n == tn { 100 } else if n == nome {
                    if k == "anime" && temp.unwrap_or(1) > 1 { 50 } else { 90 }
                } else if k == "anime" && n.starts_with(&format!("{nome} ")) {
                    match (no_nome(&n[nome.len()..]), temp) {
                        (Some(a), Some(b)) if a == b => 80,
                        (None, _) => 30,
                        _ => 0,
                    }
                } else if nome.starts_with(&format!("{n} ")) && n.chars().count() >= 8 { 20 } else { 0 };
                p = p.max(q);
            }
            if p == 0 {
                continue;
            }
            // empate: a que esta sendo vista
            let s = match i["status"].as_str() { Some("andamento") => 9, Some("quero" | "pausado") => 5, Some("completo") => 1, _ => 0 };
            let x = (p + s, i["updated"].as_i64().unwrap_or(0), i);
            if melhor.as_ref().is_none_or(|b| (x.0, x.1) > (b.0, b.1)) {
                melhor = Some(x);
            }
        }
        melhor?.2.clone()
    };
    let s = i["season"].as_i64().unwrap_or(1);
    if i["kind"] == "filme" {
        return Some((i, 1, 1.0, true));
    }
    let prox = |i: &Value| db::next(i, 1.0).map(|x| (x.0, x.1)).unwrap_or((s, i["progress"].as_f64().unwrap_or(1.0)));
    let Some(n) = ep else {
        let (t, n) = prox(&i);
        return Some((i, t, n, false));
    };
    if i["kind"] == "serie" {
        return Some((i, temp.unwrap_or(s), n, true));
    }
    // anime: o site pode contar sem parar de uma temporada para a outra, e a estante recomeca
    if i["total"].as_f64().is_some_and(|t| t > 0.0 && n > t) {
        let (_, n) = prox(&i);
        return Some((i, 1, n, false));
    }
    Some((i, 1, n, true))
}

/// O que perguntar sobre este episodio: marcar, dar nota ou nada.
fn proposta(c: &Connection, v: &Value) -> Option<Value> {
    let (i, t, n, certo) = acha(c, v)?;
    let id = i["id"].as_i64()?;
    let feito = if i["kind"] == "serie" { (i["season"].as_i64().unwrap_or(1), i["progress"].as_f64().unwrap_or(0.0)) >= (t, n) } else { i["progress"].as_f64().unwrap_or(0.0) >= n };
    let modo = db::setting(c, "auto").unwrap_or("perguntar".into());
    let nota = crate::quer_nota(c) && db::falta_nota(c, id, Some(t), n).is_some();
    if (feito || modo == "nao") && !nota {
        return None;
    }
    let marcar = !feito && modo != "nao";
    let k = if marcar { format!("{id}-{}", db::now()) } else { format!("n{id}-{}-{n}", if i["kind"] == "serie" { t } else { 1 }) };
    Some(json!({"id": id, "season": t, "temp": if i["kind"] == "serie" { t } else { 1 }, "num": n, "title": i["title"], "kind": i["kind"], "certo": certo, "k": k, "marcar": marcar, "nota": nota}))
}

/* ---------- os nomes que nao estao na estante ---------- */

pub fn faltam(c: &Connection) -> Vec<Value> {
    db::setting(c, "ext_falta").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default()
}

/// Guarda o nome para a pessoa ligar a uma obra. Devolve false se ele ja estava la ou foi ignorado.
fn anota(c: &Connection, v: &Value) -> bool {
    let k = chave(v);
    let mut l = faltam(c);
    if mapa(c).contains_key(&k) || l.iter().any(|x| x["chave"] == json!(k)) {
        return false;
    }
    l.insert(0, json!({"chave": k, "nome": v["nome"], "site": v["site"], "filme": v["filme"], "temp": v["temp"]}));
    l.truncate(20);
    db::set_setting(c, "ext_falta", &json!(l).to_string()).is_ok()
}

/// `id` 0 = ignorar.
pub fn aponta(c: &Connection, chave: &str, id: i64) -> R<()> {
    let mut m = mapa(c);
    m.insert(chave.into(), json!(id));
    let mut l = faltam(c);
    l.retain(|x| x["chave"] != chave);
    db::set_setting(c, "ext_falta", &json!(l).to_string()).map_err(|e| e.to_string())?;
    db::set_setting(c, "ext_alias", &Value::Object(m).to_string()).map_err(|e| e.to_string())
}

#[cfg(test)]
#[test]
fn acha_a_obra() {
    let c = Connection::open_in_memory().unwrap();
    db::init(&c).unwrap();
    let p = |v: Value| db::save_item(&c, &v).unwrap();
    let k1 = p(json!({"kind":"anime","title":"Kurogane","total":12,"progress":12,"status":"completo"}));
    let k2 = p(json!({"kind":"anime","title":"Kurogane 2nd Season","total":12,"progress":3,"status":"andamento"}));
    let sq = p(json!({"kind":"serie","title":"Squid Game","alt":"2021","season":1,"progress":2,"status":"andamento","source":"tvmaze","source_id":"1"}));
    let f = p(json!({"kind":"filme","title":"O Farol","status":"quero"}));
    let a = |v: Value| acha(&c, &v).map(|x| (x.0["id"].as_i64().unwrap(), x.1, x.2, x.3));
    let cr = |n: &str, t: i64, e: f64| json!({"site":"Crunchyroll","nome":n,"temp":t,"ep":e});
    assert_eq!(a(cr("Kurogane", 1, 5.0)), Some((k1, 1, 5.0, true)));
    assert_eq!(a(cr("Kurogane", 2, 4.0)), Some((k2, 1, 4.0, true)));
    assert_eq!(a(cr("Kurogane", 2, 16.0)), Some((k2, 1, 4.0, false)), "o site conta sem recomecar");
    assert_eq!(a(json!({"site":"Netflix","nome":"Squid Game","temp":2,"ep":1.0})), Some((sq, 2, 1.0, true)));
    assert_eq!(a(json!({"site":"Netflix","nome":"O Farol","filme":true})), Some((f, 1, 1.0, true)));
    let r6 = json!({"site":"Netflix","nome":"Round 6","temp":1,"ep":3.0});
    assert!(a(r6.clone()).is_none() && a(json!({"site":"Netflix","nome":"2021","temp":1,"ep":1})).is_none());
    assert!(anota(&c, &r6) && !anota(&c, &r6));
    aponta(&c, "round 6", sq).unwrap();
    assert!(faltam(&c).is_empty());
    assert_eq!(a(r6.clone()), Some((sq, 1, 3.0, true)));
    let x = proposta(&c, &r6).unwrap();
    assert!(x["marcar"] == true && x["nota"] == true);
    db::mark(&c, sq, 1, 3.0).unwrap();
    assert!(proposta(&c, &r6).unwrap()["marcar"] == false, "ja marcado: so a nota");
    db::da_nota(&c, sq, 1, 3.0, Some(9.0)).unwrap();
    assert!(proposta(&c, &r6).is_none());
    aponta(&c, "round 6", 0).unwrap();
    assert!(a(r6.clone()).is_none() && !anota(&c, &r6), "ignorado");
    assert!(acabou(1330.0, 1420.0, false) && !acabou(1200.0, 1420.0, false) && acabou(5.0, 10.0, true));
}
