//! Atualiza agenda, totais e capitulos novos. A trava do banco nunca fica presa durante a internet.
use crate::{api, db};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::{collections::BTreeMap, thread::sleep, time::Duration};

const DAY: i64 = 86400;

fn put(c: &Connection, item: i64, a: &api::Aired, now: i64, fresh: bool) {
    // `fresh` = item recem-adicionado: o que ja saiu antes nao vira aviso
    let _ = c.execute(
        "INSERT INTO schedule(item,season,num,at,notified) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(item,season,num) DO UPDATE SET at=?4",
        params![item, a.season, a.num, a.at, (fresh && a.at <= now) as i64],
    );
}

/// Devolve a lista de problemas (vazia = tudo certo). `only` limita a um item.
pub fn run(db: &Mutex<Connection>, only: Option<i64>) -> Vec<String> {
    let now = db::now();
    let (from, to) = (now - 8 * DAY, now + 14 * DAY);
    let mut errs: Vec<String> = vec![];
    let items = {
        let c = db.lock().unwrap();
        let _ = c.execute("DELETE FROM schedule WHERE at<?1", [now - 60 * DAY]);
        db::rows(&c, "SELECT i.id, i.kind, i.title, i.alt, i.source, i.source_id, i.md_id, i.latest,
              (SELECT COUNT(*) FROM schedule s WHERE s.item=i.id) AS nsch
            FROM items i WHERE i.source IS NOT NULL AND (i.id=?1 OR (?1 IS NULL AND i.status IN ('andamento','quero','pausado')))", &[&only])
            .unwrap_or_default()
    };
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let id = |v: &Value| v["id"].as_i64().unwrap_or(0);
    let mut fail = |e: String| if !errs.contains(&e) { errs.push(e) };

    // --- AniList: animes, filmes e totais dos mangas
    let al: Vec<&Value> = items.iter().filter(|i| i["source"] == "anilist").collect();
    let ids: Vec<i64> = al.iter().filter_map(|i| s(i, "source_id").parse().ok()).collect();
    if !ids.is_empty() {
        match api::anilist_sync(&ids, from, to) {
            Ok((media, air)) => {
                let c = db.lock().unwrap();
                for i in &al {
                    let sid = s(i, "source_id");
                    if let Some(m) = media.iter().find(|m| m["source_id"] == sid.as_str()) {
                        let _ = c.execute(
                            "UPDATE items SET total=COALESCE(?2,total), latest=COALESCE(?3,latest), mal_id=COALESCE(?4,mal_id), link=COALESCE(link,?5) WHERE id=?1",
                            params![id(i), m["total"].as_f64(), m["latest"].as_f64(), m["mal_id"].as_str(), m["link"].as_str()],
                        );
                    }
                    for a in air.iter().filter(|a| a.id == sid) {
                        put(&c, id(i), a, now, i["nsch"] == 0);
                    }
                }
            }
            Err(e) => fail(e),
        }
    }

    // --- TVmaze: series
    for i in items.iter().filter(|i| i["source"] == "tvmaze") {
        match api::tvmaze_eps(&s(i, "source_id")) {
            Ok(eps) => {
                let mut seas: BTreeMap<String, i64> = BTreeMap::new();
                let mut last: Option<&api::Aired> = None;
                for e in &eps {
                    let n = seas.entry(e.season.to_string()).or_default();
                    *n = (*n).max(e.num as i64);
                    if e.at <= now && last.is_none_or(|l| (e.season, e.num) > (l.season, l.num)) {
                        last = Some(e);
                    }
                }
                let c = db.lock().unwrap();
                let _ = c.execute(
                    "UPDATE items SET seasons=?2, latest_s=?3, latest=?4 WHERE id=?1",
                    params![id(i), json!(seas).to_string(), last.map(|l| l.season), last.map(|l| l.num)],
                );
                for e in eps.iter().filter(|e| e.at > from && e.at < to) {
                    put(&c, id(i), e, now, i["nsch"] == 0);
                }
            }
            Err(e) => fail(e),
        }
        sleep(Duration::from_millis(600)); // limite do site: 20 a cada 10 s
    }

    // --- MangaDex: capitulos
    let mut md_errs = 0;
    for i in al.iter().filter(|i| matches!(i["kind"].as_str(), Some("manga" | "manhua" | "manhwa"))) {
        if md_errs >= 2 {
            break; // fora do ar: nao insiste
        }
        let mut md = s(i, "md_id");
        if md.is_empty() {
            match api::md_find(&s(i, "title"), &s(i, "alt"), &s(i, "source_id")) {
                Ok(f) => md = f.unwrap_or_else(|| "-".into()),
                Err(e) => {
                    md_errs += 1;
                    fail(e);
                    continue;
                }
            }
            let _ = db.lock().unwrap().execute("UPDATE items SET md_id=?2 WHERE id=?1", params![id(i), md]);
            sleep(Duration::from_millis(400));
        }
        if md == "-" {
            continue;
        }
        match api::md_latest(&md) {
            Ok(Some(a)) => {
                let c = db.lock().unwrap();
                let old = i["latest"].as_f64();
                if old.is_none_or(|o| a.num > o) {
                    let _ = c.execute("UPDATE items SET latest=?2 WHERE id=?1", params![id(i), a.num]);
                    put(&c, id(i), &a, now, old.is_none());
                }
            }
            Ok(None) => {}
            Err(e) => {
                md_errs += 1;
                fail(e);
            }
        }
        sleep(Duration::from_millis(400));
    }
    if only.is_none() {
        let c = db.lock().unwrap();
        let _ = db::set_setting(&c, "sync_at", &now.to_string());
        let _ = db::set_setting(&c, "sync_err", &errs.join("\n"));
    }
    errs
}

/// Procura sozinho as imagens que faltam. So usa quando o nome bate; o resto fica para a pessoa escolher.
/// Devolve true se algo mudou.
pub fn images(db: &Mutex<Connection>) -> bool {
    let q = |sql: &str| db::rows(&db.lock().unwrap(), sql, &[]).unwrap_or_default();
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let best = |k: &str, n: &str, a: &str| api::images(k, n, a).map(|v| v.into_iter().find(|x| x["exact"] == true).map(|x| s(&x, "url")));
    let mut mudou = false;

    // capas da Steam gravadas pela 0.1.0, que em jogos novos nao abrem
    let old: Vec<i64> = q("SELECT source_id FROM items WHERE source='steam' AND img_try=0 AND (cover IS NULL OR cover LIKE '%/library_600x900.jpg') LIMIT 40")
        .iter().filter_map(|i| s(i, "source_id").parse().ok()).collect();
    for (id, url) in api::steam_covers(&old) {
        mudou |= db.lock().unwrap().execute("UPDATE items SET cover=?2, img_try=1 WHERE source='steam' AND source_id=?1", params![id.to_string(), url]).unwrap_or(0) > 0;
    }
    for i in q("SELECT id, kind, title FROM items WHERE cover IS NULL AND img_try=0 LIMIT 8") {
        let Ok(u) = best(&s(&i, "kind"), &s(&i, "title"), "") else { break };
        mudou |= u.is_some();
        let _ = db.lock().unwrap().execute("UPDATE items SET cover=COALESCE(cover,?2), img_try=1 WHERE id=?1", params![i["id"].as_i64(), u]);
        sleep(Duration::from_millis(700));
    }
    for t in q("SELECT id, title, artist FROM tracks WHERE cover IS NULL AND hidden=0 AND id IN (SELECT track FROM ouvidas) ORDER BY id DESC LIMIT 8") {
        let u = if s(&t, "artist").is_empty() { Ok(None) } else { best("musica", &s(&t, "title"), &s(&t, "artist")) };
        let Ok(u) = u else { break };
        let id = t["id"].as_i64().unwrap_or(0);
        let c = db.lock().unwrap();
        if let Some(u) = u {
            mudou |= db::set_image(&c, "musica", id, "", Some(&u)).is_ok();
        } else {
            let _ = c.execute("UPDATE tracks SET cover='-' WHERE id=?1 AND cover IS NULL", [id]);
        }
        drop(c);
        sleep(Duration::from_millis(400));
    }
    for a in q("SELECT DISTINCT t.artist FROM tracks t WHERE t.artist<>'' AND t.hidden=0 AND t.id IN (SELECT track FROM ouvidas) AND NOT EXISTS(SELECT 1 FROM covers WHERE key='artista|'||t.artist) LIMIT 8") {
        let n = s(&a, "artist");
        let Ok(u) = best("artista", &n, "") else { break };
        mudou |= u.is_some();
        // vazio = ja procurei e nao achei
        let _ = db.lock().unwrap().execute("INSERT OR IGNORE INTO covers(key,data) VALUES('artista|'||?1,?2)", params![n, u.unwrap_or_default()]);
        sleep(Duration::from_millis(400));
    }
    mudou
}

/// O que acabou de sair e ainda nao foi avisado. Marca como avisado.
pub fn due(c: &Connection, now: i64) -> Vec<Value> {
    let v = db::rows(c, "SELECT i.id, i.title, i.kind, s.season, s.num FROM schedule s JOIN items i ON i.id=s.item
        WHERE s.notified=0 AND s.at<=?1 AND s.at>?2 AND i.status='andamento'
          AND (i.kind='serie' AND (s.season>i.season OR (s.season=i.season AND s.num>i.progress)) OR i.kind<>'serie' AND s.num>i.progress)
        ORDER BY s.at", &[&now, &(now - 2 * DAY)]).unwrap_or_default();
    let _ = c.execute("UPDATE schedule SET notified=1 WHERE at<=?1", [now]);
    // o episodio que ja foi ao ar passa a ser o ultimo disponivel
    let _ = c.execute(
        "UPDATE items SET latest=(SELECT MAX(num) FROM schedule s WHERE s.item=items.id AND s.at<=?1)
         WHERE kind='anime' AND EXISTS(SELECT 1 FROM schedule s WHERE s.item=items.id AND s.at<=?1 AND s.num>COALESCE(items.latest,0))", [now]);
    v
}

pub fn toast_text(v: &[Value]) -> Option<(String, String)> {
    let line = |x: &Value| {
        let n = x["num"].as_f64().unwrap_or(0.0);
        match x["kind"].as_str().unwrap_or("") {
            "serie" => format!("T{} episódio {n}", x["season"]),
            "manga" | "manhua" | "manhwa" => format!("Capítulo {n}"),
            _ => format!("Episódio {n}"),
        }
    };
    match v {
        [] => None,
        [x] => Some((x["title"].as_str()?.into(), format!("{} saiu", line(x)))),
        _ => Some((
            format!("Saíram {} novidades", v.len()),
            v.iter().take(4).map(|x| format!("{}: {}", x["title"].as_str().unwrap_or(""), line(x).to_lowercase())).collect::<Vec<_>>().join("\n"),
        )),
    }
}

fn mal_chave(r: &api::MalRow) -> String {
    format!("{}{}", if r.manga { "m" } else { "a" }, r.id)
}

/// Como a lista do MyAnimeList estava, para saber depois o que mudou nela.
pub fn mal_foto(rows: &[api::MalRow]) -> String {
    let m: serde_json::Map<String, Value> = rows.iter().map(|r| (mal_chave(r), json!([r.progress, r.status]))).collect();
    Value::Object(m).to_string()
}

/// Traz so o que mudou na lista desde a ultima vez: obras novas e progresso que andou la.
/// O que a pessoa tirou da estante nao volta, e nada aqui anda para tras.
pub fn mal_novidades(db: &Mutex<Connection>) -> Result<(usize, usize), String> {
    let (user, foto) = {
        let c = db.lock().unwrap();
        let _ = db::set_setting(&c, "mal_quando", &db::now().to_string());
        (db::setting(&c, "mal_user").unwrap_or_default(), db::setting(&c, "mal_lista").and_then(|x| serde_json::from_str::<Value>(&x).ok()).unwrap_or(json!({})))
    };
    let rows = api::mal_user(&user)?;
    let (novas, velhas): (Vec<_>, Vec<_>) = rows.iter().cloned().partition(|r| foto.get(mal_chave(r)).is_none());
    let l = if novas.is_empty() { vec![] } else { api::mal_items(&novas)? };
    let mut c = db.lock().unwrap();
    let n = db::import_list(&mut c, &l)?;
    let m = mal_andou(&c, &velhas, &foto);
    db::set_setting(&c, "mal_lista", &mal_foto(&rows)).map_err(|e| e.to_string())?;
    Ok((n, m))
}

fn mal_andou(c: &Connection, rows: &[api::MalRow], foto: &Value) -> usize {
    let mut n = 0;
    for r in rows {
        let f = &foto[mal_chave(r).as_str()];
        let (p, st) = (f[0].as_f64().unwrap_or(0.0), f[1].as_i64().unwrap_or(0));
        if r.progress <= p && r.status == st {
            continue;
        }
        let k = if r.manga { "kind IN ('manga','manhua','manhwa')" } else { "kind IN ('anime','filme')" };
        let Some(i) = db::rows(c, &format!("SELECT id, season, progress, status FROM items WHERE mal_id=?1 AND {k}"), &[&r.id.to_string()]).ok().and_then(|v| v.into_iter().next()) else { continue };
        let (tem, era) = (i["progress"].as_f64().unwrap_or(0.0), i["status"].as_str().unwrap_or(""));
        let vai = tem.max(r.progress);
        let novo = if r.status != st || r.progress > tem { api::mal_status(r.status) } else { era };
        if vai == tem && novo == era {
            continue;
        }
        n += db::bump(c, i["id"].as_i64().unwrap_or(0), i["season"].as_i64().unwrap_or(1), vai, vai - tem, novo).is_ok() as usize;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avisos() {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        let a = db::save_item(&c, &json!({"kind":"anime","title":"A","status":"andamento","progress":4})).unwrap();
        let b = db::save_item(&c, &json!({"kind":"serie","title":"B","status":"andamento","season":2,"progress":1})).unwrap();
        let ai = |season, num, at| api::Aired { id: String::new(), season, num, at };
        let now = 1_000_000;
        put(&c, a, &ai(1, 4.0, now - 50), now, false); // ja viu
        put(&c, a, &ai(1, 5.0, now + 100), now, true);
        put(&c, b, &ai(2, 2.0, now - 5), now, false);
        put(&c, b, &ai(1, 9.0, now - 5), now, false); // temporada antiga
        let v = due(&c, now);
        assert_eq!(v.len(), 1);
        assert_eq!(toast_text(&v).unwrap(), ("B".into(), "T2 episódio 2 saiu".into()));
        assert!(due(&c, now).is_empty(), "nao repete");
        let v = due(&c, now + 100);
        assert_eq!(toast_text(&v).unwrap().1, "Episódio 5 saiu");
        let l: f64 = c.query_row("SELECT latest FROM items WHERE id=?1", [a], |r| r.get(0)).unwrap();
        assert_eq!(l, 5.0);
    }
    #[test]
    fn lista_do_mal_anda() {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        for (k, id, p) in [("anime", "7", 3.0), ("manhua", "7", 100.0), ("anime", "8", 9.0)] {
            db::save_item(&c, &json!({"kind":k,"title":format!("{k}{id}"),"mal_id":id,"progress":p,"status":"andamento","source":"mal","source_id":format!("{k}{id}")})).unwrap();
        }
        let r = |manga, id, progress, status| api::MalRow { manga, id, progress, status, ..Default::default() };
        let foto: Value = serde_json::from_str(&mal_foto(&[r(false, 7, 3.0, 1), r(true, 7, 100.0, 1), r(false, 8, 5.0, 1), r(false, 9, 1.0, 1)])).unwrap();
        // o anime 7 terminou la; o manhua nao mudou; o 8 andou la, mas aqui ja esta na frente; o 9 foi tirado da estante
        let n = mal_andou(&c, &[r(false, 7, 12.0, 2), r(true, 7, 100.0, 1), r(false, 8, 6.0, 1), r(false, 9, 4.0, 1)], &foto);
        assert_eq!(n, 1);
        let v: Vec<(f64, String)> = db::rows(&c, "SELECT progress, status FROM items ORDER BY id", &[]).unwrap().iter().map(|x| (x["progress"].as_f64().unwrap(), x["status"].as_str().unwrap().into())).collect();
        assert_eq!(v, [(12.0, "completo".into()), (100.0, "andamento".into()), (9.0, "andamento".into())]);
        assert_eq!(c.query_row("SELECT SUM(amount) FROM events", [], |r| r.get::<_, f64>(0)).unwrap(), 9.0);
    }
}
