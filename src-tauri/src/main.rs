#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod abertura;
mod api;
mod baixados;
mod clipador;
mod corte;
mod db;
mod discord;
mod ext;
mod extras;
mod fps;
mod grava;
mod gravador;
mod imagens;
mod local;
mod lol;
mod lp;
mod mal;
mod mp4;
#[cfg(windows)]
mod nvenc;
#[cfg(windows)]
mod nvenc_sys;
mod player;
mod phone;
mod reader;
mod watch;
mod stores;
mod sync;
mod som;
mod sys;
mod temporada;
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
    leve(db::rows(&s.db.lock().unwrap(), "SELECT i.*, (SELECT COALESCE(SUM(seconds),0) FROM sessions x WHERE x.item=i.id)+i.base AS played,
        (SELECT MIN(at) FROM schedule h WHERE h.item=i.id AND h.at>unixepoch()) AS next_at FROM items i ORDER BY i.updated DESC", &[]))
}

/// Lista para a tela: imagens guardadas no banco viram enderecos.
fn leve(r: rusqlite::Result<Vec<Value>>) -> R<Vec<Value>> {
    let mut v = r.map_err(e)?;
    v.iter_mut().for_each(imagens::leve);
    Ok(v)
}

fn leve1(r: rusqlite::Result<Value>) -> R<Value> {
    let mut v = r.map_err(e)?;
    imagens::leve(&mut v);
    Ok(v)
}

#[tauri::command]
fn save_item(app: AppHandle, s: State<App>, mut item: Value) -> R<i64> {
    imagens::inteira(&mut item);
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

/// Volta uma marca. Sem `ev`, a ultima da obra.
#[tauri::command]
fn desfaz(s: State<App>, id: i64, ev: Option<i64>) -> R<Value> {
    let mut c = s.db.lock().unwrap();
    let r = db::desfaz(&mut c, id, ev)?;
    mal::enqueue(&c, id);
    Ok(r)
}
#[tauri::command]
fn historico(s: State<App>) -> R<Vec<Value>> {
    db::historico(&s.db.lock().unwrap()).map_err(e)
}

/* ---------- notas dos episodios ---------- */

/// A pergunta da nota que esta aberta na janela principal ou no aviso do Windows.
static NOTA: Mutex<Option<Value>> = Mutex::new(None);

pub fn quer_nota(c: &Connection) -> bool {
    db::setting(c, "nota_ep").as_deref() != Some("0")
}

/// Pergunta a nota na janela principal e, se ela nao estiver na frente, num aviso com botoes.
pub fn pede_nota(app: &AppHandle, v: Value) {
    let (t, n, k) = (v["title"].as_str().unwrap_or("").to_string(), v["num"].as_f64().unwrap_or(0.0), v["k"].as_str().unwrap_or("").to_string());
    let o = if v["kind"] == "filme" { "Que nota você dá para o filme?".to_string() } else { format!("Que nota você dá para o episódio {n}?") };
    *NOTA.lock().unwrap() = Some(v.clone());
    let _ = app.emit("nota", v);
    if !app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) {
        sys::toast_botoes(&t, &o, "abrir", &[2, 4, 6, 8, 10].map(|x| (x.to_string(), format!("nota/{k}/{x}"))), None);
    }
}

#[tauri::command]
fn nota_pend() -> Option<Value> {
    NOTA.lock().unwrap().clone()
}
/// Abre a pergunta para um episodio que a pessoa acabou de marcar na mao.
#[tauri::command]
fn nota_pede(app: AppHandle, s: State<App>, id: i64, temp: i64, num: f64) {
    let v = db::falta_nota(&s.db.lock().unwrap(), id, Some(temp), num);
    if let Some(v) = v {
        *NOTA.lock().unwrap() = Some(v.clone());
        let _ = app.emit("nota", v);
    }
}
#[tauri::command]
fn nota_nao(app: AppHandle) {
    *NOTA.lock().unwrap() = None;
    *app.state::<player::Player>().nota.lock().unwrap() = None;
    let _ = app.emit("nota", Value::Null);
}
/// Guarda a nota e fecha a pergunta, se for a dela. Devolve o que falta perguntar: a nota da obra, quando ela acabou.
#[tauri::command]
fn nota_da(app: AppHandle, s: State<App>, id: i64, temp: i64, num: f64, nota: Option<f64>) -> R<Option<Value>> {
    let r = {
        let c = s.db.lock().unwrap();
        db::da_nota(&c, id, temp, num, nota)?;
        let i = db::rows(&c, "SELECT kind, title, status, season, progress, score, (SELECT AVG(nota) FROM notas n WHERE n.item=items.id) AS media, (SELECT COUNT(*) FROM notas n WHERE n.item=items.id) AS quantas FROM items WHERE id=?1", &[&id]).map_err(e)?.pop();
        if i.as_ref().is_some_and(|i| i["kind"] == "filme") {
            mal::enqueue(&c, id);
        }
        i.filter(|i| nota.is_some() && i["kind"] != "filme" && i["status"] == "completo" && i["score"].is_null() && i["progress"].as_f64() == Some(num))
            .map(|i| json!({"id": id, "obra": true, "title": i["title"], "kind": i["kind"], "media": i["media"], "quantas": i["quantas"], "k": format!("o{id}")}))
    };
    let k = format!("n{id}-{temp}-{num}");
    let da = |m: &Mutex<Option<Value>>| m.lock().unwrap().take_if(|v| v["k"] == json!(k)).is_some();
    da(&app.state::<player::Player>().nota);
    if da(&NOTA) || r.is_some() {
        *NOTA.lock().unwrap() = r.clone();
        let _ = app.emit("nota", r.clone());
    }
    let _ = app.emit("changed", ());
    Ok(r)
}
#[tauri::command]
fn notas(s: State<App>, id: i64) -> R<Vec<Value>> {
    db::rows(&s.db.lock().unwrap(), "SELECT temp, num, nota FROM notas WHERE item=?1 ORDER BY temp, num", &[&id]).map_err(e)
}

/* ---------- listas ---------- */

#[tauri::command]
fn listas(s: State<App>) -> R<Vec<Value>> {
    let c = s.db.lock().unwrap();
    let mut l = db::rows(&c, "SELECT id, nome FROM listas ORDER BY nome COLLATE NOCASE", &[]).map_err(e)?;
    let n = db::rows(&c, "SELECT lista, item FROM na_lista ORDER BY ts, item", &[]).map_err(e)?;
    for x in &mut l {
        x["itens"] = n.iter().filter(|y| y["lista"] == x["id"]).map(|y| y["item"].clone()).collect();
    }
    Ok(l)
}
/// Sem `id`, cria. Com `nome` vazio, apaga (as obras continuam na estante).
#[tauri::command]
fn lista_salva(s: State<App>, id: Option<i64>, nome: String) -> R<i64> {
    let c = s.db.lock().unwrap();
    let n: String = nome.trim().chars().take(60).collect();
    match (id, n.is_empty()) {
        (Some(i), true) => c.execute("DELETE FROM listas WHERE id=?1", [i]).map(|_| i).map_err(e),
        (Some(i), false) => c.execute("UPDATE listas SET nome=?2 WHERE id=?1", params![i, n]).map(|_| i).map_err(e),
        (None, true) => Err("Dê um nome para a lista.".into()),
        (None, false) => {
            if c.query_row("SELECT 1 FROM listas WHERE nome=?1 COLLATE NOCASE", [&n], |_| Ok(())).is_ok() {
                return Err("Você já tem uma lista com esse nome.".into());
            }
            c.execute("INSERT INTO listas(nome,ts) VALUES(?1,?2)", params![n, db::now()]).map_err(e)?;
            Ok(c.last_insert_rowid())
        }
    }
}
#[tauri::command]
fn lista_poe(s: State<App>, id: i64, item: i64, tem: bool) -> R<()> {
    let c = s.db.lock().unwrap();
    if tem { c.execute("INSERT OR IGNORE INTO na_lista(lista,item,ts) VALUES(?1,?2,?3)", params![id, item, db::now()]) } else { c.execute("DELETE FROM na_lista WHERE lista=?1 AND item=?2", [id, item]) }.map(|_| ()).map_err(e)
}

/// Nada aberto e nenhum trabalho no meio: da para trocar de versao sem ninguem notar.
pub fn parado(app: &AppHandle) -> bool {
    let a = app.state::<App>();
    let on = db::setting(&a.db.lock().unwrap(), "att_sozinho").as_deref() != Some("0");
    on && app.webview_windows().is_empty() && !local::JOGANDO.load(Ordering::SeqCst) && !a.syncing.load(Ordering::SeqCst) && !corte::ocupado(app)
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

fn areas(app: &AppHandle) -> Vec<std::path::PathBuf> {
    if let Ok(p) = std::env::var("TG_AREA") {
        return vec![p.into()];
    }
    // os atalhos que valem para todos os usuarios ficam na Area de Trabalho publica
    app.path().desktop_dir().ok().into_iter().chain(std::env::var("PUBLIC").ok().map(|p| std::path::Path::new(&p).join("Desktop"))).collect()
}

#[tauri::command]
async fn area_trabalho(app: AppHandle) -> R<Vec<Value>> {
    bg(move || {
        sys::init();
        let mut v = stores::area(&areas(&app));
        let ids: Vec<i64> = v.iter().filter_map(|g| g["source_id"].as_str()?.parse().ok()).collect();
        if !ids.is_empty() {
            let caps = api::steam_covers(&ids);
            for g in &mut v {
                if let Some(c) = g["source_id"].as_str().and_then(|x| x.parse().ok()).and_then(|i: i64| caps.get(&i)) {
                    g["cover"] = json!(c);
                }
            }
        }
        Ok(v)
    })
    .await
}

/// Liga o jogo a um atalho da Area de Trabalho (`path`), a um programa escolhido na janela do Windows, ou desliga.
/// O app guarda uma copia do atalho: apagar o da Area de Trabalho nao atrapalha. Devolve false se a pessoa cancelou.
#[tauri::command]
async fn jogo_atalho(app: AppHandle, s: State<'_, App>, id: i64, path: Option<String>, tirar: bool) -> R<bool> {
    let a = s.inner().clone();
    bg(move || {
        let (mut abre, mut exe) = (None, None);
        if let Some(p) = path {
            sys::init();
            let g = stores::area(&areas(&app)).into_iter().find(|g| g["path"] == json!(p)).ok_or("Esse atalho não está mais na Área de Trabalho.")?;
            exe = g["exe"].as_str().map(String::from);
            let e2 = std::path::Path::new(&p).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            abre = Some(if e2 == "exe" { p } else {
                let d = a.dir.join("atalhos");
                std::fs::create_dir_all(&d).map_err(e)?;
                let c = d.join(format!("{id}.{e2}"));
                std::fs::copy(&p, &c).map_err(|_| "Não consegui guardar o atalho.")?;
                c.display().to_string()
            });
        } else if !tirar {
            let Some(p) = escolhe(&app, "Qual é o programa do jogo?", false, &["exe"]) else { return Ok(false) };
            if !p.to_lowercase().ends_with(".exe") {
                return Err("Escolha o programa do jogo, um arquivo .exe.".into());
            }
            exe = std::path::Path::new(&p).file_name().map(|x| x.to_string_lossy().to_string());
            abre = Some(p);
        }
        a.db.lock().unwrap().execute("UPDATE items SET abre=?2, exe=CASE WHEN COALESCE(exe,'')='' THEN COALESCE(?3,exe) ELSE exe END WHERE id=?1 AND kind='jogo'", params![id, abre, exe]).map_err(e)?;
        let _ = app.emit("changed", ());
        Ok(true)
    })
    .await
}

fn menus() -> Vec<std::path::PathBuf> {
    if let Ok(p) = std::env::var("TG_MENU") {
        return vec![p.into()];
    }
    ["APPDATA", "ProgramData"].iter().filter_map(|k| std::env::var(k).ok()).map(|p| std::path::Path::new(&p).join(r"Microsoft\Windows\Start Menu\Programs")).collect()
}

/// Programas que podem abrir junto com um jogo. Os icones vem depois, so dos que aparecem na tela.
#[tauri::command]
async fn programas(app: AppHandle) -> R<Vec<Value>> {
    bg(move || { sys::init(); Ok(stores::programas(&areas(&app), &menus())) }).await
}
#[tauri::command]
async fn icone(path: String) -> R<Option<String>> {
    bg(move || {
        let l = path.to_lowercase();
        if ![".lnk", ".exe"].iter().any(|x| l.ends_with(x)) {
            return Ok(None);
        }
        sys::init();
        Ok(sys::file_icon(&path, 64))
    })
    .await
}

/// Poe (`path` da lista, ou escolhido na janela do Windows) ou tira (`tirar` = posicao) um programa que abre junto.
#[tauri::command]
async fn junto(app: AppHandle, s: State<'_, App>, id: i64, path: Option<String>, tirar: Option<usize>) -> R<Option<Vec<Value>>> {
    let a = s.inner().clone();
    bg(move || {
        let le = || -> Vec<Value> { a.db.lock().unwrap().query_row("SELECT junto FROM items WHERE id=?1", [id], |r| r.get::<_, Option<String>>(0)).ok().flatten().and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default() };
        let mut l = le();
        if let Some(n) = tirar {
            if n < l.len() {
                l.remove(n);
            }
        } else {
            sys::init();
            let mut x = match path {
                Some(p) => stores::programas(&areas(&app), &menus()).into_iter().find(|x| x["path"] == json!(p)).ok_or("Esse programa não está mais aí.")?,
                None => {
                    let Some(p) = escolhe(&app, "Qual programa abre junto?", false, &["exe"]) else { return Ok(None) };
                    let n = std::path::Path::new(&p);
                    if !p.to_lowercase().ends_with(".exe") {
                        return Err("Escolha um programa, um arquivo .exe.".into());
                    }
                    json!({"nome": n.file_stem().map(|x| x.to_string_lossy().to_string()), "path": p, "exe": n.file_name().map(|x| x.to_string_lossy().to_string())})
                }
            };
            if l.iter().any(|y| y["nome"] == x["nome"]) {
                return Err("Esse já abre junto.".into());
            }
            let p = x["path"].as_str().unwrap_or("").to_string();
            x["icone"] = json!(sys::file_icon(&p, 64));
            if p.to_lowercase().ends_with(".lnk") {
                // copia: apagar o atalho original nao atrapalha
                let d = a.dir.join("atalhos");
                std::fs::create_dir_all(&d).map_err(e)?;
                let c = d.join(format!("junto-{}.lnk", &update::sha(p.as_bytes())[..12]));
                std::fs::copy(&p, &c).map_err(|_| "Não consegui guardar o atalho.")?;
                x["path"] = json!(c.display().to_string());
            }
            l.push(x);
        }
        a.db.lock().unwrap().execute("UPDATE items SET junto=?2 WHERE id=?1 AND kind='jogo'", params![id, json!(l).to_string()]).map_err(e)?;
        Ok(Some(l))
    })
    .await
}

/// Quando cada jogo esteve aberto (ou foi aberto pelo app) pela ultima vez.
static JUNTO: std::sync::LazyLock<Mutex<std::collections::HashMap<i64, Instant>>> = std::sync::LazyLock::new(Default::default);

/// O jogo foi aberto por fora do app: abre junto o que a pessoa escolheu.
/// Num jogo que fecha a cada partida, so vale de novo depois de meia hora parado.
fn junto_por_fora(a: &App, id: i64) {
    let faz_pouco = JUNTO.lock().unwrap().insert(id, Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_secs(1800));
    let c = a.db.lock().unwrap();
    if faz_pouco || db::setting(&c, "junto_fora").as_deref() == Some("0") {
        return;
    }
    let l: Vec<Value> = c.query_row("SELECT junto FROM items WHERE id=?1", [id], |r| r.get::<_, Option<String>>(0)).ok().flatten().and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
    drop(c);
    abre_junto(&l);
}

/// Abre o que a pessoa pediu para abrir junto, menos o que ja esta aberto.
fn abre_junto(l: &[Value]) {
    if l.is_empty() {
        return;
    }
    let abertos: Vec<String> = sys::procs().iter().map(|x| x.to_lowercase()).collect();
    for x in l {
        let (p, exe) = (x["path"].as_str().unwrap_or(""), x["exe"].as_str().unwrap_or("").to_lowercase());
        if !exe.is_empty() && abertos.contains(&exe) {
            continue;
        }
        if p == "spotify:" {
            sys::open(p);
        } else if [".lnk", ".exe"].iter().any(|e| p.to_lowercase().ends_with(e)) && std::path::Path::new(p).is_file() {
            sys::open_file(p, true);
        }
    }
}

#[tauri::command]
fn jogo_dados(s: State<App>, id: i64) -> R<Value> {
    leve1(db::jogo(&s.db.lock().unwrap(), id))
}

/* ---------- continuacoes e temporada ---------- */

#[tauri::command]
fn continuacoes(s: State<App>) -> Vec<Value> {
    temporada::lista(&s.db.lock().unwrap())
}
#[tauri::command]
fn continua_nao(s: State<App>, id: String) -> R<()> {
    s.db.lock().unwrap().execute("UPDATE continua SET ignora=1 WHERE id=?1", [id]).map(|_| ()).map_err(e)
}
#[tauri::command]
fn continua_volta(app: AppHandle, s: State<App>, id: String) -> R<i64> {
    let i = temporada::volta(&s.db.lock().unwrap(), &id)?;
    // busca os episodios da temporada nova
    let a = s.inner().clone();
    std::thread::spawn(move || { sync::run(&a.db, Some(i)); let _ = app.emit("changed", ()); });
    Ok(i)
}
#[tauri::command]
async fn animes_da_temporada(ano: i64, estacao: String) -> R<Value> {
    bg(move || temporada::temporada(ano, &estacao)).await
}

/// Abre o jogo: pelo atalho que a pessoa marcou ou, sem ele, pelo link da loja.
#[tauri::command]
async fn jogar(s: State<'_, App>, id: i64) -> R<()> {
    let a = s.inner().clone();
    bg(move || {
        let (abre, link, junto): (Option<String>, Option<String>, Option<String>) = a.db.lock().unwrap().query_row("SELECT abre, link, junto FROM items WHERE id=?1 AND kind='jogo'", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|_| "Esse jogo saiu da estante.")?;
        let l: Vec<Value> = junto.and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
        JUNTO.lock().unwrap().insert(id, Instant::now());
        if !l.is_empty() {
            sys::init();
            abre_junto(&l);
        }
        if let Some(p) = abre.filter(|p| [".lnk", ".url", ".exe"].iter().any(|x| p.to_lowercase().ends_with(x))) {
            if std::path::Path::new(&p).is_file() {
                sys::init();
                return if sys::open_file(&p, false) { Ok(()) } else { Err("O Windows não abriu o jogo. Ele ainda está instalado?".into()) };
            }
            if link.is_none() {
                return Err("Não achei mais o programa desse jogo. Escolha de novo na ficha.".into());
            }
        }
        open_url(link.ok_or("Escolha na ficha como abrir esse jogo.")?)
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
    let mut u = json!(url);
    imagens::inteira(&mut u);
    db::set_image(&s.db.lock().unwrap(), &tipo, id, &chave, u.as_str())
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
        u.check(&app, false);
        Ok(u.state())
    })
    .await
}

#[tauri::command]
async fn install_update(app: AppHandle) -> R<()> {
    bg(move || app.state::<update::Updater>().install(&app, false)).await
}

#[tauri::command]
fn changelog() -> &'static str {
    update::CHANGELOG
}

/* ---------- clipes ---------- */

fn videos_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    std::env::var("TG_VIDEOS").ok().map(Into::into).or_else(|| app.path().video_dir().ok())
}

fn mapa(c: &Connection, k: &str) -> serde_json::Map<String, Value> {
    db::setting(c, k).and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default()
}

#[tauri::command]
async fn clipes(app: AppHandle, s: State<'_, App>) -> R<Value> {
    local::ADIANTA.store(true, Ordering::SeqCst);
    let a = s.inner().clone();
    bg(move || {
        let v = videos_dir(&app);
        let fontes = local::fontes(&a.db.lock().unwrap(), v.clone());
        let mut l = local::clipes(&fontes, v); // sem segurar o banco enquanto le o disco
        let c = a.db.lock().unwrap();
        local::por_jogo(&c, &mut l, &mapa(&c, "clip_alias"), &mapa(&c, "clip_mover"));
        local::com_nome(&c, &mut l);
        Ok(json!({"fontes": fontes, "clipes": l}))
    })
    .await
}

/// Poe um clipe em outro jogo, ou renomeia a sessao inteira (`de`), o que tambem junta duas sessoes.
#[tauri::command]
fn clip_jogo(s: State<App>, path: Option<String>, de: Option<String>, jogo: String) -> R<()> {
    let c = s.db.lock().unwrap();
    let jogo = jogo.trim();
    if jogo.is_empty() {
        return Err("Escreva o nome do jogo.".into());
    }
    let (k, chave) = match (path, de) {
        (Some(p), _) => ("clip_mover", p),
        (_, Some(d)) => {
            // quem ja apontava para a sessao antiga vai junto
            for k in ["clip_alias", "clip_mover"] {
                let mut m = mapa(&c, k);
                m.values_mut().filter(|v| v.as_str() == Some(d.as_str())).for_each(|v| *v = json!(jogo));
                db::set_setting(&c, k, &Value::Object(m).to_string()).map_err(e)?;
            }
            ("clip_alias", local::chave(&d))
        }
        _ => return Ok(()),
    };
    let mut m = mapa(&c, k);
    m.insert(chave, json!(jogo));
    db::set_setting(&c, k, &Value::Object(m).to_string()).map_err(e)
}

/// `id` = nvidia, discord ou extra. Devolve false se a pessoa cancelou.
#[tauri::command]
async fn clip_pasta(app: AppHandle, s: State<'_, App>, id: String, tirar: Option<String>) -> R<bool> {
    let a = s.inner().clone();
    bg(move || {
        if let Some(p) = tirar {
            let c = a.db.lock().unwrap();
            if id == "extra" {
                let mut l: Vec<String> = db::setting(&c, "clip_extras").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
                l.retain(|x| *x != p);
                db::set_setting(&c, "clip_extras", &json!(l).to_string()).map_err(e)?;
            } else {
                db::set_setting(&c, match id.as_str() { "discord" => "clip_discord", "tsuzuku" => "clip_tsuzuku", _ => "clip_nvidia" }, "").map_err(e)?;
            }
            return Ok(true);
        }
        let Some(p) = escolhe(&app, "Pasta dos clipes", true, &[]) else { return Ok(false) };
        let c = a.db.lock().unwrap();
        match id.as_str() {
            "nvidia" => db::set_setting(&c, "clip_nvidia", &p),
            "discord" => db::set_setting(&c, "clip_discord", &p),
            "tsuzuku" => db::set_setting(&c, "clip_tsuzuku", &p),
            _ => {
                let mut l: Vec<String> = db::setting(&c, "clip_extras").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
                if !l.contains(&p) {
                    l.push(p);
                }
                db::set_setting(&c, "clip_extras", &json!(l).to_string())
            }
        }
        .map_err(e)?;
        Ok(true)
    })
    .await
}

/// Nome e estrela de um ou mais clipes. `nome` vazio tira o nome.
#[tauri::command]
fn clip_marca(s: State<App>, paths: Vec<String>, fav: Option<bool>, nome: Option<String>) -> R<()> {
    let mut c = s.db.lock().unwrap();
    let t = c.transaction().map_err(e)?;
    for p in paths {
        let Ok(m) = std::fs::metadata(&p) else { continue };
        let k = local::clip_chave(&p, m.len());
        t.execute("INSERT OR IGNORE INTO clips(key) VALUES(?1)", [&k]).map_err(e)?;
        if let Some(f) = fav {
            t.execute("UPDATE clips SET fav=?2 WHERE key=?1", params![k, f as i64]).map_err(e)?;
        }
        if let Some(n) = &nome {
            let n: String = n.trim().chars().take(120).collect();
            t.execute("UPDATE clips SET nome=NULLIF(?2,'') WHERE key=?1", params![k, n]).map_err(e)?;
        }
        t.execute("DELETE FROM clips WHERE key=?1 AND nome IS NULL AND fav=0 AND tipo IS NULL", [&k]).map_err(e)?;
    }
    t.commit().map_err(e)
}

/// So clipes que estao nas pastas de clipes podem ir para a Lixeira. Devolve quantos foram e quantos ficaram.
#[tauri::command]
async fn clip_apaga(app: AppHandle, s: State<'_, App>, paths: Vec<String>) -> R<Value> {
    let a = s.inner().clone();
    bg(move || {
        let v = videos_dir(&app);
        let f = local::fontes(&a.db.lock().unwrap(), v.clone());
        let tem: std::collections::HashSet<String> = local::clipes(&f, v).iter().filter_map(|x| x["path"].as_str().map(String::from)).collect();
        let aberto = player::tocando(&app);
        let l: Vec<String> = paths.iter().filter(|p| tem.contains(*p) && aberto.as_ref() != Some(p)).cloned().collect();
        if l.is_empty() {
            return Err(if aberto.is_some() { "Feche o clipe no player antes de apagar." } else { "Esses clipes não estão mais aí." }.into());
        }
        let r = sys::lixeira(&l);
        let foram = l.iter().filter(|p| !std::path::Path::new(p).exists()).count();
        if foram == 0 {
            r?;
            return Err("O Windows não mandou nenhum clipe para a Lixeira.".into());
        }
        Ok(json!({"foram": foram, "ficaram": paths.len() - foram}))
    })
    .await
}

/* ---------- cortar e juntar ---------- */

#[tauri::command]
async fn corta(app: AppHandle, s: State<'_, App>, partes: Vec<corte::Parte>, limite: u64, mudo: bool, faixas: Option<Vec<usize>>, fx: Option<corte::Fx>, mont: Option<corte::Mont>, nome: String, jogo: String) -> R<Value> {
    let a = s.inner().clone();
    bg(move || corte::faz(&app, &a, partes, limite, mudo, faixas, fx.unwrap_or_default(), mont, nome, jogo)).await
}
#[tauri::command]
fn corta_para(app: AppHandle) {
    corte::para(&app)
}

/// Musica do PC para a montagem.
#[tauri::command]
async fn escolhe_musica(app: AppHandle) -> R<Option<String>> {
    bg(move || Ok(escolhe(&app, "Música de fundo", false, &["mp3", "m4a", "flac", "ogg", "opus", "wav", "aac", "wma"]))).await
}
#[tauri::command]
async fn quadro(s: State<'_, App>, path: String, t: f64) -> R<Option<String>> {
    let a = s.inner().clone();
    bg(move || Ok(player::mpv(&a).and_then(|m| local::quadro(&a.dir, &path, t, &m)))).await
}
#[tauri::command]
async fn duracao(s: State<'_, App>, path: String) -> R<f64> {
    let a = s.inner().clone();
    bg(move || Ok(player::mpv(&a).and_then(|m| corte::sonda(&m, &path)).map(|i| i.dur).unwrap_or(0.0))).await
}
#[tauri::command]
async fn faixas_nome(path: String) -> R<Vec<String>> {
    bg(move || Ok(mp4::nomes(std::path::Path::new(&path)))).await
}

/// Os momentos barulhentos de um clipe.
#[tauri::command]
async fn momentos(s: State<'_, App>, path: String) -> R<Vec<(f64, f64)>> {
    let a = s.inner().clone();
    bg(move || Ok(player::mpv(&a).map(|m| local::momentos(&a.dir, &path, &m)).unwrap_or_default())).await
}

/// Refaz os clipes num tamanho menor, em segundo plano. So vale para clipes das pastas de clipes.
#[tauri::command]
async fn diminui(app: AppHandle, s: State<'_, App>, paths: Vec<String>, menor: bool) -> R<Value> {
    let a = s.inner().clone();
    bg(move || {
        let v = videos_dir(&app);
        let f = local::fontes(&a.db.lock().unwrap(), v.clone());
        let tem: std::collections::HashSet<String> = local::clipes(&f, v).iter().filter_map(|x| x["path"].as_str().map(String::from)).collect();
        let aberto = player::tocando(&app);
        let l: Vec<String> = paths.into_iter().filter(|p| tem.contains(p) && aberto.as_ref() != Some(p)).collect();
        let (n, livre, igual) = corte::diminui(&app, &a, l, menor)?;
        if !app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) {
            sys::toast("Clipes menores", &format!("{n} {} e {:.1} GB a menos.", if n == 1 { "clipe refeito" } else { "clipes refeitos" }, livre as f64 / 1e9).replace('.', ",").replace("menos,", "menos."));
        }
        Ok(json!({"n": n, "livre": livre, "igual": igual}))
    })
    .await
}

/* ---------- a pasta dos baixados ---------- */

fn pastas_clipes(app: &AppHandle, a: &App) -> Vec<std::path::PathBuf> {
    let v = videos_dir(app);
    let l = local::fontes(&a.db.lock().unwrap(), v.clone());
    // a pasta Videos inteira pode ser a do NVIDIA App, e nela tambem cabe anime
    l.iter().filter_map(|f| f["pasta"].as_str().map(std::path::PathBuf::from)).filter(|p| Some(p) != v.as_ref()).collect()
}

/// Olha as pastas e avisa do que chegou.
fn olha_baixados(app: &AppHandle, a: &App) -> R<()> {
    let av = baixados::procura(a, &pastas_clipes(app, a))?;
    if av.is_empty() {
        return Ok(());
    }
    if db::setting(&a.db.lock().unwrap(), "av_baixado").as_deref() != Some("0") {
        for (id, t, x, ler) in av.iter().take(3) {
            sys::toast_botao(t, x, &format!("assistir/{id}"), Some((if *ler { "Ler" } else { "Assistir" }, &format!("assistir/{id}"))));
        }
        if av.len() > 3 {
            sys::toast("Baixados", &format!("E mais {} obras com arquivo novo. Veja em Hoje.", av.len() - 3));
        }
    }
    let _ = app.emit("changed", ());
    Ok(())
}

#[tauri::command]
fn baixados_ver(s: State<App>) -> Value {
    baixados::estado(&s.db.lock().unwrap())
}
#[tauri::command]
fn prontos(s: State<App>) -> Vec<Value> {
    baixados::prontos(&s.db.lock().unwrap())
}
/// Sem `tirar`, abre a janela para escolher. Devolve null se a pessoa cancelou.
#[tauri::command]
async fn baixados_pasta(app: AppHandle, s: State<'_, App>, tirar: Option<String>) -> R<Option<Value>> {
    let a = s.inner().clone();
    bg(move || {
        let p = if tirar.is_none() { let Some(p) = escolhe(&app, "Onde ficam os seus baixados?", true, &[]) else { return Ok(None) }; Some(p) } else { None };
        baixados::muda_pasta(&a.db.lock().unwrap(), p.as_deref(), tirar.as_deref())?;
        olha_baixados(&app, &a)?;
        let _ = app.emit("changed", ());
        Ok(Some(baixados::estado(&a.db.lock().unwrap())))
    })
    .await
}
/// Diz de qual obra e o grupo (0 = ignorar) e olha de novo. Sem `chave`, so olha; com `voltar`, mostra os ignorados.
#[tauri::command]
async fn baixados_liga(app: AppHandle, s: State<'_, App>, chave: Option<String>, id: Option<i64>, voltar: bool) -> R<Value> {
    let a = s.inner().clone();
    bg(move || {
        if chave.is_some() || voltar {
            baixados::liga(&a.db.lock().unwrap(), chave.as_deref(), id)?;
        }
        olha_baixados(&app, &a)?;
        Ok(baixados::estado(&a.db.lock().unwrap()))
    })
    .await
}

/* ---------- status no Discord ---------- */

#[tauri::command]
async fn discord_liga(s: State<'_, App>, id: Option<String>) -> R<()> {
    let a = s.inner().clone();
    bg(move || discord::ligar(&a, id)).await
}

#[tauri::command]
async fn miniatura(s: State<'_, App>, path: String) -> R<Value> {
    let a = s.inner().clone();
    // com a partida rolando, so mostra as que ja estao prontas
    let mpv = if local::EM_JOGO.load(Ordering::SeqCst) { None } else { player::mpv(&a) };
    bg(move || Ok(local::miniatura(&a.dir, &path, mpv))).await
}

#[tauri::command]
fn arquivo(path: String, copiar: bool) -> R<()> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("Esse arquivo não está mais aí.".into());
    }
    if if copiar { sys::copy_file(&path) } else { sys::reveal(&path) } { Ok(()) } else { Err("O Windows não deixou. Tente de novo.".into()) }
}

/* ---------- arquivos no PC ---------- */

/// Janela do Windows para escolher pasta ou arquivo.
fn escolhe(app: &AppHandle, titulo: &str, pasta: bool, tipos: &[&str]) -> Option<String> {
    if let Ok(p) = std::env::var("TG_ESCOLHE") {
        return std::fs::read_to_string(p).ok().filter(|p| cfg!(debug_assertions) && !p.is_empty());
    }
    #[cfg(windows)]
    {
        let mut d = rfd::FileDialog::new().set_title(titulo);
        if let Some(w) = ["player", "main"].iter().filter_map(|n| app.get_webview_window(n)).find(|w| w.is_focused().unwrap_or(false)).or_else(|| app.get_webview_window("main")) {
            d = d.set_parent(&w);
        }
        if !tipos.is_empty() {
            d = d.add_filter("Arquivos que o app abre", tipos);
        }
        return if pasta { d.pick_folder() } else { d.pick_file() }.map(|p| p.display().to_string());
    }
    #[allow(unreachable_code)]
    {
        let _ = (app, titulo, pasta, tipos);
        None
    }
}

/// Liga a obra a uma pasta ou arquivo do PC. Devolve a lista do que achou.
#[tauri::command]
async fn local_poe(app: AppHandle, s: State<'_, App>, id: i64, pasta: bool, tirar: bool) -> R<Option<Vec<Value>>> {
    let a = s.inner().clone();
    bg(move || {
        let kind: String = a.db.lock().unwrap().query_row("SELECT kind FROM items WHERE id=?1", [id], |r| r.get(0)).map_err(e)?;
        let ler = matches!(kind.as_str(), "manga" | "manhua" | "manhwa");
        let p = if tirar { None } else {
            let Some(p) = escolhe(&app, if pasta { "Onde está essa obra?" } else { "Qual é o arquivo?" }, pasta, if ler { &["cbz", "zip", "cbr", "rar", "pdf", "epub"] } else { &local::VIDEO }) else { return Ok(None) };
            Some(p)
        };
        let c = a.db.lock().unwrap();
        let antes: Option<String> = c.query_row("SELECT local FROM items WHERE id=?1", [id], |r| r.get(0)).map_err(e)?;
        c.execute("UPDATE items SET local=?2 WHERE id=?1", rusqlite::params![id, p]).map_err(e)?;
        let l = local::lista(&c, id)?;
        if l.is_empty() && !tirar {
            c.execute("UPDATE items SET local=?2 WHERE id=?1", rusqlite::params![id, antes]).map_err(e)?;
            return Err(if ler { "Não achei capítulos nessa pasta. Vale pasta com imagens, .cbz ou .zip." } else { "Não achei nenhum vídeo nessa pasta." }.into());
        }
        drop(c);
        let _ = app.emit("changed", ());
        Ok(Some(l))
    })
    .await
}

#[tauri::command]
async fn local_lista(s: State<'_, App>, id: i64) -> R<Value> {
    let a = s.inner().clone();
    bg(move || {
        let c = a.db.lock().unwrap();
        let l = local::lista(&c, id)?;
        Ok(json!({"prox": local::proximo(&c, id, &l), "lista": l}))
    })
    .await
}

/// Abre no player ou no leitor. Sem `path`, continua de onde parou; sem `id`, e um video solto.
#[tauri::command]
async fn assistir(app: AppHandle, s: State<'_, App>, id: Option<i64>, path: Option<String>, lista: Option<Vec<String>>, nomes: Option<Vec<String>>, titulo: Option<String>) -> R<()> {
    let a = s.inner().clone();
    bg(move || {
        let Some(id) = id else {
            let nome = |p: &str| std::path::Path::new(p).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let path = match path {
                Some(p) => p,
                None => match escolhe(&app, "Abrir um vídeo", false, &local::VIDEO) { Some(p) => p, None => return Ok(()) },
            };
            let ap: std::collections::HashMap<String, String> = lista.iter().flatten().cloned().zip(nomes.into_iter().flatten()).collect();
            let l: Vec<String> = lista.filter(|l| l.contains(&path)).unwrap_or_else(|| vec![path.clone()]);
            let l: Vec<String> = l.into_iter().filter(|p| local::is_video(std::path::Path::new(p))).collect();
            let idx = l.iter().position(|p| *p == path).ok_or("Esse arquivo não é um vídeo.")?;
            return player::abre(&app, player::Fila { titulo: titulo.unwrap_or_else(|| nome(&path)), videos: l.iter().map(|p| json!({"path": p, "nome": ap.get(p).cloned().unwrap_or_else(|| nome(p))})).collect(), idx, kind: "clipe".into(), item: None });
        };
        abre_obra(&app, &a, id, path)
    })
    .await
}

fn abre_obra(app: &AppHandle, a: &App, id: i64, path: Option<String>) -> R<()> {
        let (kind, title, l, prox) = {
            let c = a.db.lock().unwrap();
            let (k, t): (String, String) = c.query_row("SELECT kind, title FROM items WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|_| "Essa obra saiu da estante.")?;
            let l = local::lista(&c, id)?;
            let p = local::proximo(&c, id, &l);
            (k, t, l, p)
        };
        let idx = path.and_then(|p| l.iter().position(|x| x["path"] == json!(p))).unwrap_or(prox);
        let v = l.get(idx).ok_or("Escolha antes a pasta ou o arquivo dessa obra.")?;
        match v["tipo"].as_str() {
            Some("video") => player::abre(app, player::Fila { item: Some(id), titulo: title, kind, videos: l, idx }),
            Some("fora") => { sys::open(v["path"].as_str().unwrap_or("")); Ok(()) }
            _ => mangapc(app, id, title, kind, l, idx),
        }
}

/* ---------- player ---------- */

/// O player abre ja com o painel de cortar.
static CORTAR: AtomicBool = AtomicBool::new(false);
#[tauri::command]
fn pl_cortar(app: AppHandle, abrir: bool) -> bool {
    if abrir {
        CORTAR.store(true, Ordering::SeqCst);
        let _ = app.emit_to("player", "pl_cortar", ());
        return true;
    }
    CORTAR.swap(false, Ordering::SeqCst)
}

#[tauri::command]
async fn pl_inicia(app: AppHandle, s: State<'_, App>) -> R<()> {
    let a = s.inner().clone();
    bg(move || player::inicia(&app, &a)).await
}
#[tauri::command]
fn pl_estado(app: AppHandle) -> Value {
    player::estado(&app)
}
#[tauri::command]
async fn pl_cmd(app: AppHandle, args: Value) -> R<Value> {
    bg(move || player::comando(&app, args)).await
}
/// Onde fica a abertura do episodio aberto. Na primeira vez, ouve o arquivo para achar.
#[tauri::command]
async fn pl_abertura(app: AppHandle, s: State<'_, App>) -> R<Value> {
    let a = s.inner().clone();
    bg(move || Ok(match player::atual(&app) { Some((id, p, _)) => abertura::estado(&a, id, &p), None => Value::Null })).await
}
#[tauri::command]
async fn pl_abertura_marca(app: AppHandle, s: State<'_, App>, de: f64, ate: f64) -> R<Value> {
    let a = s.inner().clone();
    bg(move || {
        let (id, p, l) = player::atual(&app).ok_or("Isso vale para episódios da sua estante.")?;
        abertura::marca(&app, &a, id, &p, de, ate, l)?;
        Ok(abertura::estado(&a, id, &p))
    })
    .await
}
#[tauri::command]
fn pl_abertura_tira(app: AppHandle, s: State<App>) -> R<()> {
    let (id, ..) = player::atual(&app).ok_or("O player fechou.")?;
    abertura::esquece(s.inner(), id)
}

#[tauri::command]
async fn pl_vai(app: AppHandle, idx: usize) -> R<()> {
    bg(move || player::vai(&app, idx)).await
}
#[tauri::command]
async fn pl_junta(app: AppHandle, legenda: bool) -> R<bool> {
    bg(move || {
        let tipos: Vec<&str> = if legenda { local::LEGENDA.to_vec() } else { local::AUDIO.iter().chain(local::VIDEO.iter()).copied().collect() };
        let Some(p) = escolhe(&app, if legenda { "Escolha a legenda" } else { "Escolha o áudio da dublagem" }, false, &tipos) else { return Ok(false) };
        player::junta(&app, legenda, &p).map(|_| true)
    })
    .await
}
/// Tela cheia, por cima das outras ou janelinha no canto.
#[tauri::command]
async fn pl_janela(window: tauri::WebviewWindow, cheia: Option<bool>, mini: Option<bool>) -> R<bool> {
    if window.label() != "player" {
        return Ok(false);
    }
    if let Some(c) = cheia {
        window.set_fullscreen(c).map_err(e)?;
        let _ = window.set_focus();
    }
    if let Some(m) = mini {
        window.set_fullscreen(false).map_err(e)?;
        window.set_always_on_top(m).map_err(e)?;
        let (w, h) = if m { (480.0, 270.0) } else { (1180.0, 720.0) };
        window.set_size(tauri::LogicalSize::new(w, h)).map_err(e)?;
        if let (true, Ok(Some(t))) = (m, window.current_monitor()) {
            let (k, p, s) = (t.scale_factor(), t.position(), t.size());
            let _ = window.set_position(tauri::PhysicalPosition::new(p.x + s.width as i32 - ((w + 34.0) * k) as i32, p.y + s.height as i32 - ((h + 110.0) * k) as i32));
        } else {
            let _ = window.center();
        }
    }
    window.is_fullscreen().map_err(e)
}

/* ---------- leitor de capitulos do PC ---------- */

#[derive(Default)]
struct MangaPc(Mutex<Value>);

fn mangapc(app: &AppHandle, id: i64, title: String, kind: String, l: Vec<Value>, idx: usize) -> R<()> {
    app.state::<local::Manga>().0.lock().unwrap().clear();
    *app.state::<MangaPc>().0.lock().unwrap() = json!({"item": id, "titulo": title, "kind": kind, "caps": l, "idx": idx});
    if let Some(w) = app.get_webview_window("mangapc") {
        let _ = (w.set_title(&format!("{title} - Tsuzuku")), w.unminimize(), w.show(), w.set_focus());
        let _ = app.emit_to("mangapc", "abrir", ());
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "mangapc", WebviewUrl::App("mangapc.html".into())).title(format!("{title} - Tsuzuku")).inner_size(1000.0, 900.0).min_inner_size(420.0, 480.0).center().build().map(|_| ()).map_err(e)
}

#[tauri::command]
fn cap_estado(s: State<MangaPc>) -> Value {
    s.0.lock().unwrap().clone()
}

/// Abre o capitulo `idx` e diz quantas paginas tem e em qual a pessoa parou.
#[tauri::command]
async fn cap_abre(app: AppHandle, s: State<'_, App>, idx: usize) -> R<Value> {
    let a = s.inner().clone();
    bg(move || {
        let st = app.state::<MangaPc>();
        let v = st.0.lock().unwrap()["caps"][idx].clone();
        let p = v["path"].as_str().ok_or("Acabou a lista de capítulos.")?;
        if v["tipo"] == "fora" {
            sys::open(p);
            return Err("Esse formato abre no programa padrão do Windows.".into());
        }
        let n = app.state::<local::Manga>().poe(idx, p)?;
        st.0.lock().unwrap()["idx"] = json!(idx);
        let pos: f64 = a.db.lock().unwrap().query_row("SELECT pos FROM videos WHERE path=?1 AND pos<dur-1", [p], |r| r.get(0)).unwrap_or(0.0);
        Ok(json!({"n": n, "pos": pos, "cap": v}))
    })
    .await
}

/// Deixa o capitulo seguinte pronto enquanto a pessoa le este. Devolve quantas paginas ele tem.
#[tauri::command]
async fn cap_adianta(app: AppHandle, idx: usize) -> R<usize> {
    bg(move || {
        let v = app.state::<MangaPc>().0.lock().unwrap()["caps"][idx].clone();
        match v["path"].as_str() {
            Some(p) if v["tipo"] != "fora" => app.state::<local::Manga>().poe(idx, p),
            _ => Ok(0),
        }
    })
    .await
}

/// Guarda a pagina; na ultima, marca o capitulo.
#[tauri::command]
fn cap_pagina(app: AppHandle, s: State<App>, idx: usize, pag: usize, total: usize) {
    let e = app.state::<MangaPc>().0.lock().unwrap().clone();
    let (id, v) = (e["item"].as_i64(), &e["caps"][idx]);
    let (Some(id), Some(p)) = (id, v["path"].as_str()) else { return };
    let fim = pag + 1 >= total;
    local::guarda(&s.db.lock().unwrap(), p, Some(id), pag as f64, total as f64, fim);
    if let Some(m) = v["num"].as_f64().filter(|_| fim).and_then(|n| local::terminou(&s, id, None, n)) {
        let _ = app.emit("marquei", m);
        let _ = app.emit("changed", ());
    }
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
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| temporada::continuacoes(&a.db)));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| temporada::series(&a.db)));
        let (av, on) = {
            let c = a.db.lock().unwrap();
            (temporada::avisos(&c), db::setting(&c, "av_continua").as_deref() != Some("0"))
        };
        for (id, t, x) in av.iter().take(if on { 3 } else { 0 }) {
            sys::toast_botao(t, x, "descobrir", Some((if id.starts_with("tv") { "Voltar a ver" } else { "Colocar na fila" }, &format!("fila/{id}"))));
        }
        if on && av.len() > 3 {
            sys::toast_botao("Continuações", &format!("E mais {}. Veja em Descobrir.", av.len() - 3), "descobrir", None);
        }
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
    let mut v = s.now.lock().unwrap().clone();
    imagens::leve(&mut v);
    v
}

#[tauri::command]
async fn media_cmd(player: String, cmd: String) -> R<bool> {
    bg(move || Ok(sys::media_cmd(&player, &cmd))).await
}

#[tauri::command]
fn top(s: State<App>, from: i64, to: i64) -> R<Value> {
    leve1(db::top_music(&s.db.lock().unwrap(), from, to, 50))
}

#[tauri::command]
fn history(s: State<App>) -> R<Vec<Value>> {
    leve(db::rows(&s.db.lock().unwrap(), "SELECT l.id, l.ts, l.seconds, l.app, t.id AS track, t.title, t.artist, t.hidden, c.data AS cover, g.title AS game
        FROM ouvidas l JOIN tracks t ON t.id=l.track LEFT JOIN covers c ON c.key=t.cover LEFT JOIN items g ON g.id=l.game
        WHERE t.hidden=0 ORDER BY l.ts DESC LIMIT 100", &[]))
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
    leve1(db::stats(&s.db.lock().unwrap(), from, to))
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
    let v = db::rows(&s.db.lock().unwrap(), "SELECT k, v FROM settings WHERE k NOT IN ('recs','tel_token','mal_lista','clip_alias','clip_mover','baixados_alias','baixados_sobra','baixados_lidas','continua_ids','ext_alias','ext_falta') AND k NOT LIKE 'recno|%' AND k NOT LIKE 'serie_vi|%'", &[]).map_err(e)?;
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
fn answer_sug(app: &AppHandle, a: &App, k: &str, sim: bool, nota: Option<f64>) -> R<()> {
    match marca_sug(app, a, k, sim, nota)? {
        Some(x) => { pede_nota(app, x); Ok(()) }
        None => Ok(()),
    }
}

/// Marca (ou nao) e, com `nota`, ja guarda ela. Devolve a nota que falta perguntar.
fn marca_sug(app: &AppHandle, a: &App, k: &str, sim: bool, nota: Option<f64>) -> R<Option<Value>> {
    let v = { let mut g = a.sug.lock().unwrap(); if g.as_ref().is_some_and(|v| v["k"] == k) { g.take() } else { None } };
    let _ = app.emit("sug", Value::Null);
    let Some(v) = v.filter(|_| sim) else { return Ok(None) };
    let id = v["id"].as_i64().unwrap_or(0);
    let falta = {
        let c = a.db.lock().unwrap();
        let (t, n) = (v["season"].as_i64().unwrap_or(1), v["num"].as_f64().unwrap_or(0.0));
        db::mark(&c, id, t, n)?;
        mal::enqueue(&c, id);
        if quer_nota(&c) { db::falta_nota(&c, id, Some(t), n) } else { None }
    };
    let _ = app.emit("changed", ());
    let _ = app.emit("marquei", v);
    match (nota, falta) {
        (Some(n), Some(x)) => nota_da(app.clone(), app.state(), id, x["temp"].as_i64().unwrap_or(1), x["num"].as_f64().unwrap_or(0.0), Some(n)).map(|_| None),
        (_, x) => Ok(x),
    }
}

/// Pergunta vinda da extensao, com a pagina ainda aberta: devolve o que ela mostra em cima do video.
/// A mesma pergunta fica no app, para quem preferir responder por la.
pub fn pergunta_ext(app: &AppHandle, a: &App, p: Value) -> Option<Value> {
    let mostra = |marcar: bool, k: &Value| json!({"k": k, "titulo": p["title"], "num": p["num"], "filme": p["kind"] == "filme", "marcar": marcar, "nota": p["nota"]});
    if p["marcar"] == true {
        *a.sug.lock().unwrap() = Some(p.clone());
        if db::setting(&a.db.lock().unwrap(), "auto").as_deref() != Some("sozinho") {
            let _ = app.emit("sug", p.clone());
            return Some(mostra(true, &p["k"]));
        }
        let _ = marca_sug(app, a, p["k"].as_str().unwrap_or(""), true, None);
        if p["nota"] != true {
            return None;
        }
    }
    let v = db::falta_nota(&a.db.lock().unwrap(), p["id"].as_i64()?, p["temp"].as_i64(), p["num"].as_f64()?)?;
    *NOTA.lock().unwrap() = Some(v.clone());
    let _ = app.emit("nota", v.clone());
    Some(mostra(false, &v["k"]))
}

/// A mesma pergunta quando a pagina ja fechou: no app e num aviso do Windows.
pub fn pergunta(app: &AppHandle, a: &App, p: Value) {
    if p["marcar"] == true {
        return propoe(app, a, p);
    }
    // solta o banco antes: ver se a janela esta na frente espera a tela, e a tela pode estar esperando o banco
    let v = db::falta_nota(&a.db.lock().unwrap(), p["id"].as_i64().unwrap_or(0), p["temp"].as_i64(), p["num"].as_f64().unwrap_or(0.0));
    if let Some(v) = v {
        pede_nota(app, v);
    }
}

/// Resposta dada em cima do video. `k` e o codigo da pergunta de marcar ou da nota.
pub fn responde(app: &AppHandle, a: &App, k: &str, sim: bool, nota: Option<f64>) -> R<()> {
    if !k.starts_with('n') {
        marca_sug(app, a, k, sim, nota)?;
        if nota.is_none() {
            // "so marcar" ou "nao": nao insiste na nota
            nota_nao(app.clone());
        }
        return Ok(());
    }
    // "nOBRA-TEMPORADA-NUMERO": vale mesmo se outra pergunta ja tomou o lugar
    let mut p = k[1..].splitn(3, '-');
    let (Some(id), Some(t), Some(n)) = (p.next().and_then(|x| x.parse().ok()), p.next().and_then(|x| x.parse().ok()), p.next().and_then(|x| x.parse().ok())) else { return Err("Pergunta desconhecida.".into()) };
    if nota.is_some() {
        nota_da(app.clone(), app.state(), id, t, n, nota).map(|_| ())
    } else {
        nota_nao(app.clone());
        Ok(())
    }
}

/* ---------- extensao do navegador ---------- */

#[tauri::command]
fn ext_ver(app: AppHandle, s: State<App>) -> Value {
    ext::estado(&app, s.inner())
}
/// Liga ou desliga a conversa com a extensao. Ligar tambem escreve a pasta que o navegador carrega.
#[tauri::command]
fn ext_liga(app: AppHandle, s: State<App>, on: bool) -> R<Value> {
    if on {
        ext::pasta(s.inner())?;
        ext::liga(&app, s.inner())?;
    } else {
        ext::desliga(&app);
    }
    db::set_setting(&s.db.lock().unwrap(), "ext", if on { "1" } else { "0" }).map_err(e)?;
    Ok(ext::estado(&app, s.inner()))
}
#[tauri::command]
fn ext_aponta(app: AppHandle, s: State<App>, chave: String, id: i64) -> R<()> {
    ext::aponta(&s.db.lock().unwrap(), &chave, id)?;
    let _ = app.emit("ext_falta", ());
    Ok(())
}

#[tauri::command]
fn sug(s: State<App>) -> Option<Value> {
    s.sug.lock().unwrap().clone()
}

#[tauri::command]
fn sug_resp(app: AppHandle, s: State<App>, k: String, sim: bool) -> R<()> {
    answer_sug(&app, s.inner(), &k, sim, None)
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
fn add_meta(s: State<App>, tipo: String, valor: f64, periodo: String, item: Option<i64>) -> R<()> {
    if !(0.5..=100_000.0).contains(&valor) {
        return Err("Coloque um número maior que zero.".into());
    }
    s.db.lock().unwrap().execute("INSERT INTO metas(tipo,valor,periodo,item) VALUES(?1,?2,?3,?4)", params![tipo, valor, periodo, item]).map(|_| ()).map_err(e)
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
    let mut u = json!(url);
    imagens::inteira(&mut u);
    if let Some(d) = u.as_str().filter(|u| u.starts_with("data:")) {
        return Ok(d.to_string());
    }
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
/// Liga os atalhos do teclado: a busca rapida e, com a gravacao ligada, o de clipar.
fn set_hotkey(app: &AppHandle, busca: &str, clipe: &str) -> R<()> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let g = app.global_shortcut();
    let _ = g.unregister_all();
    *CLIPE.lock().unwrap() = clipe.parse().ok();
    let mut r = Ok(());
    for k in [busca, clipe] {
        if !k.is_empty() && g.register(k).is_err() {
            r = Err("Outro programa já usa esse atalho. Escolha outro.".to_string());
        }
    }
    r
}
static CLIPE: Mutex<Option<tauri_plugin_global_shortcut::Shortcut>> = Mutex::new(None);

fn teclas(app: &AppHandle, a: &App) -> R<()> {
    let (b, c) = {
        let c = a.db.lock().unwrap();
        let t = if db::setting(&c, "grava").as_deref() == Some("1") { db::setting(&c, "g_tecla").unwrap_or(clipador::TECLA.into()) } else { String::new() };
        (db::setting(&c, "atalho").unwrap_or(ATALHO.into()), t)
    };
    set_hotkey(app, &b, &c)
}

/// Grava a escolha e religa os atalhos; se nao der, volta como estava.
fn troca_tecla(app: &AppHandle, a: &App, k: &str, v: &str) -> R<()> {
    let old = db::setting(&a.db.lock().unwrap(), k);
    db::set_setting(&a.db.lock().unwrap(), k, v).map_err(e)?;
    let r = teclas(app, a);
    if r.is_err() {
        let c = a.db.lock().unwrap();
        match old {
            Some(o) => db::set_setting(&c, k, &o),
            None => c.execute("DELETE FROM settings WHERE k=?1", [k]).map(|_| ()),
        }.map_err(e)?;
        drop(c);
        let _ = teclas(app, a);
    }
    r
}

#[tauri::command]
fn atalho(app: AppHandle, s: State<App>, k: String) -> R<()> {
    troca_tecla(&app, &s, "atalho", &k)
}

/* ---------- gravacao dos jogos ---------- */

#[tauri::command]
fn grava_estado() -> Value {
    let mut e = clipador::estado();
    e["detalhes"] = clipador::detalhes();
    e
}

/// Muda uma escolha da gravacao.
#[tauri::command]
fn grava_muda(app: AppHandle, s: State<App>, k: String, v: String) -> R<()> {
    if !["grava", "g_seg", "g_q", "g_mic", "g_micid", "g_pc", "g_voz", "g_tecla", "g_lol", "g_talvez", "g_som"].contains(&k.as_str()) {
        return Err("Não conheço essa opção.".into());
    }
    let r = if k == "g_tecla" { troca_tecla(&app, &s, &k, &v) } else { db::set_setting(&s.db.lock().unwrap(), &k, &v).map_err(e) };
    if k == "grava" && r.is_ok() && teclas(&app, &s).is_err() {
        // a gravacao liga do mesmo jeito; so o atalho e que precisa mudar
        clipador::de_novo();
        return Err("Liguei a gravação, mas outro programa já usa esse atalho. Escolha outro.".into());
    }
    if k == "grava" && v == "1" { clipador::de_novo() } else { clipador::mudou() }
    r
}

#[tauri::command]
fn grava_clipa(app: AppHandle, s: State<App>) -> R<()> {
    clipador::agora(&app, &s)
}

#[tauri::command]
fn grava_fps(app: AppHandle, s: State<App>) -> R<()> {
    clipador::testa_fps(app.clone(), s.inner().clone())
}

/// Liga a gravacao e pede o teste de novo.
#[tauri::command]
fn grava_testa(app: AppHandle, s: State<App>) -> R<()> {
    s.db.lock().unwrap().execute("DELETE FROM settings WHERE k='g_teste'", []).map_err(e)?;
    grava_muda(app, s, "grava".into(), "1".into())
}

/// Os microfones ligados agora.
#[tauri::command]
async fn grava_mics() -> R<Value> {
    bg(|| Ok(grava::microfones().into_iter().map(|(id, nome)| json!({"id": id, "nome": nome})).collect())).await
}

/// Liga ou desliga o medidor de som das opcoes.
#[tauri::command]
async fn grava_mede(app: AppHandle, s: State<'_, App>, liga: bool) -> R<()> {
    let a = s.inner().clone();
    bg(move || clipador::medidor(app, a, liga)).await
}

/// Mostra no Explorador o arquivo com o que aconteceu nas gravacoes.
#[tauri::command]
fn grava_relatorio(s: State<App>) -> R<()> {
    let p = s.dir.join("gravacao.txt");
    if !p.exists() {
        return Err("O relatório aparece depois da primeira gravação.".into());
    }
    if sys::reveal(&p.to_string_lossy()) { Ok(()) } else { Err("Não consegui abrir a pasta.".into()) }
}

/// Um "talvez" que valeu a pena vira clipe normal.
#[tauri::command]
fn clip_fica(s: State<App>, path: String) -> R<()> {
    let m = std::fs::metadata(&path).map_err(|_| "Não achei esse clipe.")?;
    s.db.lock().unwrap().execute("UPDATE clips SET tipo='auto' WHERE key=?1", [local::clip_chave(&path, m.len())]).map(|_| ()).map_err(e)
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
        let (x, teve, ini) = (w.clone(), std::sync::atomic::AtomicBool::new(false), Instant::now());
        w.on_window_event(move |ev| if let tauri::WindowEvent::Focused(f) = ev {
            if *f {
                teve.store(true, Ordering::Relaxed)
            } else if teve.load(Ordering::Relaxed) {
                // outra janela tomou o foco bem na hora de abrir: pega de volta em vez de sumir
                let _ = if ini.elapsed() < Duration::from_millis(900) { x.set_focus() } else { x.close() };
            }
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
    if let Ok(w) = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Tsuzuku")
        .inner_size(1180.0, 780.0)
        .min_inner_size(760.0, 540.0)
        .center()
        .visible(false)
        .enable_clipboard_access()
        .build()
    {
        janela_lembra(&w, "janela");
        let _ = (w.show(), w.set_focus());
    }
}

/// Poe a janela como a pessoa deixou e anota o que ela mudar.
pub fn janela_lembra(w: &tauri::WebviewWindow, k: &'static str) {
    let a = w.state::<App>().inner().clone();
    // o banco nao pode ficar preso enquanto a janela muda: a tela pode estar esperando por ele
    let v = db::setting(&a.db.lock().unwrap(), k).and_then(|x| serde_json::from_str::<Value>(&x).ok());
    if let Some(v) = v {
        let g = |k: &str| v[k].as_i64().unwrap_or(0) as i32;
        // o monitor pode ter sido desligado: a barra do titulo precisa aparecer em algum
        let cabe = w.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            g("x") + g("w") - 120 > p.x && g("x") + 120 < p.x + s.width as i32 && g("y") >= p.y - 10 && g("y") + 40 < p.y + s.height as i32
        });
        if cabe && g("w") > 300 && g("h") > 200 {
            let _ = w.set_size(tauri::PhysicalSize::new(g("w") as u32, g("h") as u32));
            let _ = w.set_position(tauri::PhysicalPosition::new(g("x"), g("y")));
        }
        if v["max"] == true {
            let _ = w.maximize();
        }
    }
    let j = w.clone();
    let ult = Mutex::new(json!({}));
    w.on_window_event(move |ev| {
        use tauri::WindowEvent::*;
        match ev {
            Resized(_) | Moved(_) => {
                if j.is_minimized().unwrap_or(true) || j.is_fullscreen().unwrap_or(false) || j.is_always_on_top().unwrap_or(false) {
                    return;
                }
                let mut u = ult.lock().unwrap();
                let max = j.is_maximized().unwrap_or(false);
                u["max"] = json!(max);
                // maximizada, continua valendo o tamanho de antes para quando voltar
                if let (false, Ok(p), Ok(s)) = (max, j.outer_position(), j.inner_size()) {
                    for (k, v) in [("x", p.x), ("y", p.y), ("w", s.width as i32), ("h", s.height as i32)] {
                        u[k] = json!(v);
                    }
                }
            }
            CloseRequested { .. } | Destroyed | Focused(false) => {
                let u = ult.lock().unwrap().clone();
                if u.get("max").is_none() {
                    return;
                }
                let c = a.db.lock().unwrap();
                let mut v: Value = db::setting(&c, k).and_then(|x| serde_json::from_str(&x).ok()).unwrap_or(json!({}));
                for (k, x) in u.as_object().into_iter().flatten() {
                    v[k] = x.clone();
                }
                let _ = db::set_setting(&c, k, &v.to_string());
            }
            _ => {}
        }
    });
}

/// Para onde ir quando a janela abrir por um aviso. A pagina pergunta e a resposta vale uma vez.
static ALVO: Mutex<Option<String>> = Mutex::new(None);
#[tauri::command]
fn pendente() -> Option<String> {
    ALVO.lock().unwrap().take()
}

/* ---------- a aba LoL ---------- */

/// Os pedidos da aba: o motor liga no primeiro.
#[tauri::command]
async fn lol_pede(s: State<'_, App>, l: State<'_, Arc<lp::Lol>>, rota: String, corpo: Option<Value>) -> R<Value> {
    let (dir, l) = (s.dir.clone(), l.inner().clone());
    bg(move || lol_resp(lp::server::pede(&l.liga(&dir), &rota, corpo.map(|v| v.to_string().into_bytes())))).await
}

/// O print colado vai inteiro, como veio.
#[tauri::command]
async fn lol_print(s: State<'_, App>, l: State<'_, Arc<lp::Lol>>, req: tauri::ipc::Request<'_>) -> R<Value> {
    let tauri::ipc::InvokeBody::Raw(b) = req.body() else { return Err("Imagem vazia.".into()) };
    let (dir, l, b) = (s.dir.clone(), l.inner().clone(), b.clone());
    bg(move || lol_resp(lp::server::pede(&l.liga(&dir), "print", Some(b)))).await
}

fn lol_resp((code, b): (u16, Vec<u8>)) -> R<Value> {
    let v: Value = serde_json::from_slice(&b).unwrap_or_default();
    if code == 200 { Ok(v) } else { Err(v["error"].as_str().unwrap_or("Não deu certo. Tente de novo.").to_string()) }
}

/// A pessoa esta com a aba na frente: os avisos do Windows nao precisam aparecer.
#[tauri::command]
fn lol_olha(on: bool) {
    lp::OLHANDO.store(on, Ordering::Relaxed);
}

/// Clique num aviso do Windows: "the-gaming:marcar/CODIGO", "assistir/OBRA", "sessao" ou "abrir".
fn aviso_clicado(app: &AppHandle, alvo: &str) {
    let a = app.state::<App>().inner().clone();
    let alvo = alvo.trim_end_matches('/');
    if let Some(k) = alvo.strip_prefix("marcar/") {
        // vale so para a pergunta que esta aberta agora
        // "marcar/CODIGO" ou "marcar/CODIGO/NOTA"
        let (k, n) = k.split_once('/').map(|(k, n)| (k, n.parse().ok())).unwrap_or((k, None));
        let _ = answer_sug(app, &a, k, true, n);
    } else if let Some((k, n)) = alvo.strip_prefix("nota/").and_then(|x| x.rsplit_once('/')) {
        let v = NOTA.lock().unwrap().clone().filter(|v| v["k"] == k);
        if let (Some(v), Ok(n)) = (v, n.parse::<f64>()) {
            let _ = nota_da(app.clone(), app.state(), v["id"].as_i64().unwrap_or(0), v["temp"].as_i64().unwrap_or(1), v["num"].as_f64().unwrap_or(0.0), Some(n));
        }
    } else if let Some(id) = alvo.strip_prefix("assistir/").and_then(|x| x.parse::<i64>().ok()) {
        let h = app.clone();
        std::thread::spawn(move || if let Err(x) = abre_obra(&h, &a, id, None) {
            show(&h);
            sys::toast("Não deu para abrir", &x);
        });
    } else if let Some(k) = alvo.strip_prefix("fila/") {
        let c = a.db.lock().unwrap();
        if k.starts_with("tv") {
            let ok = temporada::volta(&c, k);
            let t: String = ok.as_ref().ok().and_then(|i| c.query_row("SELECT title FROM items WHERE id=?1", [i], |r| r.get(0)).ok()).unwrap_or_default();
            drop(c);
            if ok.is_ok() {
                sys::toast(&t, "Voltou para a sua estante, na temporada nova.");
            }
            let _ = app.emit("changed", ());
        } else if let Some(mut x) = temporada::uma(&c, k) {
            x["status"] = json!("quero");
            let ok = db::save_item(&c, &x);
            drop(c);
            sys::toast(x["title"].as_str().unwrap_or(""), if ok.is_ok() { "Entrou na sua fila." } else { "Já estava na sua estante." });
            let _ = app.emit("changed", ());
        }
    } else {
        if alvo == "sessao" || alvo == "descobrir" || alvo.starts_with("lol/") {
            *ALVO.lock().unwrap() = Some(alvo.into());
        }
        show(app);
        let _ = app.emit("ir", ());
    }
}

/// O jogo fechou: conta quanto tempo durou e quais clipes ficaram.
fn resumo(app: AppHandle, a: App, id: i64, ini: i64, fim: i64) {
    let teste = std::env::var("TG_TESTE_SEG").is_ok();
    // o ultimo clipe demora um pouco para terminar de ser gravado
    std::thread::sleep(Duration::from_secs(if teste { 2 } else { 20 }));
    let v = videos_dir(&app);
    let f = local::fontes(&a.db.lock().unwrap(), v.clone());
    let mut l = local::clipes(&f, v);
    let (titulo, seg, on) = {
        let c = a.db.lock().unwrap();
        local::por_jogo(&c, &mut l, &mapa(&c, "clip_alias"), &mapa(&c, "clip_mover"));
        let Ok(t) = c.query_row("SELECT title FROM items WHERE id=?1", [id], |r| r.get::<_, String>(0)) else { return };
        let s: f64 = c.query_row("SELECT seconds FROM sessions WHERE item=?1 AND ts>=?2-15 ORDER BY id DESC LIMIT 1", [id, ini], |r| r.get(0)).unwrap_or((fim - ini) as f64);
        (t, s, db::setting(&c, "resumo").as_deref() != Some("0"))
    };
    let n = l.iter().filter(|x| x["item"] == id && x["fonte"] != "tsuzuku" && x["ts"].as_i64().unwrap_or(0) >= ini - 30).count();
    if n == 0 && seg < 300.0 && !teste {
        return;
    }
    let _ = db::set_setting(&a.db.lock().unwrap(), "sessao", &json!({"item": id, "titulo": titulo, "ini": ini, "fim": fim, "seg": seg, "clipes": n}).to_string());
    let _ = app.emit("changed", ());
    if on {
        let m = (seg / 60.0).round() as i64;
        let t = if m >= 60 { format!("{} h{}", m / 60, if m % 60 > 0 { format!(" {} min", m % 60) } else { String::new() }) } else { format!("{} min", m.max(1)) };
        let (corpo, bt) = match n {
            0 => (format!("Você jogou {t}."), None),
            1 => (format!("Você jogou {t} e gravou 1 clipe."), Some(("Ver o clipe", "sessao"))),
            _ => (format!("Você jogou {t} e gravou {n} clipes."), Some(("Ver os clipes", "sessao"))),
        };
        sys::toast_botao(&titulo, &corpo, if n > 0 { "sessao" } else { "abrir" }, bt);
    }
}

/// Miniaturas dos clipes prontas antes de abrir a aba: ao abrir o app, a cada 2 min e quando a aba abre.
fn adianta_minis(app: AppHandle, a: App) {
    let (mut ultima, mut ruins) = (None::<Instant>, Default::default());
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if local::EM_JOGO.load(Ordering::SeqCst) {
            continue;
        }
        if local::ADIANTA.load(Ordering::SeqCst) || (ultima.is_none_or(|t| t.elapsed().as_secs() >= 120) && !local::JOGANDO.load(Ordering::SeqCst)) {
            let v = videos_dir(&app);
            let f = local::fontes(&a.db.lock().unwrap(), v.clone());
            local::adianta(&a.dir, &local::clipes(&f, v), player::mpv(&a), &mut ruins);
            ultima = Some(Instant::now());
        }
    }
}

/// Pergunta se marca, na janela principal e num aviso do Windows. No modo sozinho, marca.
fn propoe(app: &AppHandle, a: &App, v: Value) {
    let modo = db::setting(&a.db.lock().unwrap(), "auto").unwrap_or("perguntar".into());
    let (k, n) = (v["k"].as_str().unwrap_or("").to_string(), v["num"].as_f64().unwrap_or(0.0));
    let t = v["title"].as_str().unwrap_or("").to_string();
    let o = match v["kind"].as_str() { Some("filme") => "como visto".into(), Some("manga" | "manhua" | "manhwa") => format!("o capítulo {n}"), _ => format!("o episódio {n}") };
    *a.sug.lock().unwrap() = Some(v.clone());
    if modo == "sozinho" {
        let _ = answer_sug(app, a, &k, true, None);
    } else {
        let _ = app.emit("sug", v.clone());
    }
    if !app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false)) {
        let com_nota = quer_nota(&a.db.lock().unwrap()) && matches!(v["kind"].as_str(), Some("anime" | "serie" | "filme"));
        if modo == "sozinho" {
            // com a nota ligada, o aviso que pergunta a nota ja saiu
            if !com_nota { sys::toast(&t, &format!("Marquei {o}.")) }
        } else if com_nota {
            let b: Vec<(String, String)> = std::iter::once(("Marcar".to_string(), format!("marcar/{k}"))).chain([4, 6, 8, 10].map(|n| (format!("Nota {n}"), format!("marcar/{k}/{n}")))).collect();
            sys::toast_botoes(&t, &format!("Marcar {o}? Se quiser, já dê a nota."), "abrir", &b, None);
        } else {
            sys::toast_with(&t, &format!("Marcar {o}?"), &format!("marcar/{k}"))
        }
    }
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
    let mut game_ini = 0;
    let (mut t_baix, baix) = (None::<Instant>, Arc::new(AtomicBool::new(false)));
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
            lp::ANTIGO.store(p.iter().any(|x| x == "lastpick.exe"), Ordering::Relaxed);
            let c = a.db.lock().unwrap();
            let g = games.tick(&c, now, gd, &p, sys::steam_running().as_deref()).unwrap_or(None);
            local::JOGANDO.store(g.is_some(), Ordering::SeqCst);
            clipador::jogo(g);
            // o cliente do LoL aberto nao e partida
            let lol = g.is_some_and(|id| c.query_row("SELECT title FROM items WHERE id=?1", [id], |r| r.get::<_, String>(0)).is_ok_and(|t| local::chave(&t) == "leagueoflegends"));
            let em = p.iter().any(|x| x == "league of legends.exe") || g.is_some() && !lol;
            let acabou = local::EM_JOGO.swap(em, Ordering::SeqCst) && !em;
            if acabou && g == game {
                let _ = app.emit("changed", ()); // as miniaturas que esperaram
            }
            if g != game {
                if let Some(id) = game {
                    JUNTO.lock().unwrap().insert(id, Instant::now());
                    let (h, a, ini) = (app.clone(), a.clone(), game_ini);
                    std::thread::spawn(move || resumo(h, a, id, ini, now));
                }
                game_ini = now;
                game = g;
                let sem: Option<String> = g.and_then(|id| c.query_row("SELECT exe FROM items WHERE id=?1 AND icon IS NULL", [id], |r| r.get(0)).ok());
                drop(c);
                if let (Some(id), Some(ic)) = (g, sem.and_then(|x| sys::proc_icon(&x))) {
                    let _ = a.db.lock().unwrap().execute("UPDATE items SET icon=?2 WHERE id=?1", params![id, ic]);
                }
                let _ = app.emit("changed", ());
                if let Some(id) = g {
                    let a = a.clone();
                    std::thread::spawn(move || { sys::init(); junto_por_fora(&a, id) });
                }
            }
        }

        if passed(&t_baix, if std::env::var("TG_TESTE_SEG").is_ok() { 4 } else { 180 }) && !baix.swap(true, Ordering::SeqCst) {
            t_baix = Some(Instant::now());
            let (h, a, b) = (app.clone(), a.clone(), baix.clone());
            std::thread::spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| olha_baixados(&h, &a)));
                b.store(false, Ordering::SeqCst);
            });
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
                let v = olho.tick(&a.db.lock().unwrap(), now, wd, &w, snap.as_ref().filter(|s| s.playing && tracker::is_browser(&s.app)).map(|s| (s.agora, s.dur)));
                // com a extensao vendo o video, quem pergunta e ela
                if let Some(v) = v.filter(|v| !(ext::viva(&app) && matches!(v["kind"].as_str(), Some("anime" | "serie" | "filme")))) {
                    propoe(&app, &a, v);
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
                drop(n);
                // so para quem esta com a janela aberta, e sem a capa inteira junto
                if !app.webview_windows().is_empty() {
                    imagens::leve(&mut out);
                    let _ = app.emit("now", out);
                }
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|x| x == "--grava") {
        return gravador::filho();
    }
    if args.first().is_some_and(|x| x == "--mede-fps") {
        return fps::ajudante(&args[1..]);
    }
    update::wait_arg();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            aviso_clicado(app, args.iter().find_map(|x| x.strip_prefix("the-gaming:")).unwrap_or("abrir"));
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app, tecla, ev| {
            if ev.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                let h = app.clone();
                let clipe = *CLIPE.lock().unwrap() == Some(*tecla);
                std::thread::spawn(move || if clipe { let _ = clipador::agora(&h, &h.state::<App>()); } else { quick(&h) });
            }
        }).build())
        .invoke_handler(tauri::generate_handler![
            items, save_item, del_item, bump, search, import_anilist, import_mal, import_mal_file, mal_agora, pc_games, agenda, sync_now, now_playing, media_cmd, top, history,
            ext_ver, ext_liga, ext_aponta, desfaz, historico, nota_pend, nota_pede, nota_nao, nota_da, notas, listas, lista_salva, lista_poe, pl_abertura, pl_abertura_marca, pl_abertura_tira, cap_adianta,
            hide_track, hidden_tracks, players, stats, tasks, add_task, del_task, do_task, settings, set_setting, bgs, get_bg, add_bg, del_bg, autostart, sug, sug_resp, ler, metas, add_meta, del_meta, conquistas, ofertas, recs, rec_no, img_data, save_png, tel, mal_ligar, mal_desligar, atalho, fecha_rapida, abre_rapida, abre_ficha,
            escolhe_musica, quadro, duracao, momentos, faixas_nome, diminui, programas, icone, junto, jogo_dados, continuacoes, continua_nao, continua_volta, animes_da_temporada, area_trabalho, jogo_atalho, jogar, clip_marca, clip_apaga, corta, corta_para, baixados_ver, baixados_pasta, baixados_liga, prontos, discord_liga, pl_cortar, pendente,
            grava_estado, grava_muda, grava_clipa, grava_fps, grava_testa, grava_relatorio, grava_mics, grava_mede, clip_fica, clipes, clip_jogo, clip_pasta, miniatura, arquivo, local_poe, local_lista, assistir, pl_inicia, pl_estado, pl_cmd, pl_vai, pl_junta, pl_janela, cap_estado, cap_abre, cap_pagina,
            procs, open_url, export, import, find_images, set_image, proc_icon, update_state, check_update, install_update, changelog, pronto, lol_pede, lol_print, lol_olha
        ])
        // paginas do capitulo aberto: http://paginas.localhost/CAPITULO/PAGINA
        .register_asynchronous_uri_scheme_protocol("paginas", |ctx, req, resp| {
            let h = ctx.app_handle().clone();
            let ok = ctx.webview_label() == "mangapc";
            let mut p = req.uri().path().trim_start_matches('/').split('/').map(|x| x.parse::<usize>().ok());
            let n = p.next().flatten().zip(p.next().flatten());
            std::thread::spawn(move || {
                let g = h.state::<local::Manga>();
                let r = n.filter(|_| ok).and_then(|(c, n)| local::pagina(&g.0.lock().unwrap().iter().find(|x| x.0 == c)?.1, n));
                let b = tauri::http::Response::builder();
                resp.respond(match r {
                    Some((d, t)) => b.header("Content-Type", t).header("Cache-Control", "no-store").body(d),
                    None => b.status(404).body(vec![]),
                }.unwrap());
            });
        })
        // imagens do banco: http://img.localhost/CODIGO (o codigo muda junto com a imagem, entao pode guardar)
        .register_uri_scheme_protocol("img", |_, req| {
            let b = tauri::http::Response::builder();
            match imagens::pega(req.uri().path()) {
                Some((d, t)) => b.header("Content-Type", t).header("Cache-Control", "max-age=31536000, immutable").body(d),
                None => b.status(404).body(vec![]),
            }.unwrap()
        })
        // icones do LoL, guardados no PC: http://lol.localhost/champion/Ahri.png
        .register_asynchronous_uri_scheme_protocol("lol", |ctx, req, resp| {
            let h = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let r = h.state::<Arc<lp::Lol>>().pega().and_then(|a| lp::server::imagem(&a, req.uri().path()));
                let b = tauri::http::Response::builder();
                resp.respond(match r {
                    Some((d, t)) => b.header("Content-Type", t).header("Cache-Control", "max-age=86400").body(d),
                    None => b.status(404).body(vec![]),
                }.unwrap());
            });
        })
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
            clipador::prepara(&a.db.lock().unwrap());
            app.manage(a.clone());
            app.manage(update::Updater::default());
            app.manage(phone::Phone::default());
            app.manage(ext::Ext::default());
            app.manage(reader::Reader::default());
            app.manage(player::Player::default());
            app.manage(local::Manga::default());
            app.manage(MangaPc::default());
            app.manage(Arc::new(corte::Corte::default()));
            let lol = Arc::new(lp::Lol::default());
            app.manage(lol.clone());
            let d2 = dir.clone();
            std::thread::spawn(move || lol.abre(&d2));
            let tel = db::setting(&a.db.lock().unwrap(), "tel").as_deref() == Some("1");
            let _ = teclas(app.handle(), &a);
            if tel {
                let _ = phone::start(app.handle(), &a, &app.state::<phone::Phone>());
            }
            if db::setting(&a.db.lock().unwrap(), "ext").as_deref() == Some("1") {
                let _ = ext::pasta(&a).and_then(|_| ext::liga(app.handle(), &a));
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
            let args: Vec<String> = std::env::args().collect();
            if let Some(x) = args.iter().find_map(|x| x.strip_prefix("the-gaming:")).filter(|x| !x.starts_with("marcar/")) {
                aviso_clicado(&h, x);
            } else if !args.iter().any(|x| x == "--bandeja") {
                show(&h);
            }
            let (h2, a2) = (h.clone(), a.clone());
            std::thread::spawn(move || adianta_minis(h2, a2));
            let (h2, a2) = (h.clone(), a.clone());
            std::thread::spawn(move || discord::roda(h2, a2));
            // teste automatico: conta os quadros do jogo de mentira
            if let (Ok(p), Ok(_)) = (std::env::var("TG_TESTA_FPS"), std::env::var("TG_AUTOTESTE")) {
                let (h, a) = (h.clone(), a.clone());
                std::thread::spawn(move || {
                    while !std::path::Path::new(&p).exists() {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                    let _ = std::fs::write(a.dir.join("detalhes.json"), clipador::detalhes().to_string());
                    if let Err(e) = clipador::testa_fps(h, a.clone()) {
                        let _ = std::fs::write(a.dir.join("fps.json"), e);
                    }
                });
            }
            // teste automatico: corta de dentro do app, onde nao existe console
            if let (Ok(p), Ok(_)) = (std::env::var("TG_TESTA_CORTE"), std::env::var("TG_AUTOTESTE")) {
                let (h, a) = (h.clone(), a.clone());
                std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(1));
                    if let Some(l) = std::fs::read_to_string(&p).ok().filter(|t| !t.is_empty()) {
                        let ps: Vec<_> = l.lines().map(|x| corte::Parte { path: x.trim().into(), de: 0.5, ate: 4.0 }).collect();
                        let fx = json!({"pe": "corta", "x": 0.5, "texto": "TESTE: ação", "lugar": "cima", "quando": "todo", "lenta": [1.0, 2.0, 0.5]});
                        let t = Instant::now();
                        let r = corte::faz(&h, &a, ps.clone(), 20, false, None, Default::default(), None, "Teste de ação".into(), "Jogo".into());
                        let f = corte::faz(&h, &a, ps[..1].to_vec(), 20, false, None, serde_json::from_value(fx).unwrap(), None, "Em pé".into(), "Jogo".into());
                        let _ = std::fs::write(a.dir.join("corte.json"), json!({"r": r.as_ref().ok(), "erro": r.as_ref().err(), "fx": f.as_ref().ok(), "erro_fx": f.as_ref().err(), "seg": t.elapsed().as_secs_f64()}).to_string());
                        break;
                    }
                });
            }
            let (h2, a2) = (h.clone(), a.clone());
            std::thread::spawn(move || clipador::roda(h2, a2));
            std::thread::spawn(move || watch(h, a));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("erro ao abrir")
        .run(|app, ev| {
            if let tauri::RunEvent::Exit = ev {
                player::para(app); // guarda onde o video parou
                app.state::<Arc<lp::Lol>>().guarda();
            }
            // fechar a janela libera a memoria dela, mas a contagem continua na bandeja
            if let tauri::RunEvent::WindowEvent { ref label, event: tauri::WindowEvent::Destroyed, .. } = ev {
                if label == "main" {
                    lp::OLHANDO.store(false, Ordering::Relaxed);
                }
                if app.webview_windows().is_empty() {
                    imagens::solta();
                }
            }
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = ev {
                api.prevent_exit();
            }
        });
}
