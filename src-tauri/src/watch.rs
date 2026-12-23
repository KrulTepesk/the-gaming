//! Percebe o episodio ou capitulo aberto pelo titulo das janelas e propoe marcar.
//! Os titulos sao comparados aqui mesmo e nao sao guardados.
use crate::{api::norm, db};
use regex_lite::Regex;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

fn re(i: usize) -> &'static Regex {
    static R: OnceLock<[Regex; 5]> = OnceLock::new();
    &R.get_or_init(|| {
        [
            r"(?i)\b[st](\d{1,2})\s*[:·.-]?\s*e(?:p\.?)?\s*(\d{1,4})\b",
            r"(?i)\b(?:epis[oó]dio|episode|eps?\.?|e)\s*(\d{1,4})\b",
            r"(?i)\b(?:cap[ií]tulo|chapter|chap\.?|cap\.?|ch\.?)\s*[-#]?\s*(\d{1,4}(?:[.,]\d{1,2})?)\b",
            r"(?i)(?:capitulo|chapter|chap|cap|ch)[-_/=. ]*(\d{1,4}(?:\.\d{1,2})?)(?:\D|$)",
            r"(?i)\s[-–|]\s[^-–|]*\b(?:watch on|assista na|assistir na|ver en|mira en)\s+crunchyroll.*$",
        ]
        .map(|r| Regex::new(r).unwrap())
    })[i]
}

fn num(s: &str) -> Option<f64> {
    s.replace(',', ".").parse().ok()
}

/// Numero do capitulo pelo endereco da pagina ou pelo titulo.
pub fn chapter(url: &str, title: &str) -> Option<f64> {
    let path = url.split("://").nth(1).and_then(|u| u.split_once('/')).map(|x| x.1).unwrap_or("");
    re(3).captures_iter(path).last().and_then(|c| num(&c[1])).or_else(|| re(2).captures(title).and_then(|c| num(&c[1])))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub id: i64,
    pub season: Option<i64>,
    pub num: Option<f64>,
    pub key: String,
}

/// Qual obra da estante este titulo de janela mostra?
pub fn detect(win: &str, items: &[Value]) -> Option<Hit> {
    let ler = |k: &str| matches!(k, "manga" | "manhua" | "manhwa");
    let cap = re(2).captures(win).and_then(|c| num(&c[1]));
    let se = re(0).captures(win).map(|c| (c[1].parse().ok(), num(&c[2])));
    let ep = se.and_then(|x| x.1).or_else(|| re(1).captures(win).and_then(|c| num(&c[1])));
    // na Crunchyroll o titulo traz o nome do anime e o do episodio, sem numero
    let crunchy = re(4).find(win).map(|m| &win[..m.start()]);
    if cap.is_none() && ep.is_none() && crunchy.is_none() {
        return None;
    }
    let alvo = norm(crunchy.unwrap_or(win));
    let mut best: Option<(usize, Hit)> = None;
    for i in items {
        let k = i["kind"].as_str().unwrap_or("");
        if k == "jogo" || ler(k) != (cap.is_some() && crunchy.is_none()) {
            continue;
        }
        for nome in [&i["title"], &i["alt"]] {
            let n = norm(nome.as_str().unwrap_or(""));
            let len = n.chars().count();
            let achou = len >= 3 && (alvo.starts_with(&n) || crunchy.is_none() && len >= 8 && alvo.contains(&n));
            if !achou || best.as_ref().is_some_and(|b| b.0 >= len) {
                continue;
            }
            let numero = if ler(k) { cap } else { ep };
            let resto = alvo.replacen(&n, "", 1);
            if numero.is_none() && resto.is_empty() && k != "filme" {
                continue; // pagina da serie, nao de um episodio
            }
            let season = se.and_then(|x| x.0).filter(|_| k == "serie");
            let key = match numero { Some(x) => format!("{}|{x}", season.unwrap_or(0)), None => resto };
            best = Some((len, Hit { id: i["id"].as_i64()?, season, num: numero, key }));
        }
    }
    best.map(|b| b.1)
}

struct Cur {
    secs: f64,
    last: i64,
    alvo: Option<(i64, f64)>, // (temporada, numero) que vai propor
    num: Option<f64>,
}

#[derive(Default)]
pub struct Watcher {
    cur: HashMap<(i64, String), Cur>,
}

pub const Q: &str = "SELECT id, kind, title, alt, season, progress, total, minutes, seasons, status FROM items WHERE kind<>'jogo' AND status IN ('andamento','quero','pausado')";

impl Watcher {
    /// Devolve a proposta quando a pessoa ja viu o bastante.
    pub fn tick(&mut self, c: &Connection, now: i64, dt: f64, wins: &[String]) -> Option<Value> {
        self.cur.retain(|_, v| now - v.last < 7200);
        if !wins.iter().any(|w| re(1).is_match(w) || re(2).is_match(w) || re(0).is_match(w) || re(4).is_match(w)) {
            return None;
        }
        let items = db::rows(c, Q, &[]).ok()?;
        let mut vistos = vec![];
        for w in wins {
            let Some(h) = detect(w, &items) else { continue };
            if vistos.contains(&h) {
                continue; // a mesma pagina no titulo da janela e no player
            }
            vistos.push(h.clone());
            let i = items.iter().find(|i| i["id"] == h.id)?;
            let (s, p) = (i["season"].as_i64().unwrap_or(1), i["progress"].as_f64().unwrap_or(0.0));
            let e = self.cur.entry((h.id, h.key.clone())).or_insert_with(|| {
                let alvo = match h.num {
                    Some(n) => Some((h.season.unwrap_or(s), n)),
                    None => db::next(i, 1.0).map(|x| (x.0, x.1)),
                };
                Cur { secs: 0.0, last: now, num: alvo.map(|x| x.1), alvo }
            });
            e.secs += dt.clamp(0.0, 10.0);
            e.last = now;
            *crate::discord::NAVEGADOR.lock().unwrap() = Some((h.id, e.num, std::time::Instant::now()));
            let Some((as_, an)) = e.alvo else { continue };
            let ja = (s, p) >= (as_, an);
            let mins = i["minutes"].as_f64().filter(|m| *m > 0.0);
            let falta = match i["kind"].as_str() {
                Some("manga" | "manhua" | "manhwa") => 40.0,
                Some("filme") => mins.unwrap_or(100.0) * 45.0,
                _ => (mins.unwrap_or(24.0) * 30.0).clamp(240.0, 1500.0),
            };
            let falta = std::env::var("TG_TESTE_SEG").ok().and_then(|x| x.parse().ok()).unwrap_or(falta);
            if !ja && e.secs < falta {
                continue;
            }
            e.alvo = None;
            let novo = c.execute("INSERT OR IGNORE INTO vistos(item,key) VALUES(?1,?2)", params![h.id, h.key]).unwrap_or(0) > 0;
            if ja || !novo {
                continue;
            }
            return Some(json!({"id": h.id, "season": as_, "num": an, "title": i["title"], "kind": i["kind"], "certo": h.num.is_some(), "k": format!("{}-{now}", h.id)}));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn it() -> Vec<Value> {
        vec![
            json!({"id":1,"kind":"anime","title":"86 EIGHTY-SIX","alt":"86","season":1,"progress":3,"minutes":24}),
            json!({"id":2,"kind":"anime","title":"ONE PIECE","season":1,"progress":100}),
            json!({"id":3,"kind":"manga","title":"One Piece","season":1,"progress":1000}),
            json!({"id":4,"kind":"manhua","title":"Tales of Demons and Gods","alt":"Yaoshenji","season":1,"progress":400}),
            json!({"id":5,"kind":"serie","title":"Severance","season":2,"progress":1}),
            json!({"id":6,"kind":"anime","title":"Frieren: Beyond Journey's End","season":1,"progress":0}),
        ]
    }
    fn d(w: &str) -> Option<(i64, Option<f64>)> {
        detect(w, &it()).map(|h| (h.id, h.num))
    }
    #[test]
    fn reconhece() {
        assert_eq!(d("86 EIGHTY-SIX Undertaker - Assista na Crunchyroll - Google Chrome"), Some((1, None)));
        assert_eq!(d("86 EIGHTY-SIX Undertaker - Watch on Crunchyroll — Mozilla Firefox"), Some((1, None)));
        assert_eq!(d("Watch 86 EIGHTY-SIX - Crunchyroll"), None, "pagina da serie");
        assert_eq!(d("Crunchyroll - Assista a Animes, Jogue Games e Compre Online"), None);
        assert_eq!(d("Assistir One Piece Episódio 1100 Online - Site"), Some((2, Some(1100.0))));
        assert_eq!(d("Chapter 1101 - One Piece - MangaDex"), Some((3, Some(1101.0))));
        assert_eq!(d("Tales of Demons and Gods Capítulo 412.5 - Site"), Some((4, Some(412.5))));
        assert_eq!(d("Severance S2:E4 Woe's Hollow"), Some((5, Some(4.0))));
        assert_eq!(detect("Severance S2:E4", &it()).unwrap().season, Some(2));
        assert_eq!(d("Planilha cap. 3 - Excel"), None);
        assert_eq!(d("Frieren"), None);
    }
    #[test]
    fn endereco() {
        assert_eq!(chapter("https://x.com/manga/tales/capitulo-412/", ""), Some(412.0));
        assert_eq!(chapter("https://x.com/title/chapter_12.5", ""), Some(12.5));
        assert_eq!(chapter("https://x.com/read?ch=7", ""), Some(7.0));
        assert_eq!(chapter("https://chapter11.com/manga/x", "X Capítulo 9"), Some(9.0));
        assert_eq!(chapter("https://x.com/manga/tales/", "Tales"), None);
    }
    #[test]
    fn propoe_uma_vez() {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        let id = db::save_item(&c, &json!({"kind":"anime","title":"86 EIGHTY-SIX","status":"andamento","progress":3,"total":11,"minutes":24})).unwrap();
        let w = |ep: &str| vec![format!("86 EIGHTY-SIX {ep} - Assista na Crunchyroll - Google Chrome")];
        let mut x = Watcher::default();
        let mut t = 0;
        let mut go = |x: &mut Watcher, n: i64, w: &[String]| {
            for _ in 0..n / 4 {
                t += 4;
                if let Some(v) = x.tick(&c, t, 4.0, w) {
                    return Some(v);
                }
            }
            None
        };
        assert!(go(&mut x, 700, &w("A")).is_none(), "cedo demais");
        let v = go(&mut x, 60, &w("A")).unwrap();
        assert_eq!((v["num"].as_f64(), v["certo"].as_bool()), (Some(4.0), Some(false)));
        assert!(go(&mut x, 2000, &w("A")).is_none(), "nao pergunta de novo");
        db::mark(&c, id, 1, 4.0).unwrap();
        assert!(go(&mut x, 300, &w("B")).is_none());
        db::mark(&c, id, 1, 5.0).unwrap(); // marcou na mao enquanto via
        assert!(go(&mut x, 2000, &w("B")).is_none(), "ja marcado na mao");
        assert_eq!(go(&mut x, 800, &w("C")).unwrap()["num"], json!(6.0));
    }
}
