//! Continuacoes do que a pessoa terminou e os animes de cada temporada, pelo AniList.
use crate::{api, db};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Data de estreia: (segundos ou nulo, 0 = nao se sabe, 1 = so o ano, 2 = ano e mes, 3 = dia certo).
fn estreia(m: &Value) -> (Option<i64>, i64) {
    if let Some(t) = m["nextAiringEpisode"]["airingAt"].as_i64().filter(|_| m["nextAiringEpisode"]["episode"] == 1) {
        return (Some(t), 3);
    }
    let d = &m["startDate"];
    let (Some(a), me, di) = (d["year"].as_i64(), d["month"].as_i64(), d["day"].as_i64()) else { return (None, 0) };
    // meio-dia, para o fuso nao mudar o dia
    let t = api::iso(&format!("{a:04}-{:02}-{:02}T12:00:00Z", me.unwrap_or(1), di.filter(|_| me.is_some()).unwrap_or(1)));
    (t, if me.is_none() { 1 } else if di.is_none() { 2 } else { 3 })
}

/// Continuacoes de um lote: (obra da estante no AniList, continuacao).
fn busca(ids: &[i64]) -> Result<Vec<(String, Value)>, String> {
    let q = format!("query($i:[Int]){{Page(perPage:25){{media(id_in:$i){{id relations{{edges{{relationType(version:2) node{{isAdult startDate{{year month day}} {}}}}}}}}}}}}}", api::MEDIA);
    let d = api::anilist(&q, json!({"i": ids}))?;
    let mut v = vec![];
    for m in d["Page"]["media"].as_array().unwrap_or(&vec![]) {
        for e in m["relations"]["edges"].as_array().unwrap_or(&vec![]) {
            let n = &e["node"];
            if e["relationType"] == "SEQUEL" && n["type"] == "ANIME" && n["isAdult"] != true && n["status"] != "CANCELLED" && n["format"] != "MUSIC" {
                v.push((m["id"].to_string(), n.clone()));
            }
        }
    }
    Ok(v)
}

/// Uma vez por dia olha tudo; no meio do dia, so o que a pessoa acabou de terminar.
pub fn continuacoes(m: &Mutex<Connection>) -> Result<(), String> {
    let (todos, ids, primeira) = {
        let c = m.lock().unwrap();
        let l = db::rows(&c, "SELECT id, source_id FROM items WHERE source='anilist' AND kind IN ('anime','filme') AND status='completo'", &[]).unwrap_or_default();
        let t: HashMap<String, i64> = l.iter().filter_map(|x| Some((x["source_id"].as_str()?.to_string(), x["id"].as_i64()?))).collect();
        let at = db::setting(&c, "continua_at").and_then(|x| x.parse::<i64>().ok());
        let ja: HashSet<String> = db::setting(&c, "continua_ids").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
        let dia = at.unwrap_or(0) < db::now() - 86400;
        let ids: Vec<i64> = t.keys().filter(|k| dia || !ja.contains(*k)).filter_map(|k| k.parse().ok()).collect();
        (t, ids, at.is_none())
    };
    if ids.is_empty() {
        return Ok(());
    }
    let mut achei = vec![];
    for (n, l) in ids.chunks(25).enumerate() {
        if n > 0 {
            std::thread::sleep(std::time::Duration::from_millis(if cfg!(debug_assertions) { 10 } else { 2500 }));
        }
        achei.extend(busca(l)?);
    }
    let mut c = m.lock().unwrap();
    let t = c.transaction().map_err(|e| e.to_string())?;
    for (de, n) in &achei {
        let Some(item) = todos.get(de) else { continue };
        let (quando, dia) = estreia(n);
        let (id, est) = (n["id"].to_string(), n["status"].as_str().unwrap_or("").to_string());
        let antes: Option<(String, i64)> = t.query_row("SELECT estado, dia FROM continua WHERE id=?1", [&id], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        // avisa quando aparece, quando ganha data e quando estreia
        let avisar = match &antes {
            None => !primeira,
            Some((e, d)) => (*e != est && est == "RELEASING") || (est == "NOT_YET_RELEASED" && dia > *d && dia >= 2),
        };
        // a obra pode ter saido da estante enquanto buscava
        let _ = t.execute("INSERT INTO continua(id,de,dados,estado,quando,dia,avisar) SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE EXISTS(SELECT 1 FROM items WHERE id=?2)
            ON CONFLICT(id) DO UPDATE SET de=?2, dados=?3, estado=?4, quando=?5, dia=?6, avisar=MAX(avisar,?7)", params![id, item, api::from_media(n).to_string(), est, quando, dia, avisar as i64]);
    }
    let ja: Vec<&String> = todos.keys().collect();
    db::set_setting(&t, "continua_ids", &json!(ja).to_string()).map_err(|e| e.to_string())?;
    if ids.len() >= todos.len() {
        db::set_setting(&t, "continua_at", &db::now().to_string()).map_err(|e| e.to_string())?;
    }
    t.commit().map_err(|e| e.to_string())
}

/// Temporadas novas das series que a pessoa terminou, pelo TVmaze. Olha cada uma no maximo uma vez por dia.
pub fn series(m: &Mutex<Connection>) -> Result<(), String> {
    let l = {
        let c = m.lock().unwrap();
        db::rows(&c, "SELECT id, title, source_id, season, cover, kind, (SELECT v FROM settings WHERE k='serie_vi|'||items.id) AS vi FROM items WHERE source='tvmaze' AND status='completo'", &[]).unwrap_or_default()
    };
    let hoje = db::now();
    for i in l {
        let vi: Option<i64> = i["vi"].as_str().and_then(|x| x.parse().ok());
        if vi.is_some_and(|v| v > hoje - 86_400) {
            continue;
        }
        let (item, sid, s) = (i["id"].as_i64().unwrap_or(0), i["source_id"].as_str().unwrap_or(""), i["season"].as_i64().unwrap_or(1));
        let ts = api::tvmaze_seasons(sid)?;
        let mut c = m.lock().unwrap();
        let t = c.transaction().map_err(|e| e.to_string())?;
        if let Some((n, quando, fim)) = ts.into_iter().find(|x| x.0 > s) {
            let est = match quando { Some(q) if q <= hoje => if fim.is_some_and(|f| f < hoje) { "FINISHED" } else { "RELEASING" }, _ => "NOT_YET_RELEASED" };
            let id = format!("tv{sid}-{n}");
            let antes: Option<(String, i64)> = t.query_row("SELECT estado, dia FROM continua WHERE id=?1", [&id], |r| Ok((r.get(0)?, r.get(1)?))).ok();
            let dia = if quando.is_some() { 3 } else { 0 };
            let avisar = match &antes {
                None => vi.is_some(), // na primeira olhada, so entra na lista
                Some((e, d)) => (e != est && est == "RELEASING") || (est == "NOT_YET_RELEASED" && dia > *d),
            };
            let dados = json!({"title": i["title"], "kind": "serie", "cover": i["cover"], "source": "tvmaze", "source_id": id, "volta": item, "temp": n}).to_string();
            let _ = t.execute("INSERT INTO continua(id,de,dados,estado,quando,dia,avisar) SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE EXISTS(SELECT 1 FROM items WHERE id=?2)
                ON CONFLICT(id) DO UPDATE SET de=?2, dados=?3, estado=?4, quando=?5, dia=?6, avisar=MAX(avisar,?7)", params![id, item, dados, est, quando, dia, avisar as i64]);
        }
        db::set_setting(&t, &format!("serie_vi|{item}"), &hoje.to_string()).map_err(|e| e.to_string())?;
        t.commit().map_err(|e| e.to_string())?;
        drop(c);
        std::thread::sleep(std::time::Duration::from_millis(if cfg!(debug_assertions) { 10 } else { 600 }));
    }
    Ok(())
}

/// Volta a serie para a estante na temporada nova.
pub fn volta(c: &Connection, id: &str) -> Result<i64, String> {
    let x = uma(c, id).ok_or("Essa temporada não está mais na lista.")?;
    let (item, n) = (x["volta"].as_i64().ok_or("Isso só vale para séries.")?, x["temp"].as_i64().unwrap_or(1));
    let st = if x["estado"] == "NOT_YET_RELEASED" { "quero" } else { "andamento" };
    db::save_item(c, &json!({"id": item, "season": n, "progress": 0, "status": st}))
}

const Q: &str = "SELECT k.id, k.dados, k.estado, k.quando, k.dia, i.title AS de FROM continua k JOIN items i ON i.id=k.de
    WHERE k.ignora=0 AND i.status='completo' AND (k.id NOT LIKE 'tv%' OR CAST(substr(k.id, instr(k.id,'-')+1) AS INTEGER)>i.season) AND NOT EXISTS(SELECT 1 FROM items x WHERE x.source='anilist' AND x.source_id=k.id)";

fn abre(l: Vec<Value>) -> Vec<Value> {
    l.into_iter().filter_map(|x| {
        let mut d: Value = serde_json::from_str(x["dados"].as_str()?).ok()?;
        for k in ["estado", "quando", "dia", "de"] {
            d[k] = x[k].clone();
        }
        Some(d)
    }).collect()
}

/// As que ainda nao estao na estante: primeiro o que vai estrear ou esta saindo.
pub fn lista(c: &Connection) -> Vec<Value> {
    abre(db::rows(c, &format!("{Q} ORDER BY CASE k.estado WHEN 'RELEASING' THEN 0 WHEN 'NOT_YET_RELEASED' THEN 1 ELSE 2 END, k.quando IS NULL, CASE WHEN k.estado='FINISHED' THEN -k.quando ELSE k.quando END LIMIT 60"), &[]).unwrap_or_default())
}

pub fn uma(c: &Connection, id: &str) -> Option<Value> {
    abre(db::rows(c, "SELECT id, dados, estado, quando, dia, '' AS de FROM continua WHERE id=?1", &[&id]).ok()?).pop()
}

fn data(t: i64, dia: i64, c: &Connection) -> String {
    let s: String = c.query_row("SELECT strftime('%d %m %Y', ?1, 'unixepoch', 'localtime')", [t], |r| r.get(0)).unwrap_or_default();
    let p: Vec<usize> = s.split(' ').filter_map(|x| x.parse().ok()).collect();
    let [d, m, a] = p[..] else { return String::new() };
    let mes = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"][m.clamp(1, 12) - 1];
    match dia { 3 => format!("{d} de {mes} de {a}"), 2 => format!("{mes} de {a}"), _ => a.to_string() }
}

/// O que falta avisar: (codigo no AniList, titulo, texto).
pub fn avisos(c: &Connection) -> Vec<(String, String, String)> {
    let l = abre(db::rows(c, &format!("{Q} AND k.avisar=1 ORDER BY k.quando DESC"), &[]).unwrap_or_default());
    let _ = c.execute("UPDATE continua SET avisar=0 WHERE avisar=1", []);
    l.iter().map(|x| {
        let (de, q, dia) = (x["de"].as_str().unwrap_or(""), x["quando"].as_i64(), x["dia"].as_i64().unwrap_or(0));
        if let Some(n) = x["temp"].as_i64() {
            let t = match (x["estado"].as_str(), q) {
                (Some("RELEASING"), _) => format!("A temporada {n} já está saindo."),
                (Some("NOT_YET_RELEASED"), Some(q)) => format!("A temporada {n} estreia em {}.", data(q, dia, c)),
                (Some("NOT_YET_RELEASED"), _) => format!("A temporada {n} foi anunciada, ainda sem data."),
                _ => format!("A temporada {n} já saiu."),
            };
            return (x["source_id"].as_str().unwrap_or("").to_string(), de.to_string(), t);
        }
        let t = match (x["estado"].as_str(), q) {
            (Some("RELEASING"), _) => format!("Continuação de {de}: já está saindo."),
            (Some("NOT_YET_RELEASED"), Some(q)) if dia >= 1 => format!("Continuação de {de}: estreia em {}.", data(q, dia, c)),
            (Some("NOT_YET_RELEASED"), _) => format!("Continuação de {de} anunciada, ainda sem data."),
            _ => format!("É a continuação de {de}, e já saiu."),
        };
        (x["source_id"].as_str().unwrap_or("").to_string(), x["title"].as_str().unwrap_or("").to_string(), t)
    }).collect()
}

/// Animes de uma temporada (WINTER, SPRING, SUMMER ou FALL). Guarda por 6 horas.
pub fn temporada(ano: i64, est: &str) -> Result<Value, String> {
    static G: Mutex<Vec<(String, i64, Value)>> = Mutex::new(vec![]);
    if !["WINTER", "SPRING", "SUMMER", "FALL"].contains(&est) || !(1960..2100).contains(&ano) {
        return Err("Temporada desconhecida.".into());
    }
    let k = format!("{ano}{est}");
    if let Some(x) = G.lock().unwrap().iter().find(|x| x.0 == k && x.1 > db::now() - 21_600) {
        return Ok(x.2.clone());
    }
    let q = format!("query($p:Int,$a:Int,$e:MediaSeason){{Page(page:$p,perPage:50){{pageInfo{{hasNextPage}} media(season:$e,seasonYear:$a,type:ANIME,isAdult:false,format_in:[TV,TV_SHORT,ONA,MOVIE,OVA],sort:POPULARITY_DESC){{averageScore startDate{{year month day}} relations{{edges{{relationType(version:2) node{{id}}}}}} {}}}}}}}", api::MEDIA);
    let mut v = vec![];
    for p in 1..=3 {
        let d = api::anilist(&q, json!({"p": p, "a": ano, "e": est}))?;
        for m in d["Page"]["media"].as_array().unwrap_or(&vec![]) {
            let mut x = api::from_media(m);
            let (quando, dia) = estreia(m);
            x["formato"] = m["format"].clone();
            x["nota"] = m["averageScore"].clone();
            x["estado"] = m["status"].clone();
            x["quando"] = json!(quando);
            x["dia"] = json!(dia);
            x["prox"] = json!({"num": m["nextAiringEpisode"]["episode"], "at": m["nextAiringEpisode"]["airingAt"]});
            x["antes"] = json!(m["relations"]["edges"].as_array().unwrap_or(&vec![]).iter().filter(|e| e["relationType"] == "PREQUEL").map(|e| e["node"]["id"].to_string()).collect::<Vec<_>>());
            v.push(x);
        }
        if d["Page"]["pageInfo"]["hasNextPage"] != true {
            break;
        }
    }
    let r = json!(v);
    let mut g = G.lock().unwrap();
    g.retain(|x| x.0 != k);
    g.push((k, db::now(), r.clone()));
    Ok(r)
}

/// So confere se o TVmaze ainda responde do mesmo jeito (roda com internet, no teste do Windows).
#[cfg(test)]
#[test]
#[ignore]
fn rede_series() {
    // Severance
    let t = api::tvmaze_seasons("44933");
    println!("temporadas: {t:?}");
    assert!(t.is_ok_and(|v| v.len() >= 2 && v[0].1.is_some()));
}

#[cfg(test)]
#[test]
fn temporada_nova_de_serie() {
    let c = Connection::open_in_memory().unwrap();
    db::init(&c).unwrap();
    let id = db::save_item(&c, &json!({"kind": "serie", "title": "Ruptura", "source": "tvmaze", "source_id": "7", "status": "completo", "season": 2, "progress": 10})).unwrap();
    let d = json!({"kind": "serie", "title": "Ruptura", "source": "tvmaze", "source_id": "tv7-3", "volta": id, "temp": 3}).to_string();
    c.execute("INSERT INTO continua(id,de,dados,estado,quando,dia,avisar) VALUES('tv7-3',?1,?2,'NOT_YET_RELEASED',?3,3,1),('tv7-2',?1,?2,'FINISHED',5,3,1)", params![id, d, api::iso("2027-04-05T12:00:00Z")]).unwrap();
    assert_eq!(lista(&c).len(), 1, "a que ela ja viu nao aparece");
    assert_eq!(avisos(&c), vec![("tv7-3".to_string(), "Ruptura".to_string(), "A temporada 3 estreia em 5 de abril de 2027.".to_string())]);
    volta(&c, "tv7-3").unwrap();
    assert_eq!(db::rows(&c, "SELECT season, progress, status FROM items", &[]).unwrap()[0], json!({"season": 3, "progress": 0.0, "status": "quero"}));
    assert!(lista(&c).is_empty());
}

/// So confere se o AniList ainda aceita as duas perguntas (roda com internet, no teste do Windows).
#[cfg(test)]
#[test]
#[ignore]
fn rede_temporada() {
    let t = temporada(2025, "SPRING");
    println!("temporada: {:?}", t.as_ref().map(|v| (v.as_array().unwrap().len(), v[0]["title"].clone(), v[0]["antes"].clone())));
    // Jujutsu Kaisen, Frieren e Spy x Family
    let c = busca(&[113415, 154587, 140960]);
    println!("continuacoes: {:?}", c.as_ref().map(|v| v.iter().map(|x| format!("{} -> {} {} {:?}", x.0, x.1["title"]["romaji"], x.1["status"], estreia(&x.1))).collect::<Vec<_>>()));
    assert!(t.is_ok() && c.is_ok_and(|v| !v.is_empty()));
}

#[cfg(test)]
#[test]
fn datas_e_avisos() {
    let c = Connection::open_in_memory().unwrap();
    db::init(&c).unwrap();
    assert_eq!(estreia(&json!({"startDate": {"year": 2027, "month": 4, "day": null}})).1, 2);
    assert_eq!(estreia(&json!({"startDate": {"year": null}})), (None, 0));
    let (t, d) = estreia(&json!({"startDate": {"year": 2027, "month": 4, "day": 5}}));
    assert_eq!(data(t.unwrap(), d, &c), "5 de abril de 2027");
    let id = db::save_item(&c, &json!({"kind": "anime", "title": "Um", "source": "anilist", "source_id": "1", "status": "completo"})).unwrap();
    let dados = |i: i64, t: &str| json!({"kind": "anime", "title": t, "source": "anilist", "source_id": i.to_string()}).to_string();
    c.execute("INSERT INTO continua(id,de,dados,estado,quando,dia,avisar) VALUES('2',?1,?2,'NOT_YET_RELEASED',?3,2,1),('3',?1,?4,'FINISHED',5,3,0)", params![id, dados(2, "Dois"), t, dados(3, "Tres")]).unwrap();
    assert_eq!(avisos(&c), vec![("2".to_string(), "Dois".to_string(), "Continuação de Um: estreia em abril de 2027.".to_string())]);
    assert!(avisos(&c).is_empty(), "avisa uma vez so");
    assert_eq!(lista(&c).iter().map(|x| x["title"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["Dois", "Tres"]);
    db::save_item(&c, &json!({"kind": "anime", "title": "Dois", "source": "anilist", "source_id": "2", "status": "quero"})).unwrap();
    assert_eq!(lista(&c).len(), 1, "o que ja esta na estante sai");
}
