//! Bases publicas: AniList (anime/manga), TVmaze (series), Steam (jogos), MangaDex (capitulos).
use serde_json::{json, Value};
use std::time::Duration;

pub fn base(env: &str, def: &str) -> String {
    // so em teste: aponta para um servidor local
    if cfg!(debug_assertions) {
        std::env::var(env).unwrap_or_else(|_| def.into())
    } else {
        let _ = env;
        def.into()
    }
}

pub fn agent() -> &'static ureq::Agent {
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let mut b = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("TheGaming/", env!("CARGO_PKG_VERSION"), " (https://github.com/KrulTepesk/the-gaming)"));
        if let Ok(t) = native_tls::TlsConnector::new() {
            b = b.tls_connector(std::sync::Arc::new(t));
        }
        b.build()
    })
}

fn done(site: &str, r: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    match r {
        Ok(r) => r.into_json().map_err(|_| format!("{site} respondeu algo inesperado.")),
        Err(ureq::Error::Status(429, _)) => Err(format!("{site} pediu para esperar um pouco (muitas buscas seguidas).")),
        Err(ureq::Error::Status(c, _)) => Err(format!("{site} está com problema agora (erro {c}).")),
        Err(_) => Err(format!("Não consegui falar com {site}. Veja sua internet.")),
    }
}

fn anilist(query: &str, vars: Value) -> Result<Value, String> {
    let u = base("TG_ANILIST", "https://graphql.anilist.co");
    let r = done("AniList", agent().post(&u).set("Accept", "application/json").send_json(json!({"query": query, "variables": vars})))?;
    if r["data"].is_null() {
        return Err("AniList não respondeu a busca.".into());
    }
    Ok(r["data"].clone())
}

const MEDIA: &str = "id type format countryOfOrigin episodes chapters duration status genres siteUrl
  title{romaji english native} coverImage{extraLarge large} nextAiringEpisode{episode airingAt}";

pub fn from_media(m: &Value) -> Value {
    let manga = m["type"] == "MANGA";
    let kind = match (manga, m["countryOfOrigin"].as_str().unwrap_or("")) {
        (true, "CN") | (true, "TW") | (true, "HK") => "manhua",
        (true, "KR") => "manhwa",
        (true, _) => "manga",
        _ if m["format"] == "MOVIE" => "filme",
        _ => "anime",
    };
    let t = &m["title"];
    let title = t["english"].as_str().or(t["romaji"].as_str()).or(t["native"].as_str()).unwrap_or("?");
    let alt = [&t["romaji"], &t["native"]].iter().filter_map(|x| x.as_str()).find(|x| *x != title);
    json!({
        "kind": kind, "title": title, "alt": alt,
        "cover": m["coverImage"]["extraLarge"].as_str().or(m["coverImage"]["large"].as_str()),
        "total": if manga { m["chapters"].clone() } else { m["episodes"].clone() },
        "minutes": m["duration"], "genres": m["genres"],
        "source": "anilist", "source_id": m["id"].to_string(),
        "latest": m["nextAiringEpisode"]["episode"].as_f64().map(|e| e - 1.0)
            .or(if m["status"] == "FINISHED" && !manga { m["episodes"].as_f64() } else { None }),
        "info": m["siteUrl"],
    })
}

pub fn search(kind: &str, q: &str) -> Result<Vec<Value>, String> {
    match kind {
        "jogo" => {
            let u = base("TG_STEAM", "https://store.steampowered.com");
            let r = done("Steam", agent().get(&format!("{u}/api/storesearch/")).query("term", q).query("l", "brazilian").query("cc", "BR").call())?;
            let list: Vec<Value> = r["items"].as_array().cloned().unwrap_or_default().into_iter()
                .filter(|g| !g["name"].as_str().unwrap_or("").ends_with("Soundtrack")).collect();
            let caps = steam_covers(&list.iter().filter_map(|g| g["id"].as_i64()).collect::<Vec<_>>());
            let mut v: Vec<Value> = list.iter()
                .map(|g| {
                    let id = g["id"].as_i64().unwrap_or(0);
                    json!({"kind":"jogo","title":g["name"],"source":"steam","source_id":id.to_string(),
                        "cover": caps.get(&id),
                        "link": format!("steam://rungameid/{id}"), "info": format!("https://store.steampowered.com/app/{id}")})
                }).collect();
            if "league of legends".contains(&q.to_lowercase()) || q.eq_ignore_ascii_case("lol") {
                v.insert(0, json!({"kind":"jogo","title":"League of Legends","source":"toca","source_id":"lol","exe":"League of Legends.exe","genres":["MOBA"]}));
            }
            Ok(v)
        }
        "serie" => {
            let u = base("TG_TVMAZE", "https://api.tvmaze.com");
            let r = done("TVmaze", agent().get(&format!("{u}/search/shows")).query("q", q).call())?;
            Ok(r.as_array().cloned().unwrap_or_default().iter().map(|x| {
                let s = &x["show"];
                json!({"kind":"serie","title":s["name"],"alt":s["premiered"].as_str().map(|d| d.chars().take(4).collect::<String>()),
                    "cover": s["image"]["original"].as_str().or(s["image"]["medium"].as_str()),
                    "minutes": s["averageRuntime"].as_i64().or(s["runtime"].as_i64()), "genres": s["genres"],
                    "source":"tvmaze","source_id":s["id"].to_string(),"info":s["url"]})
            }).collect())
        }
        _ => {
            let ty = if kind == "anime" || kind == "filme" { "ANIME" } else { "MANGA" };
            let country = match kind { "manhua" => json!("CN"), "manhwa" => json!("KR"), "manga" => json!("JP"), _ => Value::Null };
            let mut vars = json!({"q": q, "t": ty});
            let (mut decl, mut arg) = (String::new(), String::new());
            if !country.is_null() {
                vars["c"] = country;
                decl.push_str(",$c:CountryCode");
                arg.push_str(",countryOfOrigin:$c");
            }
            if kind == "filme" {
                arg.push_str(",format:MOVIE");
            }
            let d = anilist(&format!("query($q:String,$t:MediaType{decl}){{Page(perPage:18){{media(search:$q,type:$t,isAdult:false,sort:SEARCH_MATCH{arg}){{{MEDIA}}}}}}}"), vars)?;
            Ok(d["Page"]["media"].as_array().cloned().unwrap_or_default().iter().map(from_media).collect())
        }
    }
}

/// Capa em pe de cada jogo da Steam (o endereco muda de jogo para jogo).
pub fn steam_covers(ids: &[i64]) -> std::collections::HashMap<i64, String> {
    let mut m = std::collections::HashMap::new();
    if ids.is_empty() {
        return m;
    }
    let u = base("TG_STEAM_API", "https://api.steampowered.com");
    let q = json!({"ids": ids.iter().map(|i| json!({"appid": i})).collect::<Vec<_>>(),
        "context": {"language": "brazilian", "country_code": "BR"}, "data_request": {"include_assets": true}});
    let r = done("Steam", agent().get(&format!("{u}/IStoreBrowseService/GetItems/v1")).query("input_json", &q.to_string()).call()).unwrap_or_default();
    for g in r["response"]["store_items"].as_array().unwrap_or(&vec![]) {
        let a = &g["assets"];
        if let (Some(id), Some(f), Some(n)) = (g["appid"].as_i64(), a["asset_url_format"].as_str(), a["library_capsule"].as_str().or(a["header"].as_str())) {
            m.insert(id, format!("https://shared.akamai.steamstatic.com/store_item_assets/{}", f.replace("${FILENAME}", n)));
        }
    }
    m
}

/// Compara nomes sem ligar para maiusculas, espacos e pontuacao.
pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn wiki(q: &str, tipo: &str) -> Result<Vec<Value>, String> {
    let u = base("TG_WIKI", "https://en.wikipedia.org");
    let r = done("Wikipédia", agent().get(&format!("{u}/w/api.php")).query("action", "query").query("format", "json").query("generator", "search")
        .query("gsrsearch", &format!("{q} {tipo}")).query("gsrlimit", "6").query("prop", "pageimages").query("piprop", "thumbnail")
        .query("pithumbsize", "600").query("pilicense", "any").call())?;
    let mut v: Vec<&Value> = r["query"]["pages"].as_object().map(|o| o.values().collect()).unwrap_or_default();
    v.sort_by_key(|p| p["index"].as_i64());
    Ok(v.iter().filter_map(|p| {
        let (t, i) = (p["title"].as_str()?, p["thumbnail"]["source"].as_str()?);
        let (nome, par) = t.split_once(" (").unwrap_or((t, ""));
        let certo = norm(nome) == norm(q) && (par.is_empty() || par.contains("game") || par.contains("film"));
        Some(json!({"url": i, "title": t, "from": "Wikipédia", "exact": certo}))
    }).collect())
}

fn deezer(path: &str, q: &str) -> Result<Vec<Value>, String> {
    let u = base("TG_DEEZER", "https://api.deezer.com");
    let r = done("Deezer", agent().get(&format!("{u}/{path}")).query("q", q).query("limit", "12").call())?;
    if !r["error"].is_null() {
        return Err("Deezer pediu para esperar um pouco.".into());
    }
    Ok(r["data"].as_array().cloned().unwrap_or_default())
}

/// Imagens para escolher. `exact` marca as que tem o mesmo nome (so essas entram sozinhas).
/// Em musica e album, `artist` ajuda a acertar.
pub fn images(kind: &str, q: &str, artist: &str) -> Result<Vec<Value>, String> {
    let pic = |url: &Value, title: String, exact: bool| -> Option<Value> {
        let u = url.as_str().filter(|u| (u.starts_with("https://") || cfg!(debug_assertions) && u.starts_with("data:")) && !u.contains("/artist//") && !u.contains("/cover//"))?;
        Some(json!({"url": u, "title": title, "from": "Deezer", "exact": exact}))
    };
    let txt = |v: &Value| v.as_str().unwrap_or("").to_string();
    let full = format!("{q} {artist}");
    match kind {
        "musica" => Ok(deezer("search", full.trim())?.iter().filter_map(|t| {
            let (n, a) = (txt(&t["title"]), txt(&t["artist"]["name"]));
            let ok = (norm(&n) == norm(q) || norm(&txt(&t["title_short"])) == norm(q)) && norm(&a) == norm(artist);
            pic(&t["album"]["cover_big"], format!("{n}, {a}"), ok)
        }).collect()),
        "album" => Ok(deezer("search/album", full.trim())?.iter().filter_map(|t| {
            let (n, a) = (txt(&t["title"]), txt(&t["artist"]["name"]));
            let ok = norm(&n) == norm(q) && norm(&a) == norm(artist);
            pic(&t["cover_big"], format!("{n}, {a}"), ok)
        }).collect()),
        "artista" => {
            let mut l = deezer("search/artist", q)?;
            // "LiSA" e "LISA" sao pessoas diferentes: a grafia igual vem primeiro
            l.sort_by_key(|a| a["name"].as_str() != Some(q));
            Ok(l.iter().filter_map(|a| pic(&a["picture_big"], txt(&a["name"]), norm(&txt(&a["name"])) == norm(q))).collect())
        }
        _ => {
            let from = match kind { "jogo" => "Steam", "serie" => "TVmaze", _ => "AniList" };
            let a = search(kind, q).map(|l| l.iter().filter(|x| x["cover"].is_string()).map(|x| {
                let ex = norm(&txt(&x["title"])) == norm(q) || kind != "serie" && norm(&txt(&x["alt"])) == norm(q);
                json!({"url": x["cover"], "title": x["title"], "from": from, "exact": ex})
            }).collect::<Vec<_>>());
            let b = match kind { "jogo" => wiki(q, "video game"), "filme" => wiki(q, "film"), _ => Ok(vec![]) };
            match (a, b) {
                (Err(e), Ok(b)) if b.is_empty() => Err(e),
                (Err(e), Err(_)) => Err(e),
                (a, b) => {
                    let mut v = a.unwrap_or_default();
                    v.extend(b.unwrap_or_default());
                    Ok(v)
                }
            }
        }
    }
}

/// Lista publica de alguem no AniList, ja no formato do app.
pub fn anilist_user(user: &str) -> Result<Vec<Value>, String> {
    let mut out = vec![];
    for t in ["ANIME", "MANGA"] {
        let d = anilist(
            &format!("query($u:String,$t:MediaType){{MediaListCollection(userName:$u,type:$t){{lists{{isCustomList entries{{status progress score(format:POINT_10_DECIMAL) media{{{MEDIA}}}}}}}}}}}"),
            json!({"u": user, "t": t}),
        ).map_err(|e| if e.contains("404") { "Não achei esse usuário no AniList (ou a lista é privada).".into() } else { e })?;
        for l in d["MediaListCollection"]["lists"].as_array().unwrap_or(&vec![]) {
            if l["isCustomList"] == true {
                continue;
            }
            for e in l["entries"].as_array().unwrap_or(&vec![]) {
                let mut m = from_media(&e["media"]);
                m["status"] = json!(match e["status"].as_str().unwrap_or("") {
                    "CURRENT" | "REPEATING" => "andamento",
                    "COMPLETED" => "completo",
                    "PAUSED" => "pausado",
                    "DROPPED" => "largado",
                    _ => "quero",
                });
                m["progress"] = json!(e["progress"].as_f64().unwrap_or(0.0));
                if e["score"].as_f64().unwrap_or(0.0) > 0.0 {
                    m["score"] = e["score"].clone();
                }
                out.push(m);
            }
        }
    }
    Ok(out)
}

pub struct Aired { pub id: String, pub season: i64, pub num: f64, pub at: i64 }

/// Situacao atual dos animes + episodios entre as datas.
pub fn anilist_sync(ids: &[i64], from: i64, to: i64) -> Result<(Vec<Value>, Vec<Aired>), String> {
    let (mut media, mut air) = (vec![], vec![]);
    for ch in ids.chunks(50) {
        let d = anilist(&format!("query($i:[Int]){{Page(perPage:50){{media(id_in:$i){{{MEDIA}}}}}}}"), json!({"i": ch}))?;
        media.extend(d["Page"]["media"].as_array().cloned().unwrap_or_default().iter().map(from_media));
        for page in 1..=6 {
            let d = anilist(
                "query($i:[Int],$a:Int,$b:Int,$p:Int){Page(page:$p,perPage:50){pageInfo{hasNextPage} airingSchedules(mediaId_in:$i,airingAt_greater:$a,airingAt_lesser:$b,sort:TIME){mediaId episode airingAt}}}",
                json!({"i": ch, "a": from, "b": to, "p": page}),
            )?;
            for s in d["Page"]["airingSchedules"].as_array().unwrap_or(&vec![]) {
                air.push(Aired { id: s["mediaId"].to_string(), season: 1, num: s["episode"].as_f64().unwrap_or(0.0), at: s["airingAt"].as_i64().unwrap_or(0) });
            }
            if d["Page"]["pageInfo"]["hasNextPage"] != true {
                break;
            }
        }
    }
    Ok((media, air))
}

pub fn tvmaze_eps(id: &str) -> Result<Vec<Aired>, String> {
    let u = base("TG_TVMAZE", "https://api.tvmaze.com");
    let r = done("TVmaze", agent().get(&format!("{u}/shows/{id}/episodes")).call())?;
    Ok(r.as_array().cloned().unwrap_or_default().iter().filter_map(|e| {
        Some(Aired { id: id.into(), season: e["season"].as_i64()?, num: e["number"].as_f64()?, at: e["airstamp"].as_str().and_then(iso).unwrap_or(i64::MAX) })
    }).collect())
}

/// Acha a obra no MangaDex conferindo o numero do AniList (titulo parecido nao basta).
pub fn md_find(title: &str, alt: &str, anilist: &str) -> Result<Option<String>, String> {
    let u = base("TG_MANGADEX", "https://api.mangadex.org");
    for t in [alt, title] {
        if t.is_empty() {
            continue;
        }
        let r = done("MangaDex", agent().get(&format!("{u}/manga")).query("title", t).query("limit", "20").call())?;
        for m in r["data"].as_array().unwrap_or(&vec![]) {
            if m["attributes"]["links"]["al"].as_str() == Some(anilist) {
                return Ok(m["id"].as_str().map(String::from));
            }
        }
    }
    Ok(None)
}

pub fn md_latest(id: &str) -> Result<Option<Aired>, String> {
    let u = base("TG_MANGADEX", "https://api.mangadex.org");
    let r = done("MangaDex", agent().get(&format!("{u}/chapter")).query("manga", id).query("limit", "1")
        .query("translatedLanguage[]", "pt-br").query("translatedLanguage[]", "en").query("order[chapter]", "desc").call())?;
    let a = &r["data"][0]["attributes"];
    Ok(a["chapter"].as_str().and_then(|c| c.parse().ok()).map(|num| Aired {
        id: id.into(), season: 1, num, at: a["readableAt"].as_str().and_then(iso).unwrap_or(0),
    }))
}

/// "2025-03-21T01:00:00+00:00" -> segundos
pub fn iso(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, se) = (n(11, 13)?, n(14, 16)?, n(17, 19).unwrap_or(0));
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    let mut t = days * 86400 + h * 3600 + mi * 60 + se;
    let tail = s.get(19..).unwrap_or("");
    if let Some(p) = tail.rfind(['+', '-']) {
        let z = &tail[p..];
        let off = z.get(1..3)?.parse::<i64>().ok()? * 3600 + z.get(4..6).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) * 60;
        t -= if z.starts_with('-') { -off } else { off };
    }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn datas() {
        assert_eq!(iso("1970-01-01T00:00:00+00:00"), Some(0));
        assert_eq!(iso("2025-03-21T01:00:00+00:00"), Some(1742518800));
        assert_eq!(iso("2025-03-20T21:00:00-04:00"), Some(1742518800));
        assert_eq!(iso("2024-02-29T12:00:00Z"), Some(1709208000));
        assert_eq!(iso(""), None);
    }
    #[test]
    fn nomes() {
        assert_eq!(norm("AION 2"), norm("Aion2"));
        assert_eq!(norm("Pokémon: Já!"), "pokémonjá");
    }
    /// Fala com os sites de verdade: cargo test -- --ignored rede --nocapture
    #[test]
    #[ignore]
    fn rede() {
        let mut ruim = vec![];
        for (k, q, a) in [("anime", "Frieren", ""), ("manhua", "Tales of Demons and Gods", ""), ("serie", "Severance", ""), ("jogo", "AION 2", ""), ("jogo", "League of Legends", ""),
            ("filme", "Interstellar", ""), ("musica", "Numb", "Linkin Park"), ("album", "Meteora", "Linkin Park"), ("artista", "LiSA", "")] {
            match images(k, q, a) {
                Ok(v) if v.iter().any(|x| x["exact"] == true) => println!("ok   {k} {q}: {} imagens", v.len()),
                Ok(v) => { println!("SEM  {k} {q}: {} imagens, nenhuma com o nome igual", v.len()); ruim.push(k) }
                Err(e) => { println!("ERRO {k} {q}: {e}"); ruim.push(k) }
            }
        }
        match search("manhua", "Tales of Demons and Gods") {
            Ok(v) if !v.is_empty() => {
                let g = |k: &str| v[0][k].as_str().unwrap_or("").to_string();
                match md_find(&g("title"), &g("alt"), &g("source_id")) {
                    Ok(Some(id)) => println!("ok   MangaDex achou; ultimo capitulo {:?}", md_latest(&id).map(|x| x.map(|y| y.num))),
                    x => { println!("ERRO MangaDex: {x:?}"); ruim.push("mangadex") }
                }
            }
            x => println!("ERRO AniList: {x:?}"),
        }
        let t = crate::db::now();
        println!("agenda do AniList: {:?}", anilist_sync(&[21], t - 8 * 86400, t + 14 * 86400).map(|(m, a)| (m.len(), a.len())));
        assert!(ruim.is_empty(), "falharam: {ruim:?}");
    }
    #[test]
    fn tipo_certo() {
        let m = |t: &str, c: &str, f: &str| from_media(&json!({"id":5,"type":t,"countryOfOrigin":c,"format":f,"title":{"romaji":"R"},"status":"RELEASING","nextAiringEpisode":{"episode":8}}));
        assert_eq!(m("MANGA", "CN", "MANGA")["kind"], "manhua");
        assert_eq!(m("MANGA", "KR", "MANGA")["kind"], "manhwa");
        assert_eq!(m("MANGA", "JP", "MANGA")["kind"], "manga");
        assert_eq!(m("ANIME", "JP", "MOVIE")["kind"], "filme");
        assert_eq!(m("ANIME", "JP", "TV")["latest"], json!(7.0));
    }
}
