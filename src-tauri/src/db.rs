//! Banco local (SQLite) e contas em cima dele.
use rusqlite::{params, types::ValueRef, Connection, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const TABLES: [&str; 14] = [
    "items", "events", "schedule", "tracks", "covers", "listens", "sessions", "tasks", "metas", "settings", "clips", "notas", "listas", "na_lista",
];

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// O app ja se chamou Toca: traz a estante de la na primeira vez.
pub fn migrate(old: &Path, new: &Path) -> bool {
    if new.exists() || !old.exists() {
        return false;
    }
    let ok = Connection::open(old).and_then(|c| c.execute("VACUUM INTO ?1", [new.display().to_string()])).is_ok();
    if !ok {
        let _ = std::fs::remove_file(new);
    }
    ok
}

pub fn open(path: &Path) -> Result<Connection> {
    let c = Connection::open(path)?;
    init(&c)?;
    Ok(c)
}

pub fn init(c: &Connection) -> Result<()> {
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;
        CREATE TABLE IF NOT EXISTS items(
          id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, alt TEXT, cover TEXT,
          status TEXT NOT NULL DEFAULT 'quero', season INTEGER NOT NULL DEFAULT 1,
          progress REAL NOT NULL DEFAULT 0, total REAL, score REAL, link TEXT, notes TEXT,
          genres TEXT, minutes INTEGER, fav INTEGER NOT NULL DEFAULT 0,
          source TEXT, source_id TEXT, md_id TEXT, seasons TEXT,
          latest_s INTEGER, latest REAL, exe TEXT,
          created INTEGER NOT NULL, updated INTEGER NOT NULL, finished INTEGER);
        CREATE UNIQUE INDEX IF NOT EXISTS items_src ON items(source, source_id) WHERE source IS NOT NULL;
        CREATE TABLE IF NOT EXISTS events(
          id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
          ts INTEGER NOT NULL, amount REAL NOT NULL);
        CREATE INDEX IF NOT EXISTS events_ts ON events(ts);
        CREATE TABLE IF NOT EXISTS schedule(
          item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
          season INTEGER NOT NULL DEFAULT 1, num REAL NOT NULL, at INTEGER NOT NULL,
          notified INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(item, season, num));
        CREATE TABLE IF NOT EXISTS tracks(
          id INTEGER PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT,
          cover TEXT, hidden INTEGER NOT NULL DEFAULT 0, UNIQUE(title, artist));
        CREATE TABLE IF NOT EXISTS covers(key TEXT PRIMARY KEY, data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS listens(
          id INTEGER PRIMARY KEY, track INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
          ts INTEGER NOT NULL, seconds REAL NOT NULL, app TEXT,
          game INTEGER REFERENCES items(id) ON DELETE SET NULL);
        CREATE INDEX IF NOT EXISTS listens_ts ON listens(ts);
        CREATE TABLE IF NOT EXISTS sessions(
          id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
          ts INTEGER NOT NULL, seconds REAL NOT NULL);
        CREATE INDEX IF NOT EXISTS sessions_ts ON sessions(ts);
        CREATE INDEX IF NOT EXISTS sessions_item ON sessions(item, seconds);
        CREATE INDEX IF NOT EXISTS events_item ON events(item);
        CREATE INDEX IF NOT EXISTS listens_app ON listens(app);
        CREATE INDEX IF NOT EXISTS listens_track ON listens(track);
        CREATE TABLE IF NOT EXISTS tasks(
          id INTEGER PRIMARY KEY, item INTEGER REFERENCES items(id) ON DELETE CASCADE,
          name TEXT NOT NULL, period TEXT NOT NULL DEFAULT 'dia', done INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS vistos(item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, key TEXT NOT NULL, PRIMARY KEY(item,key));
        CREATE TABLE IF NOT EXISTS metas(id INTEGER PRIMARY KEY, tipo TEXT NOT NULL, valor REAL NOT NULL, periodo TEXT NOT NULL, avisado TEXT);
        CREATE TABLE IF NOT EXISTS mal_fila(item INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS ofertas(key TEXT PRIMARY KEY, tipo TEXT NOT NULL, title TEXT NOT NULL, texto TEXT, url TEXT, img TEXT, fim INTEGER, avisado INTEGER NOT NULL DEFAULT 0, ativa INTEGER NOT NULL DEFAULT 1);
        CREATE TABLE IF NOT EXISTS videos(path TEXT PRIMARY KEY, item INTEGER, pos REAL NOT NULL DEFAULT 0, dur REAL NOT NULL DEFAULT 0, visto INTEGER NOT NULL DEFAULT 0, ts INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS continua(id TEXT PRIMARY KEY, de INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, dados TEXT NOT NULL, estado TEXT NOT NULL, quando INTEGER, dia INTEGER NOT NULL DEFAULT 0, avisar INTEGER NOT NULL DEFAULT 0, ignora INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS clips(key TEXT PRIMARY KEY, nome TEXT, fav INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS achados(path TEXT PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, raiz TEXT NOT NULL, ts INTEGER NOT NULL, novo INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS achados_item ON achados(item);
        CREATE TABLE IF NOT EXISTS notas(item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, temp INTEGER NOT NULL DEFAULT 1, num REAL NOT NULL, nota REAL NOT NULL, ts INTEGER NOT NULL, PRIMARY KEY(item,temp,num));
        CREATE TABLE IF NOT EXISTS listas(id INTEGER PRIMARY KEY, nome TEXT NOT NULL, ts INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS na_lista(lista INTEGER NOT NULL REFERENCES listas(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, ts INTEGER NOT NULL, PRIMARY KEY(lista,item));
        CREATE TABLE IF NOT EXISTS aberturas(id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, path TEXT NOT NULL, marcas TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS abertura_em(path TEXT PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, quais TEXT NOT NULL, de REAL NOT NULL, ate REAL NOT NULL);
        CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);",
    )?;
    // colunas que chegaram depois da 0.1.0
    for (col, ty) in [("icon", "TEXT"), ("img_try", "INTEGER NOT NULL DEFAULT 0"), ("mal_id", "TEXT"), ("base", "REAL NOT NULL DEFAULT 0"), ("last_url", "TEXT"), ("local", "TEXT"), ("abre", "TEXT"), ("junto", "TEXT")] {
        let has: bool = c.query_row("SELECT COUNT(*) FROM pragma_table_info('items') WHERE name=?1", [col], |r| r.get(0))?;
        if !has {
            c.execute(&format!("ALTER TABLE items ADD COLUMN {col} {ty}"), [])?;
        }
    }
    if !c.query_row("SELECT COUNT(*) FROM pragma_table_info('metas') WHERE name='item'", [], |r| r.get::<_, bool>(0))? {
        c.execute("ALTER TABLE metas ADD COLUMN item INTEGER REFERENCES items(id) ON DELETE CASCADE", [])?;
    }
    // de onde veio o clipe que o app gravou: manual, auto ou talvez
    if !c.query_row("SELECT COUNT(*) FROM pragma_table_info('clips') WHERE name='tipo'", [], |r| r.get::<_, bool>(0))? {
        c.execute("ALTER TABLE clips ADD COLUMN tipo TEXT", [])?;
    }
    // como estava antes de cada marca, para poder voltar
    if !c.query_row("SELECT COUNT(*) FROM pragma_table_info('events') WHERE name='antes'", [], |r| r.get::<_, bool>(0))? {
        c.execute_batch("ALTER TABLE events ADD COLUMN antes TEXT; ALTER TABLE events ADD COLUMN depois TEXT")?;
    }
    // ate a 0.6.3, salvar a ficha punha https:// na frente do link da Epic e da Battle.net
    c.execute("UPDATE items SET link=substr(link,9) WHERE link LIKE 'https://com.epicgames.launcher://%' OR link LIKE 'https://battlenet://%'", [])?;
    // o que conta como musica: o navegador so entra se a pessoa ligar em Ajustes
    c.execute_batch(&format!(
        "DROP VIEW IF EXISTS temp.ouvidas;
         CREATE TEMP VIEW ouvidas AS SELECT * FROM main.listens
         WHERE COALESCE((SELECT v FROM main.settings WHERE k='navegador'),'0')='1' OR app IS NULL
            OR app NOT IN (SELECT a FROM (SELECT DISTINCT app AS a FROM main.listens WHERE app IS NOT NULL) WHERE {});",
        crate::tracker::browser_sql("a")
    ))?;
    Ok(())
}

/// Roda uma consulta e devolve as linhas como objetos JSON.
pub fn rows(c: &Connection, sql: &str, p: &[&dyn rusqlite::ToSql]) -> Result<Vec<Value>> {
    let mut st = c.prepare_cached(sql)?;
    let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
    let mut q = st.query(p)?;
    let mut out = vec![];
    while let Some(r) = q.next()? {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => json!(x),
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                ValueRef::Blob(_) => Value::Null,
            };
            m.insert(n.clone(), v);
        }
        out.push(Value::Object(m));
    }
    Ok(out)
}

pub fn setting(c: &Connection, k: &str) -> Option<String> {
    c.query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).ok()
}

pub fn set_setting(c: &Connection, k: &str, v: &str) -> Result<()> {
    c.execute("INSERT INTO settings(k,v) VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", [k, v])?;
    Ok(())
}

fn to_sql(v: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as S;
    match v {
        Value::Null => S::Null,
        Value::Bool(b) => S::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(S::Integer).unwrap_or_else(|| S::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => S::Text(s.clone()),
        o => S::Text(o.to_string()),
    }
}

const EDITABLE: [&str; 23] = [
    "kind", "title", "alt", "cover", "status", "season", "progress", "total", "score", "link",
    "notes", "genres", "minutes", "fav", "source", "source_id", "seasons", "latest", "latest_s", "exe", "icon", "mal_id", "local",
];

/// Cria (sem id) ou altera (com id) um item. So mexe nos campos enviados.
pub fn save_item(c: &Connection, it: &Value) -> std::result::Result<i64, String> {
    let e = |x: rusqlite::Error| match &x {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            "Esse já está na sua estante.".to_string()
        }
        _ => x.to_string(),
    };
    let t = now();
    let cols: Vec<&str> = EDITABLE.iter().copied().filter(|k| it.get(*k).is_some()).collect();
    let mut vals: Vec<rusqlite::types::Value> = cols.iter().map(|k| to_sql(&it[*k])).collect();
    let id = if let Some(id) = it["id"].as_i64() {
        if cols.is_empty() {
            return Ok(id);
        }
        let set: Vec<String> = cols.iter().enumerate().map(|(i, k)| format!("{k}=?{}", i + 1)).collect();
        vals.push(t.into());
        vals.push(id.into());
        let n = vals.len();
        c.execute(
            &format!("UPDATE items SET {}, updated=?{} WHERE id=?{}", set.join(","), n - 1, n),
            rusqlite::params_from_iter(vals),
        )
        .map_err(e)?;
        id
    } else {
        if it["title"].as_str().unwrap_or("").trim().is_empty() {
            return Err("Falta o título.".into());
        }
        let ph: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
        c.execute(
            &format!("INSERT INTO items({},created,updated) VALUES({},{t},{t})", cols.join(","), ph.join(",")),
            rusqlite::params_from_iter(vals),
        )
        .map_err(e)?;
        c.last_insert_rowid()
    };
    // guarda a data em que terminou (e limpa se voltou atras)
    c.execute(
        "UPDATE items SET finished=CASE WHEN status='completo' THEN COALESCE(finished,?2) ELSE NULL END WHERE id=?1",
        params![id, t],
    )
    .map_err(e)?;
    Ok(id)
}

/// Guarda uma lista vinda do AniList ou do MyAnimeList. O que ja esta na estante nao muda.
/// Devolve quantos entraram.
pub fn import_list(c: &mut Connection, list: &[Value]) -> std::result::Result<usize, String> {
    let e = |x: rusqlite::Error| x.to_string();
    let tx = c.transaction().map_err(e)?;
    let mut novos = 0;
    for i in list {
        // 0 = terminou, mas nao se sabe quando: assim nao conta como terminado este ano
        let fim = i["finished"].as_i64().unwrap_or(0);
        match save_item(&tx, i) {
            Ok(id) => {
                novos += 1;
                tx.execute("UPDATE items SET finished=?2 WHERE id=?1 AND status='completo'", params![id, fim]).map_err(e)?;
            }
            Err(_) => {
                // ate a 0.2.0, o importado como completo ficava com a data do dia da importacao
                tx.execute(
                    "UPDATE items SET mal_id=COALESCE(mal_id,?3), finished=CASE WHEN status='completo' AND ABS(COALESCE(finished,0)-created)<=5 THEN ?4 ELSE finished END
                     WHERE source=?1 AND source_id=?2",
                    params![i["source"].as_str(), i["source_id"].as_str(), i["mal_id"].as_str(), fim],
                ).map_err(e)?;
            }
        }
    }
    tx.commit().map_err(e)?;
    Ok(novos)
}

/// Avanca/volta o progresso e registra no historico.
pub fn bump(c: &Connection, id: i64, season: i64, progress: f64, amount: f64, status: &str) -> std::result::Result<(), String> {
    let antes = estado(c, id);
    save_item(c, &json!({"id": id, "season": season, "progress": progress, "status": status}))?;
    if amount != 0.0 {
        c.execute("INSERT INTO events(item,ts,amount,antes,depois) VALUES(?1,?2,?3,?4,?5)", params![id, now(), amount, antes, estado(c, id)])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn estado(c: &Connection, id: i64) -> Option<String> {
    rows(c, "SELECT season, progress, status FROM items WHERE id=?1", &[&id]).ok()?.first().map(|x| x.to_string())
}

/// As ultimas marcas, das mais novas para as mais antigas.
pub fn historico(c: &Connection) -> Result<Vec<Value>> {
    let mut l = rows(c, "SELECT e.id, e.item, e.ts, e.amount, e.antes, e.depois, i.title, i.kind, i.cover FROM events e JOIN items i ON i.id=e.item WHERE e.antes IS NOT NULL ORDER BY e.id DESC LIMIT 200", &[])?;
    for x in &mut l {
        for k in ["antes", "depois"] {
            x[k] = x[k].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
        }
    }
    Ok(l)
}

/// Volta a obra para como estava antes da marca `ev` (ou da ultima). As marcas dela feitas depois saem junto.
pub fn desfaz(c: &mut Connection, item: i64, ev: Option<i64>) -> std::result::Result<Value, String> {
    let t = c.transaction().map_err(|e| e.to_string())?;
    let (id, antes): (i64, String) = t.query_row("SELECT id, antes FROM events WHERE item=?1 AND antes IS NOT NULL AND (?2 IS NULL OR id=?2) ORDER BY id DESC LIMIT 1", params![item, ev], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| "Essa marca não está mais no histórico.")?;
    let mut v: Value = serde_json::from_str(&antes).map_err(|e| e.to_string())?;
    v["id"] = json!(item);
    save_item(&t, &v)?;
    t.execute("DELETE FROM events WHERE item=?1 AND id>=?2", params![item, id]).map_err(|e| e.to_string())?;
    t.commit().map_err(|e| e.to_string())?;
    Ok(v)
}

/* ---------- notas dos episodios ---------- */

/// `nota` nula tira. A nota de um filme e a propria nota da obra.
pub fn da_nota(c: &Connection, item: i64, temp: i64, num: f64, nota: Option<f64>) -> std::result::Result<(), String> {
    let e = |x: rusqlite::Error| x.to_string();
    let k: String = c.query_row("SELECT kind FROM items WHERE id=?1", [item], |r| r.get(0)).map_err(|_| "Essa obra saiu da estante.")?;
    if nota.is_some_and(|n| !(0.0..=10.0).contains(&n)) {
        return Err("A nota vai de 0 a 10.".into());
    }
    if k == "filme" {
        c.execute("UPDATE items SET score=?2 WHERE id=?1", params![item, nota]).map_err(e)?;
        return Ok(());
    }
    // so serie separa por temporada: os outros sempre usam a 1
    let temp = if k == "serie" { temp } else { 1 };
    match nota {
        Some(n) => c.execute("INSERT INTO notas(item,temp,num,nota,ts) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(item,temp,num) DO UPDATE SET nota=?4, ts=?5", params![item, temp, num, n, now()]),
        None => c.execute("DELETE FROM notas WHERE item=?1 AND temp=?2 AND num=?3", params![item, temp, num]),
    }.map(|_| ()).map_err(e)
}

/// Este episodio ainda nao tem nota? Devolve o que a pergunta precisa mostrar.
pub fn falta_nota(c: &Connection, item: i64, temp: Option<i64>, num: f64) -> Option<Value> {
    let i = rows(c, "SELECT kind, title, season, score FROM items WHERE id=?1", &[&item]).ok()?.pop()?;
    let k = i["kind"].as_str()?.to_string();
    let t = if k == "serie" { temp.or(i["season"].as_i64()).unwrap_or(1) } else { 1 };
    let tem = match k.as_str() {
        "filme" => !i["score"].is_null(),
        "anime" | "serie" => c.query_row("SELECT 1 FROM notas WHERE item=?1 AND temp=?2 AND num=?3", params![item, t, num], |_| Ok(())).is_ok(),
        _ => true,
    };
    (!tem).then(|| json!({"id": item, "kind": k, "title": i["title"], "temp": t, "num": num, "k": format!("n{item}-{t}-{num}")}))
}

/// Proximo passo de um item: (temporada, numero, quanto conta, situacao). `d` = 1 ou -1.
pub fn next(i: &Value, d: f64) -> Option<(i64, f64, f64, String)> {
    let (mut s, p) = (i["season"].as_i64().unwrap_or(1), i["progress"].as_f64().unwrap_or(0.0));
    let mut st = i["status"].as_str().unwrap_or("andamento").to_string();
    if d < 0.0 {
        return (p >= 1.0).then(|| (s, p - 1.0, -1.0, if st == "completo" { "andamento".into() } else { st }));
    }
    if st == "quero" || st == "pausado" {
        st = "andamento".into();
    }
    if i["kind"] == "filme" {
        return (p < 1.0).then(|| (s, 1.0, 1.0, "completo".into()));
    }
    let mut n = p.floor() + 1.0;
    if i["kind"] == "serie" {
        let t: Value = serde_json::from_str(i["seasons"].as_str().unwrap_or("{}")).unwrap_or_default();
        if t[s.to_string()].as_f64().is_some_and(|m| m > 0.0 && n > m) {
            t[(s + 1).to_string()].as_f64()?;
            (s, n) = (s + 1, 1.0);
            return Some((s, n, 1.0, st));
        }
    } else if let Some(t) = i["total"].as_f64().filter(|t| *t > 0.0) {
        if p >= t {
            return None;
        }
        if n >= t {
            (n, st) = (t, "completo".into());
        }
    }
    Some((s, n, n - p, st))
}

/// Marca ate o numero dado (vindo da deteccao, do leitor ou do celular).
pub fn mark(c: &Connection, id: i64, season: i64, num: f64) -> std::result::Result<(), String> {
    let l = rows(c, "SELECT kind, season, progress, total, status FROM items WHERE id=?1", &[&id]).map_err(|e| e.to_string())?;
    let i = l.first().ok_or("Essa obra saiu da estante.")?;
    let p = i["progress"].as_f64().unwrap_or(0.0);
    let amount = if i["kind"] == "serie" && i["season"].as_i64() != Some(season) { num } else { num - p };
    let fim = i["kind"] == "filme" || i["kind"] != "serie" && i["total"].as_f64().is_some_and(|t| t > 0.0 && num >= t);
    bump(c, id, season, num, amount, if fim { "completo" } else { "andamento" })
}

/// Inicio do periodo da meta em segundos (semana comeca na segunda).
pub fn period_start(c: &Connection, p: &str) -> i64 {
    let sql = if p == "dia" {
        // o dia vira as 5 da manha: quem joga de madrugada ainda esta no mesmo dia
        "SELECT CAST(strftime('%s','now','localtime','-5 hours','start of day','+5 hours','utc') AS INTEGER)"
    } else if p == "mes" {
        "SELECT CAST(strftime('%s','now','localtime','start of month','utc') AS INTEGER)"
    } else {
        "SELECT CAST(strftime('%s','now','localtime','start of day','weekday 0','-6 days','utc') AS INTEGER)"
    };
    c.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

/// Metas com o andamento do periodo atual.
pub fn metas(c: &Connection) -> Result<Vec<Value>> {
    let mut l = rows(c, "SELECT m.*, i.title AS jogo FROM metas m LEFT JOIN items i ON i.id=m.item ORDER BY m.id", &[])?;
    for m in &mut l {
        let de = period_start(c, m["periodo"].as_str().unwrap_or("semana"));
        let sql = match m["tipo"].as_str().unwrap_or("") {
            "ep" => "SELECT SUM(e.amount) FROM events e JOIN items i ON i.id=e.item WHERE e.ts>=?1 AND i.kind IN ('anime','serie','filme')",
            "cap" => "SELECT SUM(e.amount) FROM events e JOIN items i ON i.id=e.item WHERE e.ts>=?1 AND i.kind IN ('manga','manhua','manhwa')",
            // a sessao que comecou antes da virada conta so a parte de depois
            _ => "SELECT SUM(MIN(seconds, ts+seconds-?1))/3600.0 FROM sessions WHERE ts+seconds>?1 AND (?2 IS NULL OR item=?2)",
        };
        let j = m["item"].as_i64();
        let mut st = c.prepare_cached(sql)?;
        let v: f64 = if st.parameter_count() == 2 { st.query_row(params![de, j], |r| r.get::<_, Option<f64>>(0)) } else { st.query_row([de], |r| r.get::<_, Option<f64>>(0)) }?.unwrap_or(0.0).max(0.0);
        m["feito"] = json!(v);
        m["de"] = json!(de);
    }
    Ok(l)
}

/// Avisos de meta batida ou limite passado, uma vez por periodo.
pub fn metas_due(c: &Connection) -> Vec<(String, String)> {
    let mut out = vec![];
    for m in metas(c).unwrap_or_default() {
        let (v, f) = (m["valor"].as_f64().unwrap_or(0.0), m["feito"].as_f64().unwrap_or(0.0));
        let de = m["de"].to_string();
        if v <= 0.0 || f < v || m["avisado"].as_str() == Some(de.as_str()) {
            continue;
        }
        let _ = c.execute("UPDATE metas SET avisado=?2 WHERE id=?1", params![m["id"].as_i64(), de]);
        let p = match m["periodo"].as_str() { Some("mes") => "no mês", Some("dia") => "hoje", _ => "na semana" };
        let un = |a: &'static str, b: &'static str| if v == 1.0 { a } else { b };
        let hs = if v == 0.5 { "meia hora".to_string() } else { format!("{} {}", v.to_string().replace('.', ","), un("hora", "horas")) };
        out.push(match m["tipo"].as_str().unwrap_or("") {
            "limite" if !m["jogo"].is_null() => (m["jogo"].as_str().unwrap_or("").into(), format!("Você passou de {hs} {p}.")),
            "limite" => ("Limite de jogo".into(), format!("Você passou de {hs} {p}.")),
            "ep" => ("Meta batida!".into(), format!("{v} {} {p}.", un("episódio", "episódios"))),
            "cap" => ("Meta batida!".into(), format!("{v} {} {p}.", un("capítulo", "capítulos"))),
            _ => ("Meta batida!".into(), format!("{v} {} de jogo {p}.", un("hora", "horas"))),
        });
    }
    out
}

pub fn top_music(c: &Connection, from: i64, to: i64, limit: i64) -> Result<Value> {
    let p: &[&dyn rusqlite::ToSql] = &[&from, &to, &limit];
    let w = "FROM ouvidas l JOIN tracks t ON t.id=l.track LEFT JOIN covers c ON c.key=t.cover
             WHERE t.hidden=0 AND l.ts>=?1 AND l.ts<?2";
    Ok(json!({
        "tracks": rows(c, &format!("SELECT t.id, t.title, t.artist, t.album, c.data AS cover, COUNT(*) AS plays, SUM(l.seconds) AS seconds {w} GROUP BY t.id ORDER BY plays DESC, seconds DESC LIMIT ?3"), p)?,
        "artists": rows(c, &format!("SELECT t.artist, COALESCE((SELECT NULLIF(data,'') FROM covers WHERE key='artista|'||t.artist), MAX(c.data)) AS cover, COUNT(*) AS plays, SUM(l.seconds) AS seconds {w} AND t.artist<>'' GROUP BY t.artist ORDER BY plays DESC, seconds DESC LIMIT ?3"), p)?,
        "albums": rows(c, &format!("SELECT t.album, t.artist, COALESCE((SELECT NULLIF(data,'') FROM covers WHERE key='album|'||t.artist||'|'||t.album), MAX(c.data)) AS cover, COUNT(*) AS plays, SUM(l.seconds) AS seconds {w} AND COALESCE(t.album,'')<>'' GROUP BY t.album, t.artist ORDER BY plays DESC, seconds DESC LIMIT ?3"), p)?,
        "sum": rows(c, &format!("SELECT COUNT(*) AS plays, COALESCE(SUM(l.seconds),0) AS seconds, COUNT(DISTINCT t.id) AS tracks, COUNT(DISTINCT t.artist) AS artists {w} AND ?3>0"), p)?[0],
    }))
}

pub fn stats(c: &Connection, from: i64, to: i64) -> Result<Value> {
    let p: &[&dyn rusqlite::ToSql] = &[&from, &to];
    Ok(json!({
        "items": rows(c, "SELECT i.id, i.kind, i.title, i.cover, i.genres, i.minutes, i.score, SUM(e.amount) AS n
            FROM events e JOIN items i ON i.id=e.item WHERE e.ts>=?1 AND e.ts<?2 GROUP BY i.id HAVING n>0 ORDER BY n DESC", p)?,
        // soma antes de juntar: com o JOIN primeiro, cada sessao arrastava a imagem do jogo
        "games": rows(c, "SELECT i.id, i.kind, i.title, COALESCE(i.cover, i.icon) AS cover, i.genres, s.seconds, s.n
            FROM (SELECT item, SUM(seconds) AS seconds, COUNT(*) AS n FROM sessions WHERE ts>=?1 AND ts<?2 GROUP BY item) s JOIN items i ON i.id=s.item ORDER BY s.seconds DESC", p)?,
        "finished": rows(c, "SELECT id, kind, title, cover, score FROM items WHERE finished>=?1 AND finished<?2 ORDER BY COALESCE(score,0) DESC", p)?,
        "months": rows(c, "SELECT m, SUM(ep) AS ep, SUM(cap) AS cap, SUM(jogo) AS jogo, SUM(musica) AS musica FROM (
            SELECT strftime('%Y-%m', e.ts,'unixepoch','localtime') AS m,
                   CASE WHEN i.kind IN ('anime','serie','filme') THEN e.amount ELSE 0 END AS ep,
                   CASE WHEN i.kind IN ('manga','manhua','manhwa') THEN e.amount ELSE 0 END AS cap, 0 AS jogo, 0 AS musica
              FROM events e JOIN items i ON i.id=e.item WHERE e.ts>=?1 AND e.ts<?2
            UNION ALL SELECT strftime('%Y-%m', ts,'unixepoch','localtime'),0,0,seconds,0 FROM sessions WHERE ts>=?1 AND ts<?2
            UNION ALL SELECT strftime('%Y-%m', l.ts,'unixepoch','localtime'),0,0,0,l.seconds FROM ouvidas l JOIN tracks t ON t.id=l.track WHERE t.hidden=0 AND l.ts>=?1 AND l.ts<?2
            ) GROUP BY m ORDER BY m", p)?,
        "days": rows(c, "SELECT COUNT(*) AS n FROM (
            SELECT date(ts,'unixepoch','localtime') AS d FROM events WHERE ts>=?1 AND ts<?2
            UNION SELECT date(ts,'unixepoch','localtime') FROM sessions WHERE ts>=?1 AND ts<?2)", p)?[0]["n"],
        "game_music": rows(c, "SELECT i.title AS game, t.artist, COUNT(*) AS plays FROM ouvidas l JOIN tracks t ON t.id=l.track JOIN items i ON i.id=l.game
            WHERE t.hidden=0 AND l.ts>=?1 AND l.ts<?2 AND t.artist<>'' GROUP BY i.id, t.artist ORDER BY plays DESC LIMIT 12", p)?,
        "music": top_music(c, from, to, 5)?,
    }))
}

/// Tudo da pagina de um jogo: sessoes das ultimas semanas e as musicas que tocaram nele.
pub fn jogo(c: &Connection, id: i64) -> Result<Value> {
    let de = now() - 90 * 86400;
    Ok(json!({
        "sessoes": rows(c, "SELECT ts, seconds FROM sessions WHERE item=?1 AND ts>=?2 AND seconds>=60 ORDER BY ts DESC", &[&id, &de])?,
        "vezes": rows(c, "SELECT COUNT(*) AS n, MAX(ts+seconds) AS ultima FROM sessions WHERE item=?1 AND seconds>=60", &[&id])?[0],
        "musicas": rows(c, "SELECT t.id, t.title, t.artist, cv.data AS cover, COUNT(*) AS plays FROM ouvidas l JOIN tracks t ON t.id=l.track LEFT JOIN covers cv ON cv.key=t.cover
            WHERE l.game=?1 AND t.hidden=0 GROUP BY t.id ORDER BY plays DESC, MAX(l.ts) DESC LIMIT 5", &[&id])?,
    }))
}

/// Troca a imagem de um item, musica, artista ou album. `None` volta para a automatica.
pub fn set_image(c: &Connection, tipo: &str, id: i64, chave: &str, url: Option<&str>) -> std::result::Result<(), String> {
    let e = |x: rusqlite::Error| x.to_string();
    if let Some(u) = url {
        if !(u.starts_with("https://") || u.starts_with("data:image/")) || u.len() > 3_000_000 {
            return Err("Use uma imagem do computador ou um endereço que comece com https://".into());
        }
    }
    if tipo == "item" {
        c.execute("UPDATE items SET cover=?2, img_try=0 WHERE id=?1", params![id, url]).map_err(e)?;
        return Ok(());
    }
    let key = match tipo {
        "musica" => format!("m|{id}"),
        "artista" | "album" => format!("{tipo}|{chave}"),
        _ => return Err("Tipo de imagem desconhecido.".into()),
    };
    match url {
        Some(u) => c.execute("INSERT INTO covers(key,data) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET data=?2", params![key, u]).map_err(e)?,
        None => c.execute("DELETE FROM covers WHERE key=?1", [&key]).map_err(e)?,
    };
    if tipo == "musica" {
        c.execute("UPDATE tracks SET cover=?2 WHERE id=?1", params![id, url.map(|_| key)]).map_err(e)?;
    }
    Ok(())
}

pub fn export(c: &Connection) -> Result<Value> {
    let mut m = Map::new();
    m.insert("thegaming".into(), json!(1));
    for t in TABLES {
        // o segredo do celular nao vai para a copia de seguranca
        let f = if t == "settings" { " WHERE k NOT IN ('tel_token','mal_nome')" } else { "" };
        m.insert(t.into(), json!(rows(c, &format!("SELECT * FROM {t}{f}"), &[])?));
    }
    Ok(Value::Object(m))
}

/// Troca tudo pelo conteudo do backup. Se algo falhar, nada muda.
pub fn import(c: &mut Connection, data: &Value) -> std::result::Result<(), String> {
    if (data["thegaming"].as_i64() != Some(1) && data["toca"].as_i64() != Some(1)) || !data["items"].is_array() {
        return Err("Esse arquivo não é um backup do Tsuzuku.".into());
    }
    let e = |x: rusqlite::Error| format!("Backup com problema, nada foi alterado: {x}");
    let tx = c.transaction().map_err(e)?;
    for t in TABLES.iter().rev() {
        tx.execute(&format!("DELETE FROM {t}"), []).map_err(e)?;
    }
    for t in TABLES {
        let cols: Vec<String> = rows(&tx, &format!("SELECT name FROM pragma_table_info('{t}')"), &[])
            .map_err(e)?
            .iter()
            .map(|r| r["name"].as_str().unwrap_or("").to_string())
            .collect();
        for r in data[t].as_array().unwrap_or(&vec![]) {
            let o = match r.as_object() {
                Some(o) => o,
                None => continue,
            };
            let ks: Vec<&String> = cols.iter().filter(|k| o.contains_key(*k)).collect();
            let sql = format!(
                "INSERT INTO {t}({}) VALUES({})",
                ks.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","),
                (1..=ks.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",")
            );
            tx.execute(&sql, rusqlite::params_from_iter(ks.iter().map(|k| to_sql(&o[*k])))).map_err(e)?;
        }
    }
    tx.commit().map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        c
    }
    #[test]
    fn item_progresso_e_fim() {
        let c = mem();
        let id = save_item(&c, &json!({"kind":"anime","title":"X","source":"anilist","source_id":"1","status":"andamento"})).unwrap();
        assert!(save_item(&c, &json!({"kind":"anime","title":"X","source":"anilist","source_id":"1"})).unwrap_err().contains("estante"));
        assert!(save_item(&c, &json!({"kind":"anime","title":" "})).is_err());
        bump(&c, id, 1, 3.0, 3.0, "andamento").unwrap();
        bump(&c, id, 1, 2.0, -1.0, "andamento").unwrap();
        let s = stats(&c, 0, now() + 10).unwrap();
        assert_eq!(s["items"][0]["n"], json!(2.0));
        assert_eq!(s["months"][0]["ep"], json!(2.0));
        bump(&c, id, 1, 12.0, 10.0, "completo").unwrap();
        assert_eq!(stats(&c, 0, now() + 10).unwrap()["finished"].as_array().unwrap().len(), 1);
        save_item(&c, &json!({"id":id,"status":"andamento"})).unwrap();
        assert_eq!(stats(&c, 0, now() + 10).unwrap()["finished"].as_array().unwrap().len(), 0);
    }
    #[test]
    fn proximo_e_marcar() {
        let i = |v: Value| next(&v, 1.0);
        let se = r#"{"1":9,"2":10}"#;
        assert_eq!(i(json!({"kind":"serie","season":1,"progress":9,"seasons":se,"status":"andamento"})), Some((2, 1.0, 1.0, "andamento".into())));
        assert_eq!(i(json!({"kind":"serie","season":2,"progress":10,"seasons":se,"status":"andamento"})), None);
        assert_eq!(i(json!({"kind":"anime","season":1,"progress":11,"total":12,"status":"andamento"})), Some((1, 12.0, 1.0, "completo".into())));
        assert_eq!(i(json!({"kind":"manga","season":1,"progress":10.5,"status":"quero"})), Some((1, 11.0, 0.5, "andamento".into())));
        assert_eq!(next(&json!({"kind":"anime","season":1,"progress":12,"status":"completo"}), -1.0), Some((1, 11.0, -1.0, "andamento".into())));
        let c = mem();
        let id = save_item(&c, &json!({"kind":"manhua","title":"X","progress":10,"status":"quero"})).unwrap();
        c.execute("INSERT INTO metas(tipo,valor,periodo) VALUES('cap',5,'mes'),('limite',1,'semana')", []).unwrap();
        mark(&c, id, 1, 14.0).unwrap();
        assert_eq!(metas(&c).unwrap()[0]["feito"], json!(4.0));
        assert!(metas_due(&c).is_empty());
        mark(&c, id, 1, 16.0).unwrap();
        c.execute("INSERT INTO sessions(item,ts,seconds) VALUES(?1,?2,7200)", params![id, now()]).unwrap();
        assert_eq!(metas_due(&c).len(), 2);
        assert!(metas_due(&c).is_empty(), "avisa uma vez por periodo");
        let (s, m) = (period_start(&c, "semana"), period_start(&c, "mes"));
        assert!(s <= now() && now() - s < 7 * 86400 && m <= now() && now() - m < 31 * 86400 + 3600);
    }
    #[test]
    fn historico_e_notas() {
        let mut c = mem();
        let id = save_item(&c, &json!({"kind":"anime","title":"A","progress":2,"total":4,"status":"andamento"})).unwrap();
        mark(&c, id, 1, 3.0).unwrap();
        mark(&c, id, 1, 4.0).unwrap();
        let h = historico(&c).unwrap();
        assert_eq!((h.len(), h[0]["antes"]["progress"].as_f64(), h[0]["depois"]["status"].as_str()), (2, Some(3.0), Some("completo")));
        // voltar para antes da primeira leva a segunda junto
        assert_eq!(desfaz(&mut c, id, h[1]["id"].as_i64()).unwrap()["progress"], json!(2.0));
        assert!(historico(&c).unwrap().is_empty() && desfaz(&mut c, id, None).is_err());
        let r = &rows(&c, "SELECT status, finished, progress FROM items", &[]).unwrap()[0];
        assert_eq!(r, &json!({"status":"andamento","finished":null,"progress":2.0}));
        assert!(falta_nota(&c, id, Some(9), 3.0).unwrap()["temp"] == 1);
        da_nota(&c, id, 9, 3.0, Some(8.0)).unwrap();
        assert!(falta_nota(&c, id, None, 3.0).is_none() && da_nota(&c, id, 1, 3.0, Some(11.0)).is_err());
        da_nota(&c, id, 1, 3.0, None).unwrap();
        assert!(falta_nota(&c, id, None, 3.0).is_some());
        let f = save_item(&c, &json!({"kind":"filme","title":"F"})).unwrap();
        assert!(falta_nota(&c, f, None, 1.0).is_some());
        da_nota(&c, f, 1, 1.0, Some(7.0)).unwrap();
        assert!(falta_nota(&c, f, None, 1.0).is_none());
        let g = save_item(&c, &json!({"kind":"manga","title":"M"})).unwrap();
        assert!(falta_nota(&c, g, None, 1.0).is_none(), "so para o que se assiste");
    }
    #[test]
    fn lista_importada() {
        let mut c = mem();
        let velho = save_item(&c, &json!({"kind":"anime","title":"V","source":"anilist","source_id":"1","status":"completo","progress":5})).unwrap();
        let l = [json!({"kind":"anime","title":"outro nome","source":"anilist","source_id":"1","status":"andamento","mal_id":"9","progress":1}),
                 json!({"kind":"anime","title":"N","source":"anilist","source_id":"2","status":"completo","finished":1000}),
                 json!({"kind":"manga","title":"M","source":"mal","source_id":"m3","status":"completo"})];
        assert_eq!(import_list(&mut c, &l).unwrap(), 2);
        assert_eq!(import_list(&mut c, &l).unwrap(), 0);
        let r = rows(&c, "SELECT title, mal_id, progress, finished FROM items ORDER BY id", &[]).unwrap();
        assert_eq!(r[0], json!({"title":"V","mal_id":"9","progress":5.0,"finished":0}));
        assert_eq!((r[1]["finished"].clone(), r[2]["finished"].clone()), (json!(1000), json!(0)));
        // mexer depois nao inventa data
        save_item(&c, &json!({"id":velho,"score":8})).unwrap();
        assert!(stats(&c, 500, now() + 9).unwrap()["finished"].as_array().unwrap().len() == 1);
    }
    #[test]
    fn imagens() {
        let c = mem();
        init(&c).unwrap(); // abrir de novo nao pode falhar
        let id = save_item(&c, &json!({"kind":"jogo","title":"X"})).unwrap();
        set_image(&c, "item", id, "", Some("https://x/y.png")).unwrap();
        assert!(set_image(&c, "item", id, "", Some("http://x")).is_err());
        assert!(set_image(&c, "item", id, "", Some("javascript:1")).is_err());
        c.execute("INSERT INTO tracks(title,artist,album) VALUES('a','b','c')", []).unwrap();
        c.execute("INSERT INTO listens(track,ts,seconds) VALUES(1,5,40)", []).unwrap();
        set_image(&c, "musica", 1, "", Some("data:image/png;base64,AA")).unwrap();
        let t = top_music(&c, 0, 10, 5).unwrap();
        assert!(t["tracks"][0]["cover"].as_str().unwrap().starts_with("data:") && t["artists"][0]["cover"] == t["tracks"][0]["cover"]);
        set_image(&c, "artista", 0, "b", Some("https://a/b")).unwrap();
        set_image(&c, "album", 0, "b|c", Some("https://a/c")).unwrap();
        let t = top_music(&c, 0, 10, 5).unwrap();
        assert_eq!((t["artists"][0]["cover"].clone(), t["albums"][0]["cover"].clone()), (json!("https://a/b"), json!("https://a/c")));
        set_image(&c, "musica", 1, "", None).unwrap();
        assert!(top_music(&c, 0, 10, 5).unwrap()["tracks"][0]["cover"].is_null());
    }
    #[test]
    fn traz_dados_da_toca() {
        let d = std::env::temp_dir().join(format!("tg-mig-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("toca.db"), d.join("dados.db"));
        let c = open(&a).unwrap(); // aberto de proposito, com o WAL cheio
        save_item(&c, &json!({"kind":"jogo","title":"Meu"})).unwrap();
        assert!(migrate(&a, &b) && !migrate(&a, &b));
        assert_eq!(rows(&open(&b).unwrap(), "SELECT title FROM items", &[]).unwrap()[0]["title"], "Meu");
        drop(c);
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn abre_banco_da_0_1_0() {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        c.execute_batch("ALTER TABLE items DROP COLUMN icon; ALTER TABLE items DROP COLUMN img_try; ALTER TABLE items DROP COLUMN mal_id; INSERT INTO items(kind,title,created,updated) VALUES('jogo','X',1,1)").unwrap();
        init(&c).unwrap();
        assert_eq!(rows(&c, "SELECT icon, img_try FROM items", &[]).unwrap()[0], json!({"icon": null, "img_try": 0}));
    }
    #[test]
    fn backup_vai_e_volta() {
        let mut c = mem();
        let id = save_item(&c, &json!({"kind":"jogo","title":"LoL","genres":["Ação"]})).unwrap();
        c.execute("INSERT INTO tasks(item,name) VALUES(?1,'diaria')", [id]).unwrap();
        c.execute("INSERT INTO tracks(title,artist) VALUES('a','b')", []).unwrap();
        c.execute("INSERT INTO listens(track,ts,seconds,game) VALUES(1,5,40,?1)", [id]).unwrap();
        let b = export(&c).unwrap();
        c.execute("DELETE FROM items", []).unwrap();
        import(&mut c, &b).unwrap();
        assert_eq!(export(&c).unwrap(), b);
        assert!(import(&mut c, &json!({"x":1})).is_err());
        let mut ruim = b.clone();
        ruim["items"][0]["title"] = Value::Null;
        assert!(import(&mut c, &ruim).is_err());
        assert_eq!(export(&c).unwrap(), b, "backup ruim nao pode apagar nada");
    }
}
