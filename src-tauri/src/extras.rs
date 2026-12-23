//! Filmes de cinema, horas da Steam, jogos de graca, promocoes e recomendacoes.
use crate::{api, db};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

/// Filmes de cinema (base publica do Stremio, com os numeros do IMDb).
pub fn movies(q: &str) -> Result<Vec<Value>, String> {
    let u = api::base("TG_CINEMETA", "https://v3-cinemeta.strem.io");
    let q: String = q.chars().map(|c| if c == '/' || c == '?' || c == '#' || c == '%' { ' ' } else { c }).collect();
    let mut url = String::new();
    for b in q.trim().bytes() {
        if b.is_ascii_alphanumeric() { url.push(b as char) } else { url.push_str(&format!("%{b:02X}")) }
    }
    let r = api::done("a base de filmes", api::agent().get(&format!("{u}/catalog/movie/top/search={url}.json")).call())?;
    Ok(r["metas"].as_array().cloned().unwrap_or_default().iter().take(12).map(|m| json!({
        "kind": "filme", "title": m["name"], "alt": m["releaseInfo"], "cover": m["poster"].as_str().map(|p| p.replace("/poster/small/", "/poster/medium/")),
        "source": "imdb", "source_id": m["id"], "info": m["id"].as_str().map(|i| format!("https://www.imdb.com/title/{i}/")),
    })).collect())
}

/// Genero e duracao de um filme, buscados quando ele entra na estante.
pub fn movie_info(id: &str) -> Option<(Value, Option<i64>)> {
    let u = api::base("TG_CINEMETA", "https://v3-cinemeta.strem.io");
    let r = api::done("a base de filmes", api::agent().get(&format!("{u}/meta/movie/{id}.json")).call()).ok()?;
    let m = &r["meta"];
    Some((m["genres"].clone(), m["runtime"].as_str().and_then(|t| t.split(' ').next()?.parse().ok())))
}

/// Minutos jogados de cada jogo, do arquivo que a Steam guarda no PC: "apps" { "570" { "Playtime" "123" } }
pub fn steam_minutes(t: &str) -> HashMap<String, f64> {
    let mut out: HashMap<String, f64> = HashMap::new();
    let (mut path, mut last): (Vec<String>, String) = (vec![], String::new());
    for l in t.lines() {
        let l = l.trim();
        if l == "{" {
            path.push(std::mem::take(&mut last).to_lowercase());
        } else if l == "}" {
            path.pop();
        } else {
            let p: Vec<&str> = l.split('"').collect();
            last = p.get(1).unwrap_or(&"").to_string();
            if let (true, Some(v), [.., apps, id]) = (last.eq_ignore_ascii_case("Playtime"), p.get(3).and_then(|v| v.parse::<f64>().ok()), &path[..]) {
                if apps == "apps" {
                    let e = out.entry(id.clone()).or_default();
                    *e = e.max(v);
                }
            }
        }
    }
    out
}

/// Traz as horas que a pessoa ja tinha na Steam, sem contar duas vezes o que o app mediu.
pub fn steam_hours(c: &Connection, dir: &Path) -> usize {
    let mut m: HashMap<String, f64> = HashMap::new();
    for u in std::fs::read_dir(dir.join("userdata")).into_iter().flatten().flatten() {
        if let Ok(b) = std::fs::read(u.path().join("config").join("localconfig.vdf")) {
            for (k, v) in steam_minutes(&String::from_utf8_lossy(&b)) {
                let e = m.entry(k).or_default();
                *e = e.max(v);
            }
        }
    }
    let mut n = 0;
    for i in db::rows(c, "SELECT id, source_id, (SELECT COALESCE(SUM(seconds),0) FROM sessions s WHERE s.item=items.id) AS s FROM items WHERE source='steam'", &[]).unwrap_or_default() {
        if let Some(min) = m.get(i["source_id"].as_str().unwrap_or("")) {
            let base = (min * 60.0 - i["s"].as_f64().unwrap_or(0.0)).max(0.0);
            n += c.execute("UPDATE items SET base=?2 WHERE id=?1 AND ABS(base-?2)>59", params![i["id"].as_i64(), base]).unwrap_or(0);
        }
    }
    n
}

pub fn parse_epic(r: &Value, now: i64) -> Vec<Value> {
    let mut v = vec![];
    for e in r["data"]["Catalog"]["searchStore"]["elements"].as_array().unwrap_or(&vec![]) {
        for g in e["promotions"]["promotionalOffers"].as_array().unwrap_or(&vec![]) {
            for o in g["promotionalOffers"].as_array().unwrap_or(&vec![]) {
                let t = |k: &str| o[k].as_str().and_then(api::iso);
                let (Some(de), Some(ate)) = (t("startDate"), t("endDate")) else { continue };
                if o["discountSetting"]["discountPercentage"].as_i64() != Some(0) || now < de || now >= ate {
                    continue;
                }
                let slug = [&e["catalogNs"]["mappings"][0]["pageSlug"], &e["offerMappings"][0]["pageSlug"], &e["productSlug"]]
                    .iter().filter_map(|s| s.as_str()).find(|s| !s.is_empty() && *s != "[]").map(|s| s.trim_end_matches("/home").to_string());
                let img = e["keyImages"].as_array().and_then(|k| ["OfferImageTall", "DieselGameBoxTall", "Thumbnail", "OfferImageWide"].iter().find_map(|t| k.iter().find(|i| i["type"] == *t)))
                    .and_then(|i| i["url"].as_str()).map(|u| u.replace(' ', "%20"));
                v.push(json!({"key": format!("epic|{}|{de}", e["id"].as_str().unwrap_or("")), "tipo": "gratis", "title": e["title"], "texto": "De graça na Epic Games", "fim": ate, "img": img,
                    "url": slug.map(|s| format!("https://store.epicgames.com/pt-BR/p/{s}")).unwrap_or("https://store.epicgames.com/pt-BR/free-games".into())}));
            }
        }
    }
    v
}

fn put(c: &Connection, o: &Value) {
    let s = |k: &str| o[k].as_str();
    let _ = c.execute("INSERT INTO ofertas(key,tipo,title,texto,url,img,fim) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(key) DO UPDATE SET texto=?4,url=?5,img=?6,fim=?7,ativa=1",
        params![s("key"), s("tipo"), s("title"), s("texto"), s("url"), s("img"), o["fim"].as_i64()]);
}

/// Atualiza jogos de graca e promocoes do que esta na fila.
pub fn offers(m: &Mutex<Connection>) {
    let u = api::base("TG_EPIC", "https://store-site-backend-static.ak.epicgames.com");
    if let Ok(r) = api::done("Epic Games", api::agent().get(&format!("{u}/freeGamesPromotions?locale=pt-BR&country=BR&allowCountries=BR")).call()) {
        let l = parse_epic(&r, db::now());
        let c = m.lock().unwrap();
        let _ = c.execute("UPDATE ofertas SET ativa=0 WHERE tipo='gratis'", []);
        l.iter().for_each(|o| put(&c, o));
    }
    // so o que esta na fila: quem ja joga nao precisa saber da promocao
    let jogos = db::rows(&m.lock().unwrap(), "SELECT source_id, title, cover FROM items WHERE source='steam' AND status='quero' LIMIT 100", &[]).unwrap_or_default();
    let ids: Vec<&str> = jogos.iter().filter_map(|j| j["source_id"].as_str()).collect();
    let r = if ids.is_empty() { Ok(json!({})) } else {
        let u = api::base("TG_STEAM", "https://store.steampowered.com");
        api::done("Steam", api::agent().get(&format!("{u}/api/appdetails")).query("appids", &ids.join(",")).query("filters", "price_overview").query("cc", "br").call())
    };
    if let Ok(r) = r {
        let c = m.lock().unwrap();
        let _ = c.execute("UPDATE ofertas SET ativa=0 WHERE tipo='promo'", []);
        for j in &jogos {
            let id = j["source_id"].as_str().unwrap_or("");
            let p = &r[id]["data"]["price_overview"];
            let d = p["discount_percent"].as_i64().unwrap_or(0);
            if d > 0 {
                put(&c, &json!({"key": format!("steam|{id}|{}", p["final"]), "tipo": "promo", "title": j["title"], "img": j["cover"], "url": format!("https://store.steampowered.com/app/{id}"),
                    "texto": format!("{d}% de desconto na Steam, {}", p["final_formatted"].as_str().unwrap_or(""))}));
            }
        }
    }
    let _ = m.lock().unwrap().execute("DELETE FROM ofertas WHERE ativa=0 AND COALESCE(fim,0)<?1 AND avisado=1 AND tipo='gratis'", [db::now() - 30 * 86400]);
}

/// Ofertas ainda nao avisadas.
pub fn offers_due(c: &Connection) -> Vec<Value> {
    let v = db::rows(c, "SELECT title, texto FROM ofertas WHERE ativa=1 AND avisado=0", &[]).unwrap_or_default();
    let _ = c.execute("UPDATE ofertas SET avisado=1 WHERE avisado=0", []);
    v
}

/// O que ver ou ler depois: junta o que o AniList recomenda a partir do que a pessoa mais gostou.
pub fn recommend(m: &Mutex<Connection>) -> Result<Vec<Value>, String> {
    let (base, tem) = {
        let c = m.lock().unwrap();
        (
            db::rows(&c, "SELECT source_id, title, score FROM items WHERE source='anilist' AND status IN ('completo','andamento') AND COALESCE(score,7)>=7 ORDER BY COALESCE(score,7) DESC, updated DESC LIMIT 20", &[]).unwrap_or_default(),
            db::rows(&c, "SELECT source_id FROM items WHERE source='anilist' UNION SELECT substr(k,7) FROM settings WHERE k LIKE 'recno|%'", &[]).unwrap_or_default(),
        )
    };
    if base.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<i64> = base.iter().filter_map(|b| b["source_id"].as_str()?.parse().ok()).collect();
    let q = format!("query($i:[Int]){{Page(perPage:20){{media(id_in:$i){{id recommendations(sort:RATING_DESC,perPage:8){{nodes{{rating mediaRecommendation{{isAdult {}}}}}}}}}}}}}", api::MEDIA);
    let d = api::anilist(&q, json!({"i": ids}))?;
    let mut soma: HashMap<String, (f64, Value, f64, String)> = HashMap::new();
    for md in d["Page"]["media"].as_array().unwrap_or(&vec![]) {
        let Some(b) = base.iter().find(|b| b["source_id"] == md["id"].to_string().as_str()) else { continue };
        let nota = b["score"].as_f64().unwrap_or(7.0) - 5.0;
        for n in md["recommendations"]["nodes"].as_array().unwrap_or(&vec![]) {
            let r = &n["mediaRecommendation"];
            let id = r["id"].to_string();
            if r.is_null() || r["isAdult"] == true || tem.iter().any(|t| t["source_id"] == id.as_str()) {
                continue;
            }
            let p = nota * (1.0 + n["rating"].as_f64().unwrap_or(0.0).max(0.0)).ln();
            let e = soma.entry(id).or_insert_with(|| (0.0, api::from_media(r), 0.0, String::new()));
            e.0 += p;
            if p > e.2 {
                (e.2, e.3) = (p, b["title"].as_str().unwrap_or("").into());
            }
        }
    }
    let mut v: Vec<_> = soma.into_values().filter(|x| x.0 > 0.0).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(v.into_iter().take(40).map(|(_, mut m, _, por)| {
        m["por"] = json!(por);
        m
    }).collect())
}

/// Baixa uma capa para montar a imagem da retrospectiva. So dos sites que o app ja usa.
pub fn image_data(url: &str) -> Result<String, String> {
    let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("");
    let ok = ["anilist.co", "myanimelist.net", "tvmaze.com", "steamstatic.com", "dzcdn.net", "wikimedia.org", "metahub.space", "epicgames.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}")));
    if !ok {
        return Err("Endereço fora da lista.".into());
    }
    let r = api::agent().get(url).call().map_err(|_| "Não consegui baixar a capa.")?;
    let mime = r.content_type().to_string();
    if !mime.starts_with("image/") {
        return Err("Não é imagem.".into());
    }
    let mut b = vec![];
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 6 << 20), &mut b).map_err(|_| "Não consegui baixar a capa.")?;
    Ok(format!("data:{mime};base64,{}", crate::sys::b64(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horas_da_steam() {
        let t = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"3393110\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"\n\t\t\t\t\t\t\"Playtime\"\t\t\"600\"\n\t\t\t\t\t}\n\t\t\t\t\t\"7\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"cloud\"\n\t\t\t\t\t\t{\n\t\t\t\t\t\t\t\"Playtime\"\t\t\"9\"\n\t\t\t\t\t\t}\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}";
        let m = steam_minutes(t);
        assert_eq!((m.len(), m["3393110"]), (1, 600.0));
        let d = std::env::temp_dir().join(format!("tg-horas-{}", std::process::id()));
        std::fs::create_dir_all(d.join("userdata/1/config")).unwrap();
        std::fs::write(d.join("userdata/1/config/localconfig.vdf"), t).unwrap();
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        let id = db::save_item(&c, &json!({"kind":"jogo","title":"AION 2","source":"steam","source_id":"3393110"})).unwrap();
        c.execute("INSERT INTO sessions(item,ts,seconds) VALUES(?1,1,3600)", [id]).unwrap();
        assert_eq!((steam_hours(&c, &d), steam_hours(&c, &d)), (1, 0));
        assert_eq!(c.query_row("SELECT base FROM items", [], |r| r.get::<_, f64>(0)).unwrap(), 32400.0);
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn epic_gratis() {
        let o = |t: &str, de: &str, ate: &str, p: i64| json!({"title":t,"id":t,"productSlug":"x/home","keyImages":[{"type":"OfferImageTall","url":"https://i/a b.png"}],
            "promotions":{"promotionalOffers":[{"promotionalOffers":[{"startDate":de,"endDate":ate,"discountSetting":{"discountPercentage":p}}]}]}});
        let r = json!({"data":{"Catalog":{"searchStore":{"elements":[o("A","2026-12-22T16:00:00.000Z","2026-12-23T16:00:00.000Z",0), o("B","2026-12-22T16:00:00.000Z","2026-12-23T16:00:00.000Z",50), o("C","2026-12-23T16:00:00.000Z","2026-12-24T16:00:00.000Z",0), {"title":"D","promotions":null}]}}}});
        let v = parse_epic(&r, api::iso("2026-12-22T20:00:00Z").unwrap());
        assert_eq!(v.len(), 1);
        assert_eq!((v[0]["title"].as_str(), v[0]["url"].as_str(), v[0]["img"].as_str()), (Some("A"), Some("https://store.epicgames.com/pt-BR/p/x"), Some("https://i/a%20b.png")));
    }
    #[test]
    fn so_capas_conhecidas() {
        assert!(image_data("https://evil.com/anilist.co/x.png").is_err() && image_data("http://s4.anilist.co/x").is_err() && image_data("https://notanilist.co/x").is_err());
    }
}
