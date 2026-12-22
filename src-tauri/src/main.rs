#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod db;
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
struct App {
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
    db::rows(&s.db.lock().unwrap(), "SELECT i.*, (SELECT COALESCE(SUM(seconds),0) FROM sessions x WHERE x.item=i.id) AS played,
        (SELECT MIN(at) FROM schedule h WHERE h.item=i.id AND h.at>unixepoch()) AS next_at FROM items i ORDER BY i.updated DESC", &[]).map_err(e)
}

#[tauri::command]
fn save_item(app: AppHandle, s: State<App>, item: Value) -> R<i64> {
    let novo = item["id"].is_null();
    let id = db::save_item(&s.db.lock().unwrap(), &item)?;
    if novo {
        let a = s.inner().clone();
        std::thread::spawn(move || {
            sync::run(&a.db, Some(id));
            sync::images(&a.db);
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
    db::bump(&s.db.lock().unwrap(), id, season, progress, amount, &status)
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
    import_with(app, s.inner().clone(), move || api::mal_items(&api::mal_user(&user)?)).await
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
        let errs = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sync::run(&a.db, None))).unwrap_or_default();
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
        FROM listens l JOIN tracks t ON t.id=l.track LEFT JOIN covers c ON c.key=t.cover LEFT JOIN items g ON g.id=l.game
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
    db::rows(&s.db.lock().unwrap(), "SELECT app, COUNT(*) AS n FROM listens WHERE COALESCE(app,'')<>'' GROUP BY app ORDER BY n DESC", &[]).map_err(e)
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
    let v = db::rows(&s.db.lock().unwrap(), "SELECT k, v FROM settings", &[]).map_err(e)?;
    let mut m: serde_json::Map<String, Value> = v.iter().map(|x| (x["k"].as_str().unwrap_or("").to_string(), x["v"].clone())).collect();
    m.insert("autostart".into(), json!(sys::autostart_get()));
    m.insert("version".into(), json!(update::version()));
    Ok(Value::Object(m))
}

#[tauri::command]
fn set_setting(s: State<App>, k: String, v: String) -> R<()> {
    db::set_setting(&s.db.lock().unwrap(), &k, &v).map_err(e)
}

/// Imagem de fundo escolhida pela pessoa. Fica so no banco dela, nunca no app.
#[tauri::command]
fn get_bg(s: State<App>) -> Option<String> {
    s.db.lock().unwrap().query_row("SELECT data FROM covers WHERE key='fundo'", [], |r| r.get(0)).ok()
}

#[tauri::command]
fn set_bg(s: State<App>, data: Option<String>) -> R<()> {
    let c = s.db.lock().unwrap();
    match data {
        Some(d) if d.starts_with("data:image/") && d.len() < 12_000_000 => c.execute("INSERT INTO covers(key,data) VALUES('fundo',?1) ON CONFLICT(key) DO UPDATE SET data=?1", [d]).map(|_| ()).map_err(e),
        Some(_) => Err("Essa imagem é grande demais ou não é uma imagem.".into()),
        None => c.execute("DELETE FROM covers WHERE key='fundo'", []).map(|_| ()).map_err(e),
    }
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
        let v: Value = serde_json::from_str(&text).map_err(|_| "Esse arquivo não é um backup do The Gaming.".to_string())?;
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
        .title("The Gaming")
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

        let mut out = Value::Null;
        if let Some(s) = &snap {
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
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .invoke_handler(tauri::generate_handler![
            items, save_item, del_item, bump, search, import_anilist, import_mal, import_mal_file, pc_games, agenda, sync_now, now_playing, media_cmd, top, history,
            hide_track, hidden_tracks, players, stats, tasks, add_task, del_task, do_task, settings, set_setting, get_bg, set_bg, autostart,
            procs, open_url, export, import, find_images, set_image, proc_icon, update_state, check_update, install_update, changelog, pronto
        ])
        .setup(|app| {
            let dir = std::env::var("TG_DIR").map(Into::into).or_else(|_| app.path().app_local_data_dir())?;
            std::fs::create_dir_all(&dir)?;
            let icon = dir.join("icone.png");
            let _ = std::fs::write(&icon, include_bytes!("../icons/icon.png"));
            sys::register(&icon.display().to_string());
            let banco = dir.join("dados.db");
            if let Some(p) = dir.parent() {
                db::migrate(&p.join("com.krul.toca").join("toca.db"), &banco);
            }
            let a = App {
                db: Arc::new(Mutex::new(db::open(&banco)?)),
                now: Default::default(),
                syncing: Default::default(),
            };
            app.manage(a.clone());
            app.manage(update::Updater::default());
            let up = app.handle().clone();
            std::thread::spawn(move || update::run(up));

            let h = app.handle().clone();
            let abrir = MenuItem::with_id(app, "abrir", "Abrir o The Gaming", true, None::<&str>)?;
            let sair = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("The Gaming")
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
