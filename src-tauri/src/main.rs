#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod db;
mod extras;
mod mal;
mod phone;
mod reader;
mod watch;
mod stores;
mod sync;
mod sys;
mod tracker;
mod update;

use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder,
};

type R<T> = Result<T, String>;

#[derive(Clone)]
pub struct App {
    dir: std::path::PathBuf,
    sug: Arc<Mutex<Option<Value>>>,
    db: Arc<Mutex<Connection>>,
    now: Arc<Mutex<Value>>,
    syncing: Arc<AtomicBool>,
}

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

/// Roda fora da janela, para a tela nunca travar esperando internet ou disco.
async fn bg<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(e)?
}

#[tauri::command]
fn items(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT i.*, (SELECT COALESCE(SUM(seconds),0) FROM sessions x WHERE x.item=i.id)+i.base AS played,
        (SELECT MIN(at) FROM schedule h WHERE h.item=i.id AND h.at>unixepoch()) AS next_at FROM items i ORDER BY i.updated DESC", &[]).map_err(e)
}

#[tauri::command]
fn save_item(app: AppHandle, s: State<App>, item: Value) -> R<i64> {
    let novo = item["id"].is_null();
    let id = {
        let c = s.db.lock().unwrap();
        let id = db::save_item(&c, &item)?;
        if ["status", "progress", "score"].iter().any(|k| item.get(*k).is_some()) {
            mal::enqueue(&c, id);
        }
        id
    };
    if novo {
        let a = s.inner().clone();
        std::thread::spawn(move || {
            if item["source"] == "imdb" {
                if let Some((g, min)) = item["source_id"].as_str().and_then(extras::movie_info) {
                    let _ = db::save_item(&a.db.lock().unwrap(), &json!({"id": id, "genres": g, "minutes": min}));
                }
            }
            sync::run(&a.db, Some(id));
            sync::images(&a.db);
            if let (Some(d), true) = (sys::steam_dir(), item["source"] == "steam") {
                extras::steam_hours(&a.db.lock().unwrap(), &d);
            }
            let _ = app.emit("changed", ());
        });
    }
    Ok(id)
}

#[tauri::command]
fn del_item(s: State<App>, id: i64) -> R<()> {
    s.db.lock().unwrap().execute("DELETE FROM items WHERE id=?1", [id]).map(|_| ()).map_err(e)
}

#[tauri::command]
fn bump(s: State<App>, id: i64, season: i64, progress: f64, amount: f64, status: String) -> R<()> {
    let c = s.db.lock().unwrap();
    db::bump(&c, id, season, progress, amount, &status)?;
    mal::enqueue(&c, id);
    Ok(())
}

#[tauri::command]
async fn search(kind: String, q: String) -> R<Vec<Value>> {
    bg(move || api::search(&kind, q.trim())).await
}

async fn import_with(app: AppHandle, a: App, f: impl FnOnce() -> R<Vec<Value>> + Send + 'static) -> R<Value> {
    let b = a.clone();
    let r = bg(move || {
        let l = f()?;
        let novos = db::import_list(&mut b.db.lock().unwrap(), &l)?;
        Ok(json!({"novos": novos, "total": l.len()}))
    })
    .await?;
    spawn_sync(app, a);
    Ok(r)
}

#[tauri::command]
async fn import_anilist(app: AppHandle, s: State<'_, App>, user: String) -> R<Value> {
    import_with(app, s.inner().clone(), move || api::anilist_user(user.trim())).await
}

#[tauri::command]
async fn import_mal(app: AppHandle, s: State<'_, App>, user: String) -> R<Value> {
    let a = s.inner().clone();
    import_with(app, a.clone(), move || {
        let rows = api::mal_user(&user)?;
        let l = api::mal_items(&rows)?;
        let c = a.db.lock().unwrap();
        db::set_setting(&c, "mal_user", &api::mal_name(&user).unwrap_or_default()).map_err(e)?;
        db::set_setting(&c, "mal_lista", &sync::mal_foto(&rows)).map_err(e)?;
        db::set_setting(&c, "mal_quando", &db::now().to_string()).map_err(e)?;
        Ok(l)
    }).await
}

/// Confere agora se algo mudou na lista do MyAnimeList que a pessoa ja trouxe.
#[tauri::command]
async fn mal_agora(app: AppHandle, s: State<'_, App>) -> R<Value> {
    let a = s.inner().clone();
    let r = bg(move || sync::mal_novidades(&a.db)).await?;
    spawn_sync(app, s.inner().clone());
    Ok(json!({"novos": r.0, "mudou": r.1}))
}

/// Lista do arquivo exportado do MyAnimeList, ja lida pela tela.
#[tauri::command]
async fn import_mal_file(app: AppHandle, s: State<'_, App>, rows: Vec<api::MalRow>) -> R<Value> {
    import_with(app, s.inner().clone(), move || api::mal_items(&rows)).await
}

/// Jogos instalados pela Steam, Epic Games e Battle.net.
#[tauri::command]
async fn pc_games() -> R<Vec<Value>> {
    bg(|| {
        let mut v = stores::scan();
        let ids: Vec<i64> = v.iter().filter(|g| g["source"] == "steam").filter_map(|g| g["source_id"].as_str()?.parse().ok()).collect();
        let caps = api::steam_covers(&ids);
        for g in v.iter_mut().filter(|g| g["source"] == "steam") {
            let id: i64 = g["source_id"].as_str().and_then(|x| x.parse().ok()).unwrap_or(0);
            g["cover"] = json!(caps.get(&id));
        }
        Ok(v)
    })
    .await
}

/// Imagens da internet para a pessoa escolher.
#[tauri::command]
async fn find_images(kind: String, q: String, artist: String) -> R<Vec<Value>> {
    bg(move || api::images(&kind, q.trim(), artist.trim())).await
}

#[tauri::command]
fn set_image(s: State<App>, tipo: String, id: i64, chave: String, url: Option<String>) -> R<()> {
    db::set_image(&s.db.lock().unwrap(), &tipo, id, &chave, url.as_deref())
}

#[tauri::command]
async fn proc_icon(exe: String) -> R<Option<String>> {
    bg(move || {
        sys::init();
        Ok(sys::proc_icon(&exe))
    })
    .await
}

#[tauri::command]
fn update_state(u: State<update::Updater>) -> Value {
    u.state()
}

#[tauri::command]
async fn check_update(app: AppHandle) -> R<Value> {
    bg(move || {
        let u = app.state::<update::Updater>();
        u.check(&app);
        Ok(u.state())
    })
    .await
}

#[tauri::command]
async fn install_update(app: AppHandle) -> R<()> {
    bg(move || app.state::<update::Updater>().install(&app)).await
}

#[tauri::command]
fn changelog() -> &'static str {
    update::CHANGELOG
}

/// Nos testes automaticos, a pagina conta que carregou.
#[tauri::command]
fn pronto(info: Value) {
    if let Ok(p) = std::env::var("TG_AUTOTESTE") {
        let _ = std::fs::write(p, info.to_string());
    }
}

#[tauri::command]
fn agenda(s: State<App>, from: i64, to: i64) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT s.item, s.season, s.num, s.at, i.title, i.kind, i.cover, i.status, i.season AS cur_s, i.progress
        FROM schedule s JOIN items i ON i.id=s.item WHERE s.at>=?1 AND s.at<?2 AND i.status IN ('andamento','quero') ORDER BY s.at", &[&from, &to]).map_err(e)
}

fn spawn_sync(app: AppHandle, a: App) {
    if a.syncing.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let _ = app.emit("sync", json!({"on": true}));
        // a lista do MyAnimeList, no maximo a cada 3 horas
        let ver = {
            let c = a.db.lock().unwrap();
            db::setting(&c, "mal_user").is_some_and(|u| !u.is_empty()) && db::setting(&c, "mal_quando").and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) < db::now() - 10_800
        };
        if ver {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sync::mal_novidades(&a.db)));
        }
        let errs = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sync::run(&a.db, None))).unwrap_or_default();
        if let Some(d) = sys::steam_dir() {
            extras::steam_hours(&a.db.lock().unwrap(), &d);
        }
        extras::offers(&a.db);
        a.syncing.store(false, Ordering::SeqCst);
        let _ = app.emit("sync", json!({"on": false, "errs": errs}));
        let _ = app.emit("changed", ());
    });
}

#[tauri::command]
fn sync_now(app: AppHandle, s: State<App>) {
    spawn_sync(app, s.inner().clone());
}

#[tauri::command]
fn now_playing(s: State<App>) -> Value {
    s.now.lock().unwrap().clone()
}

#[tauri::command]
async fn media_cmd(player: String, cmd: String) -> R<bool> {
    bg(move || Ok(sys::media_cmd(&player, &cmd))).await
}

#[tauri::command]
fn top(s: State<App>, from: i64, to: i64) -> R<Value> {
    db::top_music(&s.db.lock().unwrap(), from, to, 50).map_err(e)
}

#[tauri::command]
fn history(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT l.id, l.ts, l.seconds, l.app, t.id AS track, t.title, t.artist, t.hidden, c.data AS cover, g.title AS game
        FROM ouvidas l JOIN tracks t ON t.id=l.track LEFT JOIN covers c ON c.key=t.cover LEFT JOIN items g ON g.id=l.game
        WHERE t.hidden=0 ORDER BY l.ts DESC LIMIT 100", &[]).map_err(e)
}

#[tauri::command]
fn hide_track(s: State<App>, id: i64, hidden: bool) -> R<()> {
    s.db.lock().unwrap().execute("UPDATE tracks SET hidden=?2 WHERE id=?1", params![id, hidden]).map(|_| ()).map_err(e)
}

#[tauri::command]
fn hidden_tracks(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT id, title, artist FROM tracks WHERE hidden=1 ORDER BY title", &[]).map_err(e)
}

#[tauri::command]
fn players(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT app, COUNT(*) AS n FROM ouvidas WHERE COALESCE(app,'')<>'' GROUP BY app ORDER BY n DESC", &[]).map_err(e)
}

#[tauri::command]
fn stats(s: State<App>, from: i64, to: i64) -> R<Value> {
    db::stats(&s.db.lock().unwrap(), from, to).map_err(e)
}

#[tauri::command]
fn tasks(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT t.*, i.title AS game FROM tasks t LEFT JOIN items i ON i.id=t.item ORDER BY i.title, t.id", &[]).map_err(e)
}

#[tauri::command]
fn add_task(s: State<App>, item: Option<i64>, name: String, period: String) -> R<()> {
    s.db.lock().unwrap().execute("INSERT INTO tasks(item,name,period) VALUES(?1,?2,?3)", params![item, name, period]).map(|_| ()).map_err(e)
}

#[tauri::command]
fn del_task(s: State<App>, id: i64) -> R<()> {
    s.db.lock().unwrap().execute("DELETE FROM tasks WHERE id=?1", [id]).map(|_| ()).map_err(e)
}

#[tauri::command]
fn do_task(s: State<App>, id: i64, done: i64) -> R<()> {
    s.db.lock().unwrap().execute("UPDATE tasks SET done=?2 WHERE id=?1", params![id, done]).map(|_| ()).map_err(e)
}

#[tauri::command]
fn settings(s: State<App>) -> R<Value> {
    let v = db::rows(&s.db.lock().unwrap(), "SELECT k, v FROM settings WHERE k NOT IN ('recs','tel_token','mal_lista') AND k NOT LIKE 'recno|%'", &[]).map_err(e)?;
    let mut m: serde_json::Map<String, Value> = v.iter().map(|x| (x["k"].as_str().unwrap_or("").to_string(), x["v"].clone())).collect();
    m.insert("autostart".into(), json!(sys::autostart_get()));
    m.insert("version".into(), json!(update::version()));
    Ok(Value::Object(m))
}

#[tauri::command]
fn set_setting(s: State<App>, k: String, v: String) -> R<()> {
    db::set_setting(&s.db.lock().unwrap(), &k, &v).map_err(e)
}

/// Imagens de fundo da pessoa (chave e miniatura). Ficam so no banco dela, nunca no app.
#[tauri::command]
fn bgs(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT f.key, COALESCE(m.data, f.data) AS mini FROM covers f LEFT JOIN covers m ON m.key='mini|'||f.key WHERE f.key='fundo' OR f.key LIKE 'fundo|%' ORDER BY f.key", &[]).map_err(e)
}

#[tauri::command]
fn get_bg(s: State<App>, key: String) -> Option<String> {
    if key != "fundo" && !key.starts_with("fundo|") {
        return None;
    }
    s.db.lock().unwrap().query_row("SELECT data FROM covers WHERE key=?1", [key], |r| r.get(0)).ok()
}

#[tauri::command]
fn add_bg(s: State<App>, data: String, mini: String) -> R<String> {
    if !data.starts_with("data:image/") || !mini.starts_with("data:image/") || data.len() > 12_000_000 {
        return Err("Essa imagem é grande demais ou não é uma imagem.".into());
    }
    let c = s.db.lock().unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM covers WHERE key='fundo' OR key LIKE 'fundo|%'", [], |r| r.get(0)).map_err(e)?;
    if n >= 12 {
        return Err("Já são 12 imagens. Tire uma antes de colocar outra.".into());
    }
    let mut t = db::now();
    while c.query_row("SELECT 1 FROM covers WHERE key=?1", [format!("fundo|{t}")], |_| Ok(())).is_ok() {
        t += 1;
    }
    let k = format!("fundo|{t}");
    c.execute("INSERT INTO covers(key,data) VALUES(?1,?2),(?3,?4)", params![k, data, format!("mini|{k}"), mini]).map_err(e)?;
    Ok(k)
}

#[tauri::command]
fn del_bg(s: State<App>, key: String) -> R<()> {
    if key == "fundo" || key.starts_with("fundo|") {
        s.db.lock().unwrap().execute("DELETE FROM covers WHERE key=?1 OR key='mini|'||?1", [key]).map_err(e)?;
    }
    Ok(())
}

/// Resposta para "Marcar o episodio 7?".
fn answer_sug(app: &AppHandle, a: &App, k: &str, sim: bool) -> R<()> {
    let v = { let mut g = a.sug.lock().unwrap(); if g.as_ref().is_some_and(|v| v["k"] == k) { g.take() } else { None } };
    let _ = app.emit("sug", Value::Null);
    let Some(v) = v.filter(|_| sim) else { return Ok(()) };
    let id = v["id"].as_i64().unwrap_or(0);
    {
        let c = a.db.lock().unwrap();
        db::mark(&c, id, v["season"].as_i64().unwrap_or(1), v["num"].as_f64().unwrap_or(0.0))?;
        mal::enqueue(&c, id);
    }
    let _ = app.emit("changed", ());
    let _ = app.emit("marquei", v);
    Ok(())
}

#[tauri::command]
fn sug(s: State<App>) -> Option<Value> {
    s.sug.lock().unwrap().clone()
}

#[tauri::command]
fn sug_resp(app: AppHandle, s: State<App>, k: String, sim: bool) -> R<()> {
    answer_sug(&app, s.inner(), &k, sim)
}

#[tauri::command]
async fn ler(app: AppHandle, s: State<'_, App>, id: i64) -> R<()> {
    let a = s.inner().clone();
    bg(move || reader::open(&app, &a, id)).await
}

#[tauri::command]
fn metas(s: State<App>) -> R<Vec<Value>> {
    db::metas(&s.db.lock().unwrap()).map_err(e)
}

#[tauri::command]
fn add_meta(s: State<App>, tipo: String, valor: f64, periodo: String) -> R<()> {
    if !(1.0..=100_000.0).contains(&valor) {
        return Err("Coloque um número maior que zero.".into());
    }
    s.db.lock().unwrap().execute("INSERT INTO metas(tipo,valor,periodo) VALUES(?1,?2,?3)", params![tipo, valor, periodo]).map(|_| ()).map_err(e)
}

#[tauri::command]
fn del_meta(s: State<App>, id: i64) -> R<()> {
    s.db.lock().unwrap().execute("DELETE FROM metas WHERE id=?1", [id]).map(|_| ()).map_err(e)
}

/// Numeros da vida toda, para as conquistas, e os dias com alguma atividade.
#[tauri::command]
fn conquistas(s: State<App>) -> R<Value> {
    let c = s.db.lock().unwrap();
    let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, Option<f64>>(0)).ok().flatten().unwrap_or(0.0).max(0.0);
    Ok(json!({
        "ep": n("SELECT SUM(e.amount) FROM events e JOIN items i ON i.id=e.item WHERE i.kind IN ('anime','serie','filme')"),
        "cap": n("SELECT SUM(e.amount) FROM events e JOIN items i ON i.id=e.item WHERE i.kind IN ('manga','manhua','manhwa')"),
        "jogo": n("SELECT SUM(seconds)/3600.0 FROM sessions"),
        "musicas": n("SELECT COUNT(*) FROM ouvidas l JOIN tracks t ON t.id=l.track WHERE t.hidden=0"),
        "fim": n("SELECT COUNT(*) FROM items WHERE status='completo' AND kind<>'jogo'"),
        "notas": n("SELECT COUNT(*) FROM items WHERE score IS NOT NULL"),
        "dias": db::rows(&c, "SELECT DISTINCT d FROM (SELECT date(ts,'unixepoch','localtime') AS d FROM events UNION SELECT date(ts,'unixepoch','localtime') FROM sessions) ORDER BY d", &[]).map_err(e)?.iter().map(|x| x["d"].clone()).collect::<Vec<_>>(),
    }))
}

#[tauri::command]
fn ofertas(s: State<App>) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT * FROM ofertas WHERE ativa=1 AND (fim IS NULL OR fim>unixepoch()) ORDER BY tipo, fim, title", &[]).map_err(e)
}

/// Recomendacoes, guardadas por um dia.
#[tauri::command]
async fn recs(s: State<'_, App>, novo: bool) -> R<Vec<Value>> {
    let a = s.inner().clone();
    bg(move || {
        let (at, g) = {
            let c = a.db.lock().unwrap();
            (db::setting(&c, "recs_at").and_then(|x| x.parse::<i64>().ok()).unwrap_or(0), db::setting(&c, "recs"))
        };
        if let (false, true, Some(g)) = (novo, db::now() - at < 86400, g) {
            return Ok(serde_json::from_str(&g).unwrap_or_default());
        }
        let l = extras::recommend(&a.db)?;
        let c = a.db.lock().unwrap();
        db::set_setting(&c, "recs", &json!(l).to_string()).map_err(e)?;
        db::set_setting(&c, "recs_at", &db::now().to_string()).map_err(e)?;
        Ok(l)
    })
    .await
}

#[tauri::command]
fn rec_no(s: State<App>, id: String) -> R<()> {
    db::set_setting(&s.db.lock().unwrap(), &format!("recno|{id}"), "1").map_err(e)
}

#[tauri::command]
async fn img_data(url: String) -> R<String> {
    bg(move || extras::image_data(&url)).await
}

/// Salva na pasta Downloads a imagem que a tela montou.
#[tauri::command]
fn save_png(app: AppHandle, name: String, data: String) -> R<String> {
    let b = stores::unb64(data.strip_prefix("data:image/png;base64,").ok_or("Não é PNG.")?);
    if !b.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Err("Não é PNG.".into());
    }
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let p = app.path().download_dir().map_err(e)?.join(format!("{name}.png"));
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
    std::fs::write(&p, b).map_err(|_| "Não consegui salvar na pasta Downloads.")?;
    Ok(p.display().to_string())
}

#[tauri::command]
fn tel(app: AppHandle, s: State<App>, on: bool, trocar: bool) -> R<Value> {
    let p = app.state::<phone::Phone>();
    if trocar {
        phone::token(s.inner(), true);
    }
    let q = if on { phone::qr(s.inner())? } else { Value::Null };
    if on {
        phone::start(&app, s.inner(), &p)?;
    } else {
        phone::stop(&p);
    }
    db::set_setting(&s.db.lock().unwrap(), "tel", if on { "1" } else { "0" }).map_err(e)?;
    Ok(q)
}

#[tauri::command]
async fn mal_ligar(app: AppHandle, s: State<'_, App>, cid: String) -> R<String> {
    let a = s.inner().clone();
    let r = bg(move || mal::connect(&a, &cid)).await;
    show(&app);
    r
}

#[tauri::command]
fn mal_desligar(s: State<App>) {
    mal::disconnect(s.inner())
}

/// Registra o atalho da busca rapida. Vazio = desligado.
fn set_hotkey(app: &AppHandle, k: &str) -> R<()> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let g = app.global_shortcut();
    let _ = g.unregister_all();
    if k.is_empty() {
        return Ok(());
    }
    g.register(k).map_err(|_| "Outro programa já usa esse atalho. Escolha outro.".to_string())
}

#[tauri::command]
fn atalho(app: AppHandle, s: State<App>, k: String) -> R<()> {
    let r = set_hotkey(&app, &k);
    if r.is_ok() {
        db::set_setting(&s.db.lock().unwrap(), "atalho", &k).map_err(e)?;
    } else {
        let old = db::setting(&s.db.lock().unwrap(), "atalho").unwrap_or(ATALHO.into());
        let _ = set_hotkey(&app, &old);
    }
    r
}
const ATALHO: &str = "Ctrl+Alt+G";

/// Janelinha da busca rapida, por cima de tudo. Abre e fecha com o mesmo atalho.
fn quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("rapida") {
        let _ = w.close();
        return;
    }
    if let Ok(w) = WebviewWindowBuilder::new(app, "rapida", WebviewUrl::App("rapida.html".into())).title("Busca rápida").inner_size(640.0, 440.0)
        .decorations(false).resizable(false).always_on_top(true).skip_taskbar(true).center().focused(true).build()
    {
        let _ = w.set_focus();
        // clicou fora: fecha (so depois de ter recebido o foco uma vez)
        let (x, teve) = (w.clone(), std::sync::atomic::AtomicBool::new(false));
        w.on_window_event(move |ev| if let tauri::WindowEvent::Focused(f) = ev {
            if *f { teve.store(true, std::sync::atomic::Ordering::Relaxed) } else if teve.load(std::sync::atomic::Ordering::Relaxed) { let _ = x.close(); }
        });
    }
}

#[tauri::command]
fn fecha_rapida(app: AppHandle) {
    if let Some(w) = app.get_webview_window("rapida") {
        let _ = w.close();
    }
}

#[tauri::command]
async fn abre_rapida(app: AppHandle) {
    quick(&app)
}

/// A busca rapida pede para a janela principal abrir uma ficha.
#[tauri::command]
async fn abre_ficha(app: AppHandle, id: i64) {
    let nova = app.get_webview_window("main").is_none();
    show(&app);
    if nova {
        std::thread::sleep(Duration::from_millis(1500));
    }
    let _ = app.emit("ficha", id);
}

#[tauri::command]
fn autostart(on: bool) -> R<()> {
    if sys::autostart_set(on) { Ok(()) } else { Err("O Windows não deixou mudar isso.".into()) }
}

#[tauri::command]
async fn procs() -> R<Vec<String>> {
    bg(|| {
        let mut v = sys::procs();
        v.sort_by_key(|x| x.to_lowercase());
        v.dedup();
        Ok(v)
    })
    .await
}

#[tauri::command]
fn open_url(url: String) -> R<()> {
    let u = url.trim();
    // so endereco de site ou jogo das lojas: nada de abrir programa por aqui
    if !["https://", "http://", "steam://", "com.epicgames.launcher://", "battlenet://"].iter().any(|p| u.to_lowercase().starts_with(p)) || u.contains('"') {
        return Err("Esse link não parece um endereço de site.".into());
    }
    if sys::open(u) { Ok(()) } else { Err("Não consegui abrir o link.".into()) }
}

#[tauri::command]
fn export(app: AppHandle, s: State<App>, name: String) -> R<String> {
    let dir = app.path().download_dir().map_err(e)?;
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    let p = dir.join(name);
    let v = db::export(&s.db.lock().unwrap()).map_err(e)?;
    std::fs::write(&p, v.to_string()).map_err(e)?;
    Ok(p.display().to_string())
}

#[tauri::command]
async fn import(s: State<'_, App>, text: String) -> R<()> {
    let a = s.inner().clone();
    bg(move || {
        let v: Value = serde_json::from_str(&text).map_err(|_| "Esse arquivo não é um backup do Tsuzuku.".to_string())?;
        db::import(&mut a.db.lock().unwrap(), &v)
    })
    .await
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Tsuzuku")
        .inner_size(1180.0, 780.0)
        .min_inner_size(760.0, 540.0)
        .center()
        .build();
}

/// Musica a cada 2 s, jogos a cada 10 s, avisos a cada 1 min, internet a cada 30 min.
fn watch(app: AppHandle, a: App) {
    sys::init();
    let (mut music, mut games) = (tracker::Music::default(), tracker::Games::default());
    let mut last = Instant::now();
    let (mut t_game, mut t_due, mut t_sync) = (None::<Instant>, None::<Instant>, None::<Instant>);
    let (mut t_win, mut olho) = (None::<Instant>, watch::Watcher::default());
    let mal_busy = Arc::new(AtomicBool::new(false));
    let img_busy = Arc::new(AtomicBool::new(false));
    let mut game: Option<i64> = None;
    let mut cover_for = String::new();
    let mut cover: Option<String> = None;
    let mut cover_try = 0;
    let passed = |t: &Option<Instant>, s: u64| t.is_none_or(|x| x.elapsed() >= Duration::from_secs(s));
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let dt = last.elapsed().as_secs_f64();
        last = Instant::now();
        let now = db::now();
        let snap = sys::now_playing().map(tracker::clean).filter(|s| !s.title.is_empty());

        if passed(&t_game, 10) {
            let gd = t_game.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
            t_game = Some(Instant::now());
            let p: Vec<String> = sys::procs().iter().map(|x| x.to_lowercase()).collect();
            let c = a.db.lock().unwrap();
            let g = games.tick(&c, now, gd, &p, sys::steam_running().as_deref()).unwrap_or(None);
            if g != game {
                game = g;
                let sem: Option<String> = g.and_then(|id| c.query_row("SELECT exe FROM items WHERE id=?1 AND icon IS NULL", [id], |r| r.get(0)).ok());
                drop(c);
                if let (Some(id), Some(ic)) = (g, sem.and_then(|x| sys::proc_icon(&x))) {
                    let _ = a.db.lock().unwrap().execute("UPDATE items SET icon=?2 WHERE id=?1", params![id, ic]);
                }
                let _ = app.emit("changed", ());
            }
        }

        reader::tick(&app, &a, dt);
        if passed(&t_win, 4) {
            let wd = t_win.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
            t_win = Some(Instant::now());
            let modo = db::setting(&a.db.lock().unwrap(), "auto").unwrap_or("perguntar".into());
            if modo != "nao" {
                let mut w = sys::windows_titles();
                w.retain(|x| x != "Tsuzuku" && !x.ends_with(" - Tsuzuku"));
                if let Some(s) = snap.as_ref().filter(|s| s.playing) {
                    w.push(format!("{} {}", s.title, s.artist));
                }
                let v = olho.tick(&a.db.lock().unwrap(), now, wd, &w);
                if let Some(v) = v {
                    let (k, n) = (v["k"].as_str().unwrap_or("").to_string(), v["num"].as_f64().unwrap_or(0.0));
                    let t = v["title"].as_str().unwrap_or("").to_string();
                    let o = match v["kind"].as_str() { Some("filme") => "como visto".into(), Some("manga" | "manhua" | "manhwa") => format!("o capítulo {n}"), _ => format!("o episódio {n}") };
                    *a.sug.lock().unwrap() = Some(v.clone());
                    if modo == "sozinho" {
                        let _ = answer_sug(&app, &a, &k, true);
                    } else {
                        let _ = app.emit("sug", v);
                    }
                    if !app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) {
                        if modo == "sozinho" { sys::toast(&t, &format!("Marquei {o}.")) } else { sys::toast_with(&t, &format!("Marcar {o}?"), &format!("marcar/{k}")) }
                    }
                }
            }
        }

        // video do navegador nao e musica, a menos que a pessoa ligue isso em Ajustes
        let nav = db::setting(&a.db.lock().unwrap(), "navegador").as_deref() == Some("1");
        let mut out = Value::Null;
        if let Some(s) = snap.as_ref().filter(|s| nav || !tracker::is_browser(&s.app)) {
            let key = format!("{}|{}", s.artist, if s.album.is_empty() { &s.title } else { &s.album });
            let full = format!("{}|{}", s.title, key);
            if full != cover_for {
                cover_for = full;
                cover = None;
                cover_try = 0;
            } else if cover.is_none() && cover_try < 4 {
                // a capa chega um pouco depois do nome
                cover_try += 1;
                cover = sys::cover();
            }
            let c = a.db.lock().unwrap();
            let (ign, long) = (db::setting(&c, "ignored").unwrap_or_default(), db::setting(&c, "long").as_deref() == Some("1"));
            let ok = tracker::counts(s, &ign, long);
            let _ = music.tick(&c, now, dt, Some(s).filter(|_| ok), game);
            if ok {
                if let Some(d) = &cover {
                    let _ = c.execute("INSERT OR IGNORE INTO covers(key,data) SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM tracks WHERE title=?3 AND artist=?4 AND (cover IS NULL OR cover='-'))", params![key, d, s.title, s.artist]);
                    let _ = c.execute("UPDATE tracks SET cover=?1 WHERE title=?2 AND artist=?3 AND (cover IS NULL OR cover='-') AND EXISTS(SELECT 1 FROM covers WHERE key=?1)", params![key, s.title, s.artist]);
                }
            }
            out = json!({"title": s.title, "artist": s.artist, "album": s.album, "app": s.app, "playing": s.playing,
                "pos": s.pos, "dur": s.dur, "counts": ok, "cover": cover});
        } else {
            let _ = music.tick(&a.db.lock().unwrap(), now, dt, None, game);
        }
        {
            let mut n = a.now.lock().unwrap();
            if *n != out {
                *n = out.clone();
                let _ = app.emit("now", out);
            }
        }

        if passed(&t_due, 60) {
            t_due = Some(Instant::now());
            if !img_busy.swap(true, Ordering::SeqCst) {
                let (db, h, b) = (a.db.clone(), app.clone(), img_busy.clone());
                std::thread::spawn(move || {
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sync::images(&db))).unwrap_or(false) {
                        let _ = h.emit("changed", ());
                    }
                    b.store(false, Ordering::SeqCst);
                });
            }
            let (v, on) = {
                let c = a.db.lock().unwrap();
                (sync::due(&c, now), db::setting(&c, "avisos").as_deref() != Some("0"))
            };
            let (metas, of) = {
                let c = a.db.lock().unwrap();
                let of = extras::offers_due(&c);
                (db::metas_due(&c), if db::setting(&c, "ofertas").as_deref() == Some("0") { vec![] } else { of })
            };
            for (t, b) in metas {
                sys::toast(&t, &b);
            }
            for o in of.iter().take(3) {
                sys::toast(o["title"].as_str().unwrap_or(""), o["texto"].as_str().unwrap_or(""));
            }
            if !mal_busy.swap(true, Ordering::SeqCst) {
                let (a, b) = (a.clone(), mal_busy.clone());
                std::thread::spawn(move || {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| mal::push(&a)));
                    b.store(false, Ordering::SeqCst);
                });
            }
            if let (Some((t, b)), true) = (sync::toast_text(&v), on) {
                sys::toast(&t, &b);
                let _ = app.emit("changed", ());
            }
        }
        if passed(&t_sync, 1800) {
            t_sync = Some(Instant::now());
            spawn_sync(app.clone(), a.clone());
        }
    }
}

fn main() {
    update::wait_arg();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            // botao "Marcar" do aviso: vale so para a pergunta que esta aberta agora
            if let Some(k) = args.iter().find_map(|x| x.strip_prefix("the-gaming:marcar/")) {
                let a = app.state::<App>().inner().clone();
                let _ = answer_sug(app, &a, k.trim_end_matches('/'), true);
            } else {
                show(app)
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app, _, ev| {
            if ev.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                let h = app.clone();
                std::thread::spawn(move || quick(&h));
            }
        }).build())
        .invoke_handler(tauri::generate_handler![
            items, save_item, del_item, bump, search, import_anilist, import_mal, import_mal_file, mal_agora, pc_games, agenda, sync_now, now_playing, media_cmd, top, history,
            hide_track, hidden_tracks, players, stats, tasks, add_task, del_task, do_task, settings, set_setting, bgs, get_bg, add_bg, del_bg, autostart, sug, sug_resp, ler, metas, add_meta, del_meta, conquistas, ofertas, recs, rec_no, img_data, save_png, tel, mal_ligar, mal_desligar, atalho, fecha_rapida, abre_rapida, abre_ficha,
            procs, open_url, export, import, find_images, set_image, proc_icon, update_state, check_update, install_update, changelog, pronto
        ])
        .setup(|app| {
            let dir = std::env::var("TG_DIR").map(Into::into).or_else(|_| app.path().app_local_data_dir())?;
            std::fs::create_dir_all(&dir)?;
            let _ = std::fs::remove_file(dir.join("icone.png"));
            let icon = dir.join("tsuzuku.png"); // nome novo: o Windows guarda copia do icone antigo
            let _ = std::fs::write(&icon, include_bytes!("../icons/icon.png"));
            sys::register(&icon.display().to_string());
            let banco = dir.join("dados.db");
            if let Some(p) = dir.parent() {
                db::migrate(&p.join("com.krul.toca").join("toca.db"), &banco);
            }
            let a = App {
                dir: dir.clone(),
                sug: Default::default(),
                db: Arc::new(Mutex::new(db::open(&banco)?)),
                now: Default::default(),
                syncing: Default::default(),
            };
            app.manage(a.clone());
            app.manage(update::Updater::default());
            app.manage(phone::Phone::default());
            app.manage(reader::Reader::default());
            let (k, tel) = {
                let c = a.db.lock().unwrap();
                (db::setting(&c, "atalho").unwrap_or(ATALHO.into()), db::setting(&c, "tel").as_deref() == Some("1"))
            };
            let _ = set_hotkey(app.handle(), &k);
            if tel {
                let _ = phone::start(app.handle(), &a, &app.state::<phone::Phone>());
            }
            let up = app.handle().clone();
            std::thread::spawn(move || update::run(up));

            let h = app.handle().clone();
            let abrir = MenuItem::with_id(app, "abrir", "Abrir o Tsuzuku", true, None::<&str>)?;
            let sair = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(tauri::include_image!("icons/32x32.png"))
                .tooltip("Tsuzuku")
                .menu(&Menu::with_items(app, &[&abrir, &sair])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "abrir" => show(app),
                    "sair" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|t, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        show(t.app_handle());
                    }
                })
                .build(app)?;
            if !std::env::args().any(|x| x == "--bandeja") {
                show(&h);
            }
            std::thread::spawn(move || watch(h, a));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("erro ao abrir")
        .run(|_, ev| {
            // fechar a janela libera a memoria dela, mas a contagem continua na bandeja
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = ev {
                api.prevent_exit();
            }
        });
}
