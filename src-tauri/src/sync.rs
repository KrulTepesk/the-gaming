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
    for t in q("SELECT id, title, artist FROM tracks WHERE cover IS NULL AND hidden=0 ORDER BY id DESC LIMIT 8") {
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
    for a in q("SELECT DISTINCT t.artist FROM tracks t WHERE t.artist<>'' AND t.hidden=0 AND NOT EXISTS(SELECT 1 FROM covers WHERE key='artista|'||t.artist) LIMIT 8") {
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
}
