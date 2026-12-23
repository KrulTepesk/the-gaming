//! Contagem de musica e de tempo de jogo. Nao depende do Windows, entao da pra testar.
use crate::db;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Snap {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub playing: bool,
    pub pos: f64,
    /// `pos` mais o tempo que passou desde que o programa informou.
    pub agora: f64,
    pub dur: f64,
}

/// Uma musica so conta depois de 30 s ouvidos.
pub const MIN: f64 = 30.0;

struct Cur {
    key: String,
    started: i64,
    heard: f64,
    saved: f64,
    row: Option<i64>,
    last: i64,
}

#[derive(Default)]
pub struct Music {
    cur: Option<Cur>,
}

/// Limpa o que o YouTube costuma colar no nome.
pub fn clean(mut s: Snap) -> Snap {
    s.title = s.title.trim().to_string();
    let a = s.artist.trim();
    let a = a.strip_suffix(" - Topic").unwrap_or(a);
    let a = if a.len() > 4 { a.strip_suffix("VEVO").unwrap_or(a) } else { a };
    s.artist = a.trim().to_string();
    for t in [
        "(Official Video)", "(Official Music Video)", "[Official Video]", "[Official Music Video]",
        "(Official Audio)", "[Official Audio]", "(Clipe Oficial)", "[Clipe Oficial]", "(Lyrics)", "(Lyric Video)",
        "(Official Lyric Video)", "(Visualizer)", "(Áudio Oficial)", "(Video Oficial)", "(Vídeo Oficial)",
    ] {
        if let Some(i) = s.title.find(t) {
            s.title.replace_range(i..i + t.len(), "");
        }
    }
    s.title = s.title.trim().to_string();
    // "Artista - Musica" no titulo de video
    if is_browser(&s.app) && s.album.is_empty() {
        if let Some((l, r)) = s.title.clone().split_once(" - ") {
            if !l.trim().is_empty() && !r.trim().is_empty() {
                s.artist = l.trim().to_string();
                s.title = r.trim().to_string();
            }
        }
    }
    s
}

/// Pedacos do nome que o Windows da para os navegadores.
const NAVEGADORES: [&str; 11] = ["chrome", "chromium", "msedge", "firefox", "opera", "brave", "vivaldi", "thebrowsercompany", "zen.exe", "arc.exe", "youtube.com"];

pub fn is_browser(app: &str) -> bool {
    let a = app.to_lowercase();
    // o Firefox e os derivados dele aparecem como 16 letras e numeros
    NAVEGADORES.iter().any(|b| a.contains(b)) || (a.len() == 16 && a.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A mesma regra de `is_browser`, para as consultas do banco.
pub fn browser_sql(col: &str) -> String {
    let v: Vec<String> = NAVEGADORES.iter().map(|b| format!("{col} LIKE '%{b}%'")).collect();
    format!("({} OR {col} GLOB '{}')", v.join(" OR "), "[0-9A-Fa-f]".repeat(16))
}

/// Decide se o que esta tocando e musica (video longo de navegador nao e).
pub fn counts(s: &Snap, ignored: &str, long: bool) -> bool {
    if s.title.is_empty() || [&s.app, &s.title, &s.artist].iter().any(|x| x.to_lowercase().contains("crunchyroll")) {
        return false;
    }
    if ignored.split('\n').any(|x| !x.is_empty() && x == s.app) {
        return false;
    }
    !(is_browser(&s.app) && !long && (s.dur <= 0.0 || s.dur > 900.0))
}

impl Music {
    /// Chamado a cada poucos segundos. `dt` = tempo real desde a ultima chamada.
    pub fn tick(&mut self, c: &Connection, now: i64, dt: f64, snap: Option<&Snap>, game: Option<i64>) -> rusqlite::Result<()> {
        let dt = dt.clamp(0.0, 10.0); // PC suspenso nao vira horas de musica
        let s = match snap {
            Some(s) if s.playing => s,
            _ => {
                self.flush(c)?;
                if self.cur.as_ref().is_some_and(|x| now - x.last > 900) {
                    self.cur = None;
                }
                return Ok(());
            }
        };
        let key = format!("{}\u{1}{}", s.title, s.artist);
        if self.cur.as_ref().map(|x| &x.key) != Some(&key) {
            self.flush(c)?;
            self.cur = Some(Cur { key, started: now, heard: 0.0, saved: 0.0, row: None, last: now });
            return Ok(());
        }
        let cur = self.cur.as_mut().unwrap();
        cur.heard += dt;
        cur.last = now;
        if cur.row.is_none() && cur.heard >= MIN {
            c.execute(
                "INSERT INTO tracks(title,artist,album) VALUES(?1,?2,?3) ON CONFLICT(title,artist)
                 DO UPDATE SET album=CASE WHEN ?3<>'' THEN ?3 ELSE album END",
                params![s.title, s.artist, s.album],
            )?;
            let t: i64 = c.query_row("SELECT id FROM tracks WHERE title=?1 AND artist=?2", params![s.title, s.artist], |r| r.get(0))?;
            c.execute(
                "INSERT INTO listens(track,ts,seconds,app,game) VALUES(?1,?2,?3,?4,?5)",
                params![t, cur.started, cur.heard, s.app, game],
            )?;
            cur.row = Some(c.last_insert_rowid());
            cur.saved = cur.heard;
        } else if cur.heard - cur.saved >= 10.0 {
            self.flush(c)?;
        }
        // no repeat: passou da duracao, e uma nova audicao
        let cur = self.cur.as_mut().unwrap();
        if s.dur > MIN && cur.heard >= s.dur {
            self.flush(c)?;
            let cur = self.cur.as_mut().unwrap();
            cur.heard = 0.0;
            cur.saved = 0.0;
            cur.row = None;
            cur.started = now;
        }
        Ok(())
    }

    pub fn flush(&mut self, c: &Connection) -> rusqlite::Result<()> {
        if let Some(x) = self.cur.as_mut() {
            if let (Some(r), true) = (x.row, x.heard > x.saved) {
                c.execute("UPDATE listens SET seconds=?2 WHERE id=?1", params![r, x.heard])?;
                x.saved = x.heard;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Games {
    open: HashMap<i64, i64>, // item -> linha da sessao
}

impl Games {
    /// `procs`: nomes dos programas abertos, em minusculas. Devolve o jogo aberto agora.
    pub fn tick(&mut self, c: &Connection, now: i64, dt: f64, procs: &[String], steam: Option<&str>) -> rusqlite::Result<Option<i64>> {
        let dt = dt.clamp(0.0, 60.0);
        let games = db::rows(c, "SELECT id, exe, source, source_id FROM items WHERE kind='jogo' AND (COALESCE(exe,'')<>'' OR source='steam')", &[])?;
        let mut cur = None;
        let mut alive = vec![];
        for g in &games {
            let id = g["id"].as_i64().unwrap_or(0);
            let on = g["exe"].as_str().unwrap_or("").split(',').any(|e| {
                let e = e.trim().to_lowercase();
                !e.is_empty() && procs.iter().any(|p| *p == e)
            });
            let on = on || (g["source"] == "steam" && steam.is_some() && g["source_id"].as_str() == steam);
            if !on {
                continue;
            }
            alive.push(id);
            cur = cur.or(Some(id));
            if let Some(row) = self.open.get(&id) {
                c.execute("UPDATE sessions SET seconds=seconds+?2 WHERE id=?1", params![row, dt])?;
            } else {
                c.execute("INSERT INTO sessions(item,ts,seconds) VALUES(?1,?2,0)", params![id, now])?;
                self.open.insert(id, c.last_insert_rowid());
                c.execute("UPDATE items SET updated=?2, status=CASE WHEN status='quero' THEN 'andamento' ELSE status END WHERE id=?1", params![id, now])?;
            }
        }
        self.open.retain(|k, _| alive.contains(k));
        c.execute("DELETE FROM sessions WHERE seconds<60 AND ts<?1", [now - 600])?;
        Ok(cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        c
    }
    fn s(t: &str, dur: f64) -> Snap {
        Snap { title: t.into(), artist: "A".into(), app: "Spotify.exe".into(), playing: true, dur, ..Default::default() }
    }
    fn n(c: &Connection) -> (i64, f64) {
        c.query_row("SELECT COUNT(*), COALESCE(SUM(seconds),0) FROM listens", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
    }
    #[test]
    fn conta_musica() {
        let c = mem();
        let mut m = Music::default();
        let mut t = 0;
        let go = |m: &mut Music, sn: Option<&Snap>, secs: i64, t: &mut i64| {
            for _ in 0..secs / 2 {
                *t += 2;
                m.tick(&c, *t, 2.0, sn, None).unwrap();
            }
        };
        go(&mut m, Some(&s("pulei", 200.0)), 20, &mut t);
        assert_eq!(n(&c).0, 0, "pular em 20s nao conta");
        let a = s("a", 200.0);
        go(&mut m, Some(&a), 100, &mut t);
        let mut p = a.clone();
        p.playing = false;
        go(&mut m, Some(&p), 60, &mut t); // pausa nao soma
        go(&mut m, Some(&a), 60, &mut t);
        assert_eq!(n(&c).0, 1);
        go(&mut m, Some(&a), 102, &mut t); // repetiu
        go(&mut m, None, 2, &mut t);
        let (k, sec) = n(&c);
        assert_eq!(k, 2);
        assert!((sec - 260.0).abs() < 6.0, "{sec}");
        m.tick(&c, t + 30000, 30000.0, Some(&a), None).unwrap(); // voltou da suspensao
        m.flush(&c).unwrap();
        assert!(n(&c).1 < 280.0);
    }
    #[test]
    fn limpa_nome_e_filtra() {
        let y = clean(Snap { title: "Linkin Park - Numb (Official Music Video)".into(), artist: "Linkin Park".into(), app: "chrome".into(), dur: 187.0, playing: true, ..Default::default() });
        assert_eq!((y.artist.as_str(), y.title.as_str()), ("Linkin Park", "Numb"));
        assert_eq!(clean(Snap { artist: "LiSA - Topic".into(), title: "Gurenge".into(), ..Default::default() }).artist, "LiSA");
        assert!(counts(&y, "", false));
        assert!(!counts(&Snap { dur: 7200.0, ..y.clone() }, "", false));
        assert!(!counts(&Snap { dur: 0.0, ..y.clone() }, "", false));
        assert!(counts(&Snap { dur: 7200.0, ..y.clone() }, "", true));
        assert!(!counts(&y, "x\nchrome", true));
        assert!(!counts(&Snap { title: "Episódio 3 - Assista na Crunchyroll".into(), ..y.clone() }, "", true));
    }
    #[test]
    fn navegador_fora_da_lista() {
        let c = mem();
        let apps = [("Spotify.exe", false), ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", false), ("Microsoft.ZuneMusic_8wekyb3d8bbwe!App", false), ("SearchPlayer.exe", false),
            ("Chrome", true), ("MSEdge", true), ("308046B0AF4A39CB", true), ("F0DC299D809B9700", true), ("OperaSoftware.OperaGXWebBrowser.1", true), ("Brave._crx_abc", true)];
        for (i, (a, b)) in apps.iter().enumerate() {
            assert_eq!(is_browser(a), *b, "{a}");
            c.execute("INSERT INTO tracks(title,artist) VALUES(?1,'x')", [a]).unwrap();
            c.execute("INSERT INTO listens(track,ts,seconds,app) VALUES(?1,5,40,?2)", params![i as i64 + 1, a]).unwrap();
        }
        let n = || db::top_music(&c, 0, 10, 50).unwrap()["sum"]["plays"].as_i64().unwrap();
        assert_eq!(n(), 4, "video do navegador nao aparece");
        db::set_setting(&c, "navegador", "1").unwrap();
        assert_eq!(n(), 10, "nada foi apagado");
    }
    #[test]
    fn conta_jogo() {
        let c = mem();
        let id = db::save_item(&c, &serde_json::json!({"kind":"jogo","title":"LoL","exe":"League of Legends.exe"})).unwrap();
        let mut g = Games::default();
        let on = vec!["league of legends.exe".to_string()];
        for i in 0..20 {
            assert_eq!(g.tick(&c, 1000 + i * 10, 10.0, &on, None).unwrap(), Some(id));
        }
        assert_eq!(g.tick(&c, 1300, 10.0, &[], None).unwrap(), None);
        g.tick(&c, 1310, 10.0, &on, None).unwrap();
        g.tick(&c, 2500, 10.0, &[], None).unwrap();
        let (k, s): (i64, f64) = c.query_row("SELECT COUNT(*), SUM(seconds) FROM sessions", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((k, s), (1, 190.0));
        // jogo da Steam sem programa escolhido: vale o que a Steam diz
        let a = db::save_item(&c, &serde_json::json!({"kind":"jogo","title":"AION 2","source":"steam","source_id":"3393110"})).unwrap();
        assert_eq!(g.tick(&c, 2510, 10.0, &[], Some("3393110")).unwrap(), Some(a));
        assert_eq!(g.tick(&c, 2520, 10.0, &[], Some("1")).unwrap(), None);
        let st: String = c.query_row("SELECT status FROM items", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "andamento");
    }
}
