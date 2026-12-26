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
            .user_agent(concat!("Tsuzuku/", env!("CARGO_PKG_VERSION"), " (https://github.com/KrulTepesk/tsuzuku)"));
        if let Ok(t) = native_tls::TlsConnector::new() {
            b = b.tls_connector(std::sync::Arc::new(t));
        }
        b.build()
    })
}

pub fn done(site: &str, r: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    match r {
        Ok(r) => r.into_json().map_err(|_| format!("{site} respondeu algo inesperado.")),
        Err(ureq::Error::Status(429, _)) => Err(format!("{site} pediu para esperar um pouco (muitas buscas seguidas).")),
        Err(ureq::Error::Status(c, _)) => Err(format!("{site} está com problema agora (erro {c}).")),
        Err(_) => Err(format!("Não consegui falar com {site}. Veja sua internet.")),
    }
}

pub fn anilist(query: &str, vars: Value) -> Result<Value, String> {
    let u = base("TG_ANILIST", "https://graphql.anilist.co");
    let r = done("AniList", agent().post(&u).set("Accept", "application/json").send_json(json!({"query": query, "variables": vars})))?;
    if r["data"].is_null() {
        return Err("AniList não respondeu a busca.".into());
    }
    Ok(r["data"].clone())
}

pub const MEDIA: &str = "id idMal type format countryOfOrigin episodes chapters duration status genres siteUrl
  title{romaji english native} coverImage{extraLarge large} nextAiringEpisode{episode airingAt} externalLinks{site url}";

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
    let crunchy = m["externalLinks"].as_array().filter(|_| !manga)
        .and_then(|l| l.iter().find(|x| x["site"] == "Crunchyroll")).and_then(|x| x["url"].as_str())
        .map(|u| u.replacen("http://", "https://", 1)).filter(|u| u.starts_with("https://"));
    json!({
        "kind": kind, "title": title, "alt": alt, "link": crunchy,
        "cover": m["coverImage"]["extraLarge"].as_str().or(m["coverImage"]["large"].as_str()),
        "total": if manga { m["chapters"].clone() } else { m["episodes"].clone() },
        "minutes": m["duration"], "genres": m["genres"],
        "source": "anilist", "source_id": m["id"].to_string(),
        "latest": m["nextAiringEpisode"]["episode"].as_f64().map(|e| e - 1.0)
            .or(if m["status"] == "FINISHED" && !manga { m["episodes"].as_f64() } else { None }),
        "info": m["siteUrl"], "mal_id": m["idMal"].as_i64().map(|x| x.to_string()),
    })
}

pub fn search(kind: &str, q: &str) -> Result<Vec<Value>, String> {
    match kind {
        "jogo" => {
            let u = base("TG_STEAM", "https://store.steampowered.com");
            let r = done("Steam", agent().get(&format!("{u}/api/storesearch/")).query("term", q).query("l", "brazilian").query("cc", "BR").call())?;
            let list: Vec<Value> = r["items"].as_array().cloned().unwrap_or_default().into_iter()
                .filter(|g| !g["name"].as_str().unwrap_or("").ends_with("Soundtrack")).collect();
            let (caps, fora) = steam_lojas(&list.iter().filter_map(|g| g["id"].as_i64()).collect::<Vec<_>>());
            let mut v: Vec<Value> = list.iter().filter(|g| !g["id"].as_i64().is_some_and(|i| fora.contains(&i)))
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
            // a aba Mangas junta os tres paises, sem os romances
            if kind == "ler" {
                arg.push_str(",format_not:NOVEL");
            }
            let r = anilist(&format!("query($q:String,$t:MediaType{decl}){{Page(perPage:18){{media(search:$q,type:$t,isAdult:false,sort:SEARCH_MATCH{arg}){{{MEDIA}}}}}}}"), vars)
                .map(|d| d["Page"]["media"].as_array().cloned().unwrap_or_default().iter().map(from_media).collect::<Vec<_>>());
            if kind != "filme" {
                return r;
            }
            // cinema primeiro, depois os filmes de anime que ainda nao apareceram
            match (crate::extras::movies(q), r) {
                (Err(e), Err(_)) => Err(e),
                (a, b) => {
                    let mut v = a.unwrap_or_default();
                    let nomes: Vec<String> = v.iter().map(|x| norm(x["title"].as_str().unwrap_or(""))).collect();
                    v.extend(b.unwrap_or_default().into_iter().filter(|x| !nomes.contains(&norm(x["title"].as_str().unwrap_or("")))));
                    Ok(v)
                }
            }
        }
    }
}

/// Capa em pe de cada jogo da Steam (o endereco muda de jogo para jogo).
pub fn steam_covers(ids: &[i64]) -> std::collections::HashMap<i64, String> {
    steam_lojas(ids).0
}

/// As capas, e quais destes nao sao jogo (conteudo extra, programa, trilha, aparelho).
fn steam_lojas(ids: &[i64]) -> (std::collections::HashMap<i64, String>, Vec<i64>) {
    let (mut m, mut fora) = (std::collections::HashMap::new(), vec![]);
    if ids.is_empty() {
        return (m, fora);
    }
    let u = base("TG_STEAM_API", "https://api.steampowered.com");
    let q = json!({"ids": ids.iter().map(|i| json!({"appid": i})).collect::<Vec<_>>(),
        "context": {"language": "brazilian", "country_code": "BR"}, "data_request": {"include_assets": true}});
    let r = done("Steam", agent().get(&format!("{u}/IStoreBrowseService/GetItems/v1")).query("input_json", &q.to_string()).call()).unwrap_or_default();
    for g in r["response"]["store_items"].as_array().unwrap_or(&vec![]) {
        let a = &g["assets"];
        // 0 jogo, 1 demonstracao, 2 mod; o resto e video, extra, programa, trilha...
        if let (Some(id), Some(3..)) = (g["appid"].as_i64(), g["type"].as_i64()) {
            fora.push(id);
        }
        if let (Some(id), Some(f), Some(n)) = (g["appid"].as_i64(), a["asset_url_format"].as_str(), a["library_capsule"].as_str().or(a["header"].as_str())) {
            m.insert(id, format!("https://shared.akamai.steamstatic.com/store_item_assets/{}", f.replace("${FILENAME}", n)));
        }
    }
    (m, fora)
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
            &format!("query($u:String,$t:MediaType){{MediaListCollection(userName:$u,type:$t){{lists{{isCustomList entries{{status progress completedAt{{year month day}} score(format:POINT_10_DECIMAL) media{{{MEDIA}}}}}}}}}}}"),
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
                let d = &e["completedAt"];
                m["finished"] = json!(day(d["year"].as_i64(), d["month"].as_i64(), d["day"].as_i64()));
                if e["score"].as_f64().unwrap_or(0.0) > 0.0 {
                    m["score"] = e["score"].clone();
                }
                out.push(m);
            }
        }
    }
    Ok(out)
}

/// Meio-dia do dia dado; None se faltar o ano.
fn day(y: Option<i64>, m: Option<i64>, d: Option<i64>) -> Option<i64> {
    let (y, m, d) = (y.filter(|y| *y > 1950)?, m.unwrap_or(1).clamp(1, 12), d.unwrap_or(1).clamp(1, 31));
    iso(&format!("{y:04}-{m:02}-{d:02}T12:00:00Z"))
}

/// Uma linha da lista do MyAnimeList, venha ela do site ou do arquivo exportado.
#[derive(serde::Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct MalRow {
    pub manga: bool,
    pub id: i64,
    pub title: String,
    pub alt: String,
    pub tipo: String,
    pub total: f64,
    pub progress: f64,
    pub score: f64,
    pub status: i64, // 1 vendo, 2 completo, 3 pausado, 4 largado, 6 na fila
    pub cover: String,
    pub genres: Vec<String>,
    pub fim: String, // AAAA-MM-DD ou MM-DD-AA
}

/// O nome de usuario, mesmo se a pessoa colar o endereco do perfil.
pub fn mal_name(s: &str) -> Option<String> {
    let s = s.trim().split(['?', '#']).next()?.trim_end_matches('/');
    let n = s.rsplit('/').next()?;
    (!n.is_empty() && n.len() <= 30 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).then(|| n.to_string())
}

pub fn mal_user(user: &str) -> Result<Vec<MalRow>, String> {
    let user = mal_name(user).ok_or("Escreva só o nome de usuário do MyAnimeList.")?;
    let u = base("TG_MAL", "https://myanimelist.net");
    let mut out = vec![];
    for (lista, k) in [("animelist", "anime"), ("mangalist", "manga")] {
        for page in 0..40 {
            let r = done("MyAnimeList", agent().get(&format!("{u}/{lista}/{user}/load.json")).query("status", "7").query("offset", &(page * 300).to_string()).call())
                .map_err(|e| if e.contains("erro 40") { "Não achei esse usuário no MyAnimeList, ou a lista é privada. Se for privada, use o arquivo exportado.".into() } else { e })?;
            let l = r.as_array().cloned().unwrap_or_default();
            let n = l.len();
            out.extend(l.iter().map(|e| mal_row(e, k)));
            if n < 300 {
                break;
            }
            std::thread::sleep(Duration::from_millis(800));
        }
    }
    Ok(out)
}

fn mal_row(e: &Value, k: &str) -> MalRow {
    let f = |s: &str| &e[format!("{k}_{s}").as_str()];
    // titulo como "86" vem como numero
    let t = |v: &Value| v.as_str().map(String::from).unwrap_or_else(|| if v.is_number() { v.to_string() } else { String::new() });
    let manga = k == "manga";
    let re = &e[if manga { "is_rereading" } else { "is_rewatching" }];
    MalRow {
        manga,
        id: f("id").as_i64().unwrap_or(0),
        title: t(f("title")),
        alt: t(f(if manga { "english" } else { "title_eng" })),
        tipo: t(f("media_type_string")),
        total: f(if manga { "num_chapters" } else { "num_episodes" }).as_f64().unwrap_or(0.0),
        progress: e[if manga { "num_read_chapters" } else { "num_watched_episodes" }].as_f64().unwrap_or(0.0),
        score: e["score"].as_f64().unwrap_or(0.0),
        status: if re.as_i64() == Some(1) { 1 } else { e["status"].as_i64().unwrap_or(6) },
        // a versao grande da imagem fica no mesmo endereco, sem o tamanho e sem a assinatura
        cover: t(f("image_path")).split('?').next().unwrap_or("").replace("/r/192x272", ""),
        genres: e["genres"].as_array().map(|g| g.iter().map(|x| t(&x["name"])).collect()).unwrap_or_default(),
        fim: t(&e["finish_date_string"]),
    }
}

pub fn mal_status(s: i64) -> &'static str {
    match s { 1 => "andamento", 2 => "completo", 3 => "pausado", 4 => "largado", _ => "quero" }
}

fn mal_date(s: &str) -> Option<i64> {
    let p: Vec<i64> = s.split('-').filter_map(|x| x.parse().ok()).collect();
    match p[..] {
        [y, m, d] if y > 1950 => day(Some(y), Some(m), Some(d)),
        [a, b, y] if s.len() == 8 => {
            let (m, d) = if a > 12 { (b, a) } else { (a, b) };
            day(Some(if y > 60 { 1900 + y } else { 2000 + y }), Some(m), Some(d))
        }
        _ => None,
    }
}

/// Junta o que veio do MyAnimeList com o AniList (de onde saem agenda, avisos e capas).
/// O que o AniList nao tem entra assim mesmo, com os dados do MyAnimeList.
pub fn mal_items(rows: &[MalRow]) -> Result<Vec<Value>, String> {
    let mut out = vec![];
    for manga in [false, true] {
        let l: Vec<&MalRow> = rows.iter().filter(|r| r.manga == manga && r.id > 0).collect();
        let muitos = l.len() > 1000;
        for ch in l.chunks(50) {
            let ids: Vec<i64> = ch.iter().map(|r| r.id).collect();
            let q = format!("query($i:[Int],$t:MediaType){{Page(perPage:50){{media(idMal_in:$i,type:$t){{{MEDIA}}}}}}}");
            let v = json!({"i": ids, "t": if manga { "MANGA" } else { "ANIME" }});
            let mut r = anilist(&q, v.clone());
            for _ in 0..2 {
                if !r.as_ref().is_err_and(|e| e.contains("esperar")) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(35)); // o limite do AniList zera a cada minuto
                r = anilist(&q, v.clone());
            }
            let media = r?["Page"]["media"].as_array().cloned().unwrap_or_default();
            for r in ch {
                let mut m = match media.iter().find(|m| m["idMal"] == json!(r.id)) {
                    Some(m) => from_media(m),
                    None => json!({
                        "kind": match (manga, r.tipo.as_str()) { (true, "Manhua") => "manhua", (true, "Manhwa") => "manhwa", (true, _) => "manga", (_, "Movie") => "filme", _ => "anime" },
                        "title": if r.alt.is_empty() { &r.title } else { &r.alt },
                        "alt": Some(&r.title).filter(|_| !r.alt.is_empty() && r.alt != r.title),
                        "cover": Some(&r.cover).filter(|c| c.starts_with("https://")),
                        "total": Some(r.total).filter(|t| *t > 0.0), "genres": r.genres,
                        "source": "mal", "source_id": format!("{}{}", if manga { "m" } else { "a" }, r.id), "mal_id": r.id.to_string(),
                    }),
                };
                m["status"] = json!(mal_status(r.status));
                m["progress"] = json!(r.progress);
                m["finished"] = json!(mal_date(&r.fim));
                if r.score > 0.0 {
                    m["score"] = json!(r.score);
                }
                out.push(m);
            }
            std::thread::sleep(Duration::from_millis(if muitos { 2200 } else { 700 }));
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

/// Temporadas de uma serie: (numero, estreia, fim), em segundos.
#[allow(clippy::type_complexity)]
pub fn tvmaze_seasons(id: &str) -> Result<Vec<(i64, Option<i64>, Option<i64>)>, String> {
    let u = base("TG_TVMAZE", "https://api.tvmaze.com");
    let r = done("TVmaze", agent().get(&format!("{u}/shows/{id}/seasons")).call())?;
    let d = |x: &Value| x.as_str().and_then(|d| iso(&format!("{d}T12:00:00Z")));
    let mut v: Vec<_> = r.as_array().cloned().unwrap_or_default().iter().filter_map(|s| Some((s["number"].as_i64()?, d(&s["premiereDate"]), d(&s["endDate"])))).collect();
    v.sort_by_key(|x| x.0);
    Ok(v)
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
    fn myanimelist() {
        assert_eq!(mal_name(" https://myanimelist.net/profile/Krul_1?x=2 ").as_deref(), Some("Krul_1"));
        assert_eq!(mal_name("nome com espaco"), None);
        assert_eq!(mal_date("10-27-02"), iso("2002-10-27T12:00:00Z"));
        assert_eq!(mal_date("27-10-98"), iso("1998-10-27T12:00:00Z"));
        assert_eq!(mal_date("2024-05-01"), iso("2024-05-01T12:00:00Z"));
        assert_eq!((mal_date("0000-00-00"), mal_date("")), (None, None));
        let r = mal_row(&json!({"status":2,"score":9,"is_rewatching":"","num_watched_episodes":11,"anime_title":86,"anime_title_eng":"","anime_num_episodes":11,"anime_id":41457,
            "genres":[{"id":1,"name":"Action"}],"anime_image_path":"https://cdn.myanimelist.net/r/192x272/images/anime/1/2.webp?s=ab","anime_media_type_string":"TV","finish_date_string":null}), "anime");
        assert_eq!((r.title.as_str(), r.id, r.status, r.progress, r.genres.len()), ("86", 41457, 2, 11.0, 1));
        assert_eq!(r.cover, "https://cdn.myanimelist.net/images/anime/1/2.webp");
        let m = mal_row(&json!({"status":1,"is_rereading":0,"num_read_chapters":14,"manga_title":"X","manga_english":"Y","manga_num_chapters":0,"manga_id":3,"manga_media_type_string":"Manhua"}), "manga");
        assert_eq!((m.manga, m.alt.as_str(), m.progress, m.tipo.as_str()), (true, "Y", 14.0, "Manhua"));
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
        for (k, q, a) in [("anime", "One Piece", ""), ("manhua", "Tales of Demons and Gods", ""), ("serie", "Severance", ""), ("jogo", "AION 2", ""), ("jogo", "League of Legends", ""),
            ("filme", "Interstellar", ""), ("musica", "Numb", "Linkin Park"), ("album", "Meteora", "Linkin Park"), ("artista", "LiSA", "")] {
            match images(k, q, a) {
                Ok(v) if v.iter().any(|x| x["exact"] == true) => println!("ok   {k} {q}: {} imagens", v.len()),
                Ok(v) => { println!("SEM  {k} {q}: {} imagens, nenhuma com o nome igual", v.len()); ruim.push(k) }
                Err(e) => { println!("ERRO {k} {q}: {e}"); ruim.push(k) }
            }
        }
        // a barra de cada aba: so pode vir o tipo dela
        for (k, q, tipos) in [("anime", "shingeki", &["anime", "filme"][..]), ("ler", "solo leveling", &["manga", "manhua", "manhwa"]), ("ler", "tales of demons", &["manga", "manhua", "manhwa"]),
            ("serie", "severance", &["serie"]), ("filme", "interstellar", &["filme"]), ("jogo", "elden ring", &["jogo"]), ("jogo", "wallpaper engine", &["jogo"])] {
            match search(k, q) {
                Ok(v) => {
                    println!("ok   barra {k} {q}: {:?}", v.iter().map(|x| format!("{} ({})", x["title"].as_str().unwrap_or(""), x["kind"].as_str().unwrap_or(""))).collect::<Vec<_>>());
                    if v.is_empty() && q != "wallpaper engine" || v.iter().any(|x| !tipos.contains(&x["kind"].as_str().unwrap_or(""))) { ruim.push("barra") }
                }
                Err(e) => { println!("ERRO barra {k}: {e}"); ruim.push("barra") }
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
        // One Piece e 86, do jeito que vem do MyAnimeList
        let r = |id| MalRow { id, title: "x".into(), status: 1, ..Default::default() };
        match mal_items(&[r(21), r(41457)]) {
            Ok(v) if v.iter().all(|x| x["source"] == "anilist") => println!("ok   MyAnimeList ligado ao AniList: {} e {}; Crunchyroll: {} e {}", v[0]["title"], v[1]["title"], v[0]["link"], v[1]["link"]),
            x => { println!("ERRO MyAnimeList para AniList: {x:?}"); ruim.push("mal-anilist") }
        }
        match mal_user("Xinil") {
            Ok(v) => println!("ok   lista do MyAnimeList: {} obras", v.len()),
            Err(e) => { println!("ERRO lista do MyAnimeList: {e}"); ruim.push("mal") }
        }
        println!("usuario errado: {:?}", mal_user("zz_nao_existe_99x").map(|v| v.len()));
        let t = crate::db::now();
        println!("agenda do AniList: {:?}", anilist_sync(&[21], t - 8 * 86400, t + 14 * 86400).map(|(m, a)| (m.len(), a.len())));
        match crate::extras::movies("Interstellar") {
            Ok(v) if !v.is_empty() => println!("ok   filme de cinema: {} {} | {:?}", v[0]["title"], v[0]["cover"], v[0]["source_id"].as_str().and_then(crate::extras::movie_info)),
            x => { println!("ERRO filmes: {x:?}"); ruim.push("filmes") }
        }
        crate::update::nomes_do_repositorio();
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::init(&c).unwrap();
        for i in [json!({"kind":"jogo","title":"Portal 2","source":"steam","source_id":"620","status":"quero"}), json!({"kind":"anime","title":"One Piece","source":"anilist","source_id":"21","status":"andamento","score":9})] {
            crate::db::save_item(&c, &i).unwrap();
        }
        let m = std::sync::Mutex::new(c);
        crate::extras::offers(&m);
        println!("ofertas de hoje: {:?}", crate::db::rows(&m.lock().unwrap(), "SELECT tipo, title, texto, url FROM ofertas", &[]));
        match crate::extras::recommend(&m) {
            Ok(v) if v.len() > 3 => println!("ok   sugestoes: {:?}", v.iter().take(4).map(|x| (&x["title"], &x["kind"])).collect::<Vec<_>>()),
            x => { println!("ERRO sugestoes: {x:?}"); ruim.push("sugestoes") }
        }
        println!("capa para a imagem: {:?}", crate::extras::image_data("https://images.metahub.space/poster/medium/tt0816692/img").map(|x| x.len()));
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
        let l = json!([{"site":"Twitter","url":"https://t"},{"site":"Crunchyroll","url":"http://www.crunchyroll.com/x"}]);
        assert_eq!(from_media(&json!({"id":5,"type":"ANIME","title":{"romaji":"R"},"externalLinks":l}))["link"], "https://www.crunchyroll.com/x");
        assert!(from_media(&json!({"id":5,"type":"MANGA","title":{"romaji":"R"},"externalLinks":l}))["link"].is_null());
    }
}
