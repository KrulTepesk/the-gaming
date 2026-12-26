//! O servidor da janela: só responde neste computador, só para a própria janela.

use crate::lp::app::{mine, App, State};
use crate::lp::draft::{build, suggest, ByRole, DraftReq};
use crate::lp::evolve::{summary, weeks};
use crate::lp::live;
use crate::lp::local;
use crate::lp::os;
use crate::lp::report::{analyze, FLAGS};
use crate::lp::riot::region;
use crate::lp::statics::{dd_base, fetch, Static};
use crate::lp::stats::bench_tips;
use crate::lp::util::*;
use crate::lp::vision::{smaller, Vision, NOT_FOUND};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const BODY_LIMIT: usize = 40 << 20;

struct Req {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    body: Vec<u8>,
}
struct Out {
    code: u16,
    mime: &'static str,
    body: Vec<u8>,
}

fn ok(v: &impl Serialize) -> Out {
    Out { code: 200, mime: "application/json; charset=utf-8", body: serde_json::to_vec(v).unwrap_or_default() }
}
fn bad(code: u16, t: &str) -> Out {
    Out { code, ..ok(&json!({"error": t})) }
}
fn plain(code: u16, t: &str) -> Out {
    Out { code, mime: "text/plain; charset=utf-8", body: t.into() }
}
fn done() -> Out {
    ok(&json!({"ok": true}))
}

fn unesc(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() => {
                o.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
                i += 2;
            }
            b'+' => o.push(b' '),
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// pede atende a tela. `None` no corpo e uma leitura.
pub fn pede(a: &Arc<App>, target: &str, body: Option<Vec<u8>>) -> (u16, Vec<u8>) {
    let (path, q, _) = cut(target, '?');
    let q = Req {
        method: if body.is_some() { "POST" } else { "GET" }.into(),
        path: format!("/api/{}", unesc(&path.replace('+', "%2B"))),
        query: q.split('&').map(|x| cut(x, '=')).map(|(k, v, _)| (unesc(k), unesc(v))).collect(),
        body: body.unwrap_or_default(),
    };
    if q.body.len() > BODY_LIMIT {
        return (413, b"{}".to_vec());
    }
    // uma falha em um pedido nao pode derrubar o app
    let o = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| route(a, &q))).unwrap_or_else(|_| bad(500, "Algo falhou aqui dentro. Tente de novo."));
    (o.code, o.body)
}

/// imagem devolve um icone, baixando na primeira vez.
pub fn imagem(a: &App, path: &str) -> Option<(Vec<u8>, &'static str)> {
    let p = unesc(&path.trim_start_matches('/').replace('+', "%2B"));
    let o = image(a, &p);
    (o.code == 200).then_some((o.body, o.mime))
}

fn read<'a, T: Deserialize<'a>>(q: &'a Req) -> Option<T> {
    (q.body.len() <= 1 << 20).then(|| serde_json::from_slice(&q.body).ok()).flatten()
}

fn route(a: &Arc<App>, q: &Req) -> Out {
    let arg = |k: &str| q.query.get(k).map(|s| s.as_str()).unwrap_or("");
    let wrong = || bad(400, "pedido inválido");
    match (q.method.as_str(), q.path.as_str()) {
        ("GET", "/api/state") => state(a),
        ("GET", "/api/static") => match &a.lock().st {
            Some(st) => {
                let flags: Map<String, Value> = FLAGS.iter().map(|(k, t, d)| (k.to_string(), json!({"Title": t, "Tip": d}))).collect();
                ok(&json!({"champs": st.list(), "items": st.items, "runes": st.runes, "flags": flags}))
            }
            None => bad(503, "carregando"),
        },
        ("POST", "/api/config") => config(a, q),
        ("POST", "/api/note") => {
            let Some(n) = read::<Note>(q).filter(|n| !n.key.is_empty() && n.key.len() <= 120) else { return wrong() };
            let mut s = a.lock();
            if n.text.trim().is_empty() {
                s.cfg.notes.remove(&n.key);
            } else {
                s.cfg.notes.insert(n.key, n.text);
            }
            a.save_config(&s).map_or_else(|_| bad(500, "Não consegui salvar a anotação."), |_| done())
        }
        ("POST", "/api/draft") => {
            let Some(d) = read::<DraftReq>(q).filter(|d| ["T", "J", "M", "B", "S"].contains(&d.role.as_str())) else { return wrong() };
            let s = a.lock();
            let Some(st) = &s.st else { return bad(503, "carregando") };
            ok(&suggest(st, &s.ag, &mine(&s.reports, "", false), &s.cfg.styles, &s.model, &d))
        }
        ("POST", "/api/build") => {
            let Some(b) = read::<Build>(q) else { return wrong() };
            let mut s = a.lock();
            let Some(st) = s.st.clone().filter(|st| st.champs.contains_key(&b.champ)) else { return bad(400, "campeão desconhecido") };
            if s.viewed.last() != Some(&b.champ) {
                s.viewed.push(b.champ.clone());
                if s.viewed.len() > 2 {
                    s.viewed.remove(0);
                }
            }
            ok(&build(&st, &s.ag, &mine(&s.reports, "", false), &b.champ, &b.role, &b.foes))
        }
        ("GET", "/api/matches") => {
            let s = a.lock();
            let rs = mine(&s.reports, arg("role"), arg("ranked") == "1");
            #[derive(Serialize)]
            struct Res<'a, A, B, C> {
                matches: &'a [&'a crate::lp::report::Report],
                analysis: A,
                bench: B,
                weeks: C,
                pdl: &'a [crate::lp::evolve::Lp],
            }
            ok(&Res { matches: &rs, analysis: analyze(&rs), bench: bench_tips(&s.ag, &rs), weeks: weeks(&rs, chrono::Local::now()), pdl: &s.lps })
        }
        ("GET", "/api/summary") => {
            let s = a.lock();
            let Some(r) = s.reports.get(arg("id")) else { return bad(404, "partida não encontrada") };
            let opp = s.st.as_ref().map(|st| st.name(&r.opp)).unwrap_or_else(|| r.opp.clone());
            ok(&json!({"match": r, "summary": summary(r, &mine(&s.reports, "", false), &s.cfg.goal, &s.lps, &opp)}))
        }
        ("POST", "/api/goal") => {
            let next = read::<Value>(q).is_some_and(|v| v["next"] == true);
            let mut s = a.lock();
            if next && !s.cfg.goal.id.is_empty() {
                s.swap_goal();
                let _ = a.save_config(&s);
            }
            ok(&json!({"goal": s.cfg.goal.view(&mine(&s.reports, "", false), "")}))
        }
        ("POST", "/api/seen") => {
            // a janela já abriu o que o aviso pedia
            let mut s = a.lock();
            s.fresh.clear();
            s.nav.clear();
            done()
        }
        ("GET", "/api/live") => ok(&live::view(&a.lock())),
        ("POST", "/api/live/now") => {
            // adianta a próxima consulta, no máximo uma a cada 5 segundos
            let s = a.lock();
            if let Some(c) = s.ctx.as_ref().filter(|_| now_ms() - s.live_at > 5000) {
                c.poke(Wake::Live);
            }
            done()
        }
        ("POST", "/api/detect") => match local::detect(a) {
            Ok(id) => ok(&json!({"riotId": id})),
            Err(e) => bad(404, e),
        },
        ("POST", "/api/print") => {
            let Some(v) = a.vision() else { return bad(503, "Ainda estou baixando a arte dos campeões. Tente de novo em um minuto.") };
            a.hold.store(now_s() + 360, Ordering::Relaxed); // guarda consultas para quando a partida abrir
            v.analyze(&q.body).map_or_else(|e| bad(422, &e), |r| ok(&r))
        }
        ("POST", "/api/rows") => {
            let Some(r) = read::<live::Rows>(q).filter(|r| r.allies.len() == 5 && r.foes.len() == 5) else { return wrong() };
            let s = a.lock();
            let Some(st) = &s.st else { return bad(503, "carregando") };
            live::rows(st, &s.ag, &s.cfg.riot_id, r).map_or_else(|| bad(422, NOT_FOUND), |v| ok(&v))
        }
        ("POST", "/api/portal") => os::open_url("https://developer.riotgames.com/").map_or_else(|_| bad(500, "Não consegui abrir. Acesse developer.riotgames.com no navegador."), |_| done()),
        // os feiticos de invocador, com o que fazem
        ("GET", "/api/spells") => {
            let Some(ver) = ({ let s = a.lock(); s.st.as_ref().map(|st| st.version.clone()) }) else { return bad(503, "carregando") };
            spells(a, &ver).map_or_else(|| bad(503, "sem os feitiços"), |v| ok(&v))
        }
        // as habilidades do campeao: icone, nome e o que faz
        ("GET", "/api/skills") => {
            let Some((al, ver)) = ({ let s = a.lock(); s.st.as_ref().and_then(|st| Some((st.champs.get(arg("champ"))?.alias.clone(), st.version.clone()))) }) else { return bad(404, "campeão desconhecido") };
            skills(a, &al, &ver).map_or_else(|| bad(503, "sem as habilidades"), |v| ok(&v))
        }
        _ => plain(404, "não encontrado"),
    }
}

fn mime(f: &str) -> &'static str {
    match f.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "gz" => "application/gzip",
        _ => "application/octet-stream",
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Note {
    key: String,
    text: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Build {
    #[serde(deserialize_with = "txt")]
    champ: String,
    #[serde(deserialize_with = "txt")]
    role: String,
    #[serde(deserialize_with = "nz")]
    foes: ByRole,
}

fn state(a: &Arc<App>) -> Out {
    let s = a.lock();
    let lg: Vec<Value> = s.leagues.iter().map(|l| json!({"queue": l.queue, "tier": l.tier, "rank": l.rank, "lp": l.lp, "wins": l.wins, "losses": l.losses})).collect();
    let c = &s.cfg;
    let id = if s.me.game_name.is_empty() { c.riot_id.clone() } else { format!("{}#{}", s.me.game_name, s.me.tag_line) };
    ok(&json!({
        "antigo": crate::lp::ANTIGO.load(Ordering::Relaxed), "liveId": s.live.as_ref().map_or(0, |l| l.id), "canRead": s.can_read, "ready": s.st.is_some(), "staticError": s.st_err,
        "version": s.st.as_ref().map_or("", |x| &x.version), "hasKey": !s.key.is_empty(), "keyEnd": tail(&s.key), "keyBad": s.key_bad, "error": s.err,
        "riotId": id, "platform": c.platform, "tiers": c.tiers, "collect": c.collect, "styles": c.styles, "notes": c.notes, "ui": c.ui, "model": s.model,
        "leagues": lg, "games": s.reports.len(), "syncDone": s.sync.0, "syncTotal": s.sync.1, "eloGames": s.ag.games(),
        "sel": s.sel, "client": c.client, "clientSt": s.client_st, "noLive": c.no_live,
        "noNotify": c.no_notify, "fresh": s.fresh, "nav": s.nav, "goal": c.goal.view(&mine(&s.reports, "", false), "")
    }))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ConfigReq {
    riot_id: Option<String>,
    platform: Option<String>,
    key: Option<String>,
    tiers: Option<Vec<String>>,
    collect: Option<bool>,
    styles: Option<ByRole>,
    no_live: Option<bool>,
    client: Option<bool>,
    no_notify: Option<bool>,
    forget_key: bool,
    ui: Option<BTreeMap<String, String>>,
}

fn good_key(k: &str) -> bool {
    k.strip_prefix("RGAPI-").is_some_and(|r| r.len() == 36 && r.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
}

fn config(a: &Arc<App>, q: &Req) -> Out {
    let Some(c) = read::<ConfigReq>(q) else { return bad(400, "pedido inválido") };
    // primeiro confere tudo, depois muda: um campo errado não deixa a metade salva
    let id = c.riot_id.map(|s| s.trim().to_string());
    if let Some(id) = id.as_ref().filter(|s| !s.is_empty()) {
        let (n, t, two) = cut(id, '#');
        if !two || n.trim().is_empty() || t.trim().is_empty() {
            return bad(400, "Escreva o Riot ID com a tag, por exemplo Krul#BR1.");
        }
    }
    let key = c.key.map(|s| s.trim().to_string());
    if key.as_ref().is_some_and(|k| !good_key(k)) {
        return bad(400, "Essa chave não parece completa. Ela começa com RGAPI- e tem 42 caracteres.");
    }
    if c.platform.as_ref().is_some_and(|p| region(p).is_none()) {
        return bad(400, "Servidor desconhecido.");
    }
    if let Some(t) = &c.tiers {
        if t.is_empty() {
            return bad(400, "Escolha pelo menos um elo.");
        }
        if t.iter().any(|t| !["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND"].contains(&t.as_str())) {
            return bad(400, "Elo desconhecido.");
        }
    }
    let enc = match key.as_ref().map(|k| os::protect(k)) {
        Some(None) => return bad(400, "O Windows não conseguiu proteger a chave, então ela não foi salva."),
        x => x.flatten(),
    };
    let mut s = a.lock();
    let mut again = false;
    fn put<T: PartialEq>(to: &mut T, v: Option<T>) -> bool {
        match v {
            Some(v) if v != *to => {
                *to = v;
                true
            }
            _ => false,
        }
    }
    if let (Some(k), Some(e)) = (key, enc) {
        (s.key, s.cfg.key_enc, again) = (k, e, true);
    }
    if c.forget_key {
        (s.key, s.cfg.key_enc, again) = (String::new(), String::new(), true);
    }
    if put(&mut s.cfg.riot_id, id) {
        (s.cfg.auto_id, again) = (false, true);
    }
    again |= put(&mut s.cfg.platform, c.platform);
    again |= put(&mut s.cfg.tiers, c.tiers);
    again |= put(&mut s.cfg.collect, c.collect);
    put(&mut s.cfg.no_live, c.no_live);
    put(&mut s.cfg.client, c.client);
    put(&mut s.cfg.no_notify, c.no_notify);
    put(&mut s.cfg.styles, c.styles);
    for (k, v) in c.ui.into_iter().flatten() {
        if k.len() < 20 && v.len() < 40 && (s.cfg.ui.len() < 20 || s.cfg.ui.contains_key(&k)) {
            s.cfg.ui.insert(k, v);
        }
    }
    if let Err(e) = a.save_config(&s) {
        return bad(500, &format!("Não consegui salvar os ajustes: {e}"));
    }
    drop(s);
    if again {
        a.restart();
    }
    done()
}

fn spells(a: &App, ver: &str) -> Option<Value> {
    let f = a.dir.join("ddragon").join(ver).join("feiticos.json");
    if let Some(v) = read_json::<Value>(&f) {
        return Some(v);
    }
    let v: Value = serde_json::from_slice(&fetch(&format!("{}/cdn/{ver}/data/pt_BR/summoner.json", dd_base())).ok()?).ok()?;
    let m: Map<String, Value> = v["data"].as_object()?.values().map(|x| (x["key"].as_str().unwrap_or("").to_string(), json!({"nome": x["name"], "txt": crate::lp::statics::plain_text(x["description"].as_str().unwrap_or(""))}))).collect();
    let v = Value::Object(m);
    let _ = write_atomic(&f, &serde_json::to_vec(&v).ok()?);
    Some(v)
}

/// skills le uma vez o arquivo do campeao e guarda.
fn skills(a: &App, alias: &str, ver: &str) -> Option<Value> {
    let f = a.dir.join("ddragon").join(ver).join(format!("{}.json", safe_name(alias)));
    if let Some(v) = read_json::<Value>(&f) {
        return Some(v);
    }
    let b = fetch(&format!("{}/cdn/{ver}/data/pt_BR/champion/{alias}.json", dd_base())).ok()?;
    let v: Value = serde_json::from_slice(&b).ok()?;
    let c = v["data"].as_object()?.values().next()?;
    let one = |x: &Value, k: &str, kind: &str| json!({"k": k, "nome": x["name"], "txt": crate::lp::statics::plain_text(x["description"].as_str().unwrap_or("")), "img": format!("{kind}/{}", x["image"]["full"].as_str().unwrap_or(""))});
    let mut l = vec![one(&c["passive"], "P", "passive")];
    l.extend(c["spells"].as_array()?.iter().zip(["Q", "W", "E", "R"]).map(|(x, k)| one(x, k, "spell")));
    let v = json!(l);
    let _ = write_atomic(&f, &serde_json::to_vec(&v).ok()?);
    Some(v)
}

/* ---------- imagens ---------- */

fn base(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or("")
}

/// img_url diz de onde vem cada ícone. Tudo do Data Dragon da Riot, menos rotas e elos,
/// que ele não oferece e vêm do CommunityDragon.
fn img_url(ver: &str, kind: &str, p: &str) -> Option<String> {
    let cd = || match crate::lp::statics::test_icons() {
        Some(t) => format!("{t}/cdragon/"),
        None => "https://raw.communitydragon.org/latest/plugins/rcp-fe-lol-static-assets/global/default/".into(),
    };
    let dd = dd_base();
    Some(match kind {
        "champion" | "item" | "spell" | "passive" => format!("{dd}/cdn/{ver}/img/{kind}/{}", base(p)),
        // a arte dele e a unica com o nome escrito de outro jeito
        "art" => format!("{dd}/cdn/img/champion/centered/{}", base(p).replace("Fiddlesticks", "FiddleSticks")),
        "rune" => format!("{dd}/cdn/img/{p}"),
        "pos" => format!("{}svg/position-{}", cd(), base(p)),
        "tier" => format!("{}images/ranked-mini-crests/{}", cd(), base(p)),
        _ => return None,
    })
}

/// image_file é onde o ícone fica guardado e de onde ele vem.
fn image_file(a: &App, ver: &str, kind: &str, p: &str) -> Option<(PathBuf, String)> {
    let clean = p.bytes().all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b)) && [".png", ".svg", ".jpg"].iter().any(|e| p.ends_with(e)) && !p.contains("..");
    let u = img_url(ver, kind, p).filter(|_| clean)?;
    // a arte quase nunca muda: não baixa de novo a cada patch
    let d = if kind == "art" { a.dir.join("arte") } else { a.dir.join("img").join(ver).join(kind) };
    Some((d.join(safe_name(p)), u))
}

fn load_image(a: &App, ver: &str, kind: &str, p: &str) -> Option<Vec<u8>> {
    let cached = |f: &Path| std::fs::read(f).ok().filter(|b| !b.is_empty());
    if kind == "thumb" {
        // a arte reduzida: a tela usa muitas ao mesmo tempo
        let f = a.dir.join("arte").join(format!("p-{}", safe_name(p)));
        return cached(&f).or_else(|| {
            let b = load_image(a, ver, "art", p)?;
            let Some(s) = smaller(&b, 480) else { return Some(b) };
            let _ = write_atomic(&f, &s);
            Some(s)
        });
    }
    let (f, u) = image_file(a, ver, kind, p)?;
    cached(&f).or_else(|| {
        let b = fetch(&u).ok()?;
        let _ = write_atomic(&f, &b);
        Some(b)
    })
}

fn image(a: &App, p: &str) -> Out {
    let (kind, p, _) = cut(p, '/');
    let ver = a.lock().st.as_ref().map(|s| s.version.clone());
    match ver.and_then(|v| load_image(a, &v, kind, p)) {
        Some(body) => Out { code: 200, mime: mime(p), body },
        None => plain(404, "não encontrado"),
    }
}

/// preload baixa os ícones do patch uma vez, para aparecerem na hora e sem internet, e
/// prepara o reconhecimento de print.
pub fn preload(a: &Arc<App>, st: &Static) {
    os::quiet_thread();
    let mark = a.dir.join("img").join(&st.version).join("completo");
    let ready = Vision::is_from(&a.vision_file(), &st.version);
    a.lock().can_read = ready;
    if ready && mark.exists() {
        return;
    }
    let mut jobs: Vec<(&str, String)> = Vec::new();
    jobs.extend(["top", "jungle", "middle", "bottom", "utility"].map(|r| ("pos", format!("{r}-light.svg"))));
    jobs.extend(["iron", "bronze", "silver", "gold", "platinum", "emerald", "diamond", "master", "grandmaster", "challenger"].map(|t| ("tier", format!("{t}.svg"))));
    jobs.extend(st.list().iter().map(|c| ("champion", format!("{}.png", c.alias))));
    for s in &st.runes {
        jobs.push(("rune", s.icon.clone()));
        jobs.extend(s.slots.iter().flatten().map(|r| ("rune", r.icon.clone())));
    }
    jobs.extend(["AdaptiveForce", "AttackSpeed", "CDRScaling", "MovementSpeed", "HealthPlus", "HealthScaling", "Tenacity"].map(|n| ("rune", format!("perk-images/StatMods/StatMods{n}Icon.png"))));
    jobs.extend(["Boost", "Exhaust", "Flash", "Haste", "Heal", "Smite", "Teleport", "Dot", "Barrier"].map(|n| ("spell", format!("Summoner{n}.png"))));
    jobs.extend(st.items.keys().filter(|id| **id < 10000 && st.keep_item(**id)).map(|id| ("item", format!("{id}.png"))));
    jobs.extend(st.list().iter().map(|c| ("art", format!("{}_0.jpg", c.alias))));
    // o que cada um deu: já tinha, baixou agora, não existe no servidor ou falhou
    #[derive(PartialEq, Clone, Copy)]
    enum Got {
        Had,
        New,
        Gone,
        Fail,
    }
    let got = par(jobs.len(), 6, |i| {
        os::quiet_thread();
        // na partida a internet e do jogo
        while crate::lp::ocupado() {
            std::thread::sleep(secs(5));
        }
        let Some((f, u)) = image_file(a, &st.version, jobs[i].0, &jobs[i].1) else { return Got::Gone };
        if std::fs::metadata(&f).is_ok_and(|m| m.len() > 0) {
            return Got::Had;
        }
        for t in 1..=3 {
            match fetch(&u) {
                Ok(b) if write_atomic(&f, &b).is_ok() => return Got::New,
                Err(e) if e.contains(" 403") || e.contains(" 404") => return Got::Gone,
                _ => std::thread::sleep(secs(t)),
            }
        }
        Got::Fail
    });
    let mark = || {
        if !got.contains(&Got::Fail) {
            let _ = write_atomic(&mark, b""); // da próxima vez não precisa conferir nada
        }
    };
    // com as artes de sempre, a leitura de print que já está pronta continua valendo
    if ready && !got.iter().zip(&jobs).any(|(g, j)| *g == Got::New && j.0 == "art") {
        return mark();
    }
    let (mut art, mut ic) = (BTreeMap::new(), BTreeMap::new());
    for (k, c) in &st.champs {
        let f = format!("{}_0.jpg", c.alias);
        if let Some(b) = load_image(a, &st.version, "art", &f) {
            art.insert(k.clone(), b);
            load_image(a, &st.version, "thumb", &f);
            ic.insert(k.clone(), load_image(a, &st.version, "champion", &format!("{}.png", c.alias)).unwrap_or_default());
        }
    }
    if !art.is_empty() {
        let b = Vision::new(&art, &ic).save(&st.version);
        let ok = write_atomic(&a.vision_file(), &b).is_ok();
        a.lock().can_read = ok;
        if ok {
            mark();
        }
    }
    // ícones de patches passados
    for e in std::fs::read_dir(a.dir.join("img")).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy() != st.version {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// nav pede para a janela abrir em um lugar. Vazio só traz ela para a frente.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn nav(s: &mut State, to: &str) {
    if !to.is_empty() {
        s.nav = to.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formato_da_chave() {
        assert!(good_key("RGAPI-11111111-1111-1111-1111-111111111111"));
        assert!(!good_key("RGAPI-1111") && !good_key("11111111-1111-1111-1111-111111111111") && !good_key("RGAPI-11111111-1111-1111-1111-11111111111z"));
    }

    #[test]
    fn pedidos_e_icones() {
        let d = crate::lp::app::tests::temp("pede");
        let a = App::new(&d);
        let (c, b) = pede(&a, "state", None);
        assert!(c == 200 && serde_json::from_slice::<Value>(&b).unwrap()["platform"] == "br1");
        assert_eq!(pede(&a, "matches?role=S&ranked=1", None).0, 200);
        assert_eq!(pede(&a, "config", Some(br#"{"key":"x"}"#.to_vec())).0, 400);
        assert_eq!(pede(&a, "nada", None).0, 404);
        assert!(imagem(&a, "/champion/..%2F..%2Fconfig.json").is_none() && imagem(&a, "/x/a.png").is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn endereco_com_acento() {
        assert_eq!(unesc("resumo%3ABR1_1+a%C3%A7%"), "resumo:BR1_1 aç%");
    }
}
