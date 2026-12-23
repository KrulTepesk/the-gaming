//! Atualizacao pelo GitHub, no mesmo modelo do IdleBox e do Last Pick: o versao.json da raiz do
//! repositorio diz qual e a versao nova, de onde baixar e o SHA-256. O app baixa, confere,
//! troca o proprio .exe e reabre.
use crate::{api, sys};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const REPO: &str = "KrulTepesk/tsuzuku";
/// Nome do repositorio ate a 0.4.1. O GitHub redireciona, e o versao.json ainda usa ele por causa dos apps antigos.
const REPO_ANTIGO: &str = "KrulTepesk/the-gaming";
const LIMIT: u64 = 200 << 20;
pub const CHANGELOG: &str = include_str!("../../changelog.json");

pub fn version() -> &'static str {
    option_env!("TG_VERSAO").filter(|v| !v.is_empty()).unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Endereco falso, so nos testes automaticos (fixado ao compilar) e na versao de desenvolvimento.
fn test_base() -> Option<String> {
    if let Some(b) = option_env!("TG_ATUALIZA").filter(|s| !s.is_empty()) {
        return Some(b.into());
    }
    Some(api::base("TG_ATUALIZA", "")).filter(|s| !s.is_empty())
}

const ABERTO: &str = "O app foi aberto durante a atualização.";

#[derive(Default)]
struct State {
    new: Option<Value>,
    told: String,
    checked: i64,
    err: String,
    busy: bool,
    pct: u64,
}

#[derive(Default)]
pub struct Updater(Mutex<State>);

fn nums(v: &str) -> [u64; 3] {
    let mut n = [0; 3];
    for (i, p) in v.trim().trim_start_matches('v').splitn(3, '.').enumerate() {
        n[i] = p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
    }
    n
}

fn get(url: &str, accept: &str) -> Result<Value, String> {
    let r = api::agent().get(url).set("Accept", accept).call().map_err(|e| match e {
        ureq::Error::Status(c, _) => format!("O GitHub respondeu {c}."),
        _ => "Sem conexão com o GitHub.".into(),
    })?;
    r.into_json::<Value>().ok().filter(|m| m["versao"].is_string()).ok_or_else(|| "O aviso de versão veio incompleto.".into())
}

fn fetch() -> Result<Value, String> {
    if let Some(b) = test_base() {
        return get(&format!("{b}/versao.json"), "*/*");
    }
    // a API atualiza em ate 1 minuto; o endereco direto guarda copia por uns 5 e fica de reserva
    get(&format!("https://api.github.com/repos/{REPO}/contents/versao.json?ref=main"), "application/vnd.github.raw")
        .or_else(|_| get(&format!("https://raw.githubusercontent.com/{REPO}/main/versao.json"), "*/*"))
}

fn allowed(u: &str) -> bool {
    let ok = match test_base() {
        Some(b) => u.starts_with(&format!("{b}/")),
        None => [REPO, REPO_ANTIGO].iter().any(|r| u.starts_with(&format!("https://github.com/{r}/releases/download/"))),
    };
    ok && !u.contains("..")
}

impl Updater {
    pub fn state(&self) -> Value {
        let s = self.0.lock().unwrap();
        json!({"version": version(), "new": s.new, "checked": s.checked, "err": s.err, "busy": s.busy, "pct": s.pct})
    }

    /// Confere agora. Avisa uma unica vez por versao.
    pub fn check(&self, app: &AppHandle, quieto: bool) -> bool {
        let r = fetch();
        let mut tell = None;
        {
            let mut s = self.0.lock().unwrap();
            s.checked = crate::db::now();
            match &r {
                Err(e) => s.err = e.clone(),
                Ok(m) => {
                    s.err.clear();
                    let v = m["versao"].as_str().unwrap_or("").to_string();
                    s.new = None;
                    if nums(&v) > nums(version()) {
                        s.new = Some(m.clone());
                        if s.told != v {
                            s.told = v.clone();
                            tell = Some(v);
                        }
                    }
                }
            }
        }
        let _ = app.emit("update", self.state());
        if let Some(v) = tell {
            let focada = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
            if !focada && !quieto {
                sys::toast(&format!("Saiu o Tsuzuku {v}"), "Clique para abrir e atualizar.");
            }
        }
        r.is_ok()
    }

    fn download(&self, app: &AppHandle, arq: &Value) -> Result<Vec<u8>, String> {
        let u = arq["url"].as_str().unwrap_or("");
        if !allowed(u) {
            return Err("O endereço da atualização não é do repositório oficial.".into());
        }
        let r = api::agent().get(u).timeout(Duration::from_secs(900)).call().map_err(|_| "O download falhou. Confira a internet e tente de novo.".to_string())?;
        let size: u64 = r.header("Content-Length").and_then(|x| x.parse().ok()).unwrap_or(0);
        let mut body = r.into_reader().take(LIMIT + 1);
        let (mut buf, mut part) = (Vec::with_capacity(size.min(LIMIT) as usize), vec![0; 128 << 10]);
        loop {
            let n = body.read(&mut part).map_err(|_| "O download foi interrompido. Tente de novo.".to_string())?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&part[..n]);
            if buf.len() as u64 > LIMIT {
                return Err("O arquivo da atualização é grande demais.".into());
            }
            let p = (buf.len() as u64 * 100).checked_div(size).unwrap_or(0).min(100);
            let mut s = self.0.lock().unwrap();
            if s.pct != p {
                s.pct = p;
                drop(s);
                let _ = app.emit("update", self.state());
            }
        }
        if !sha(&buf).eq_ignore_ascii_case(arq["sha256"].as_str().unwrap_or("").trim()) {
            return Err("O arquivo baixado não confere com o publicado, então não instalei. Tente mais tarde.".into());
        }
        Ok(buf)
    }

    /// Baixa, troca e reabre. Se der erro, o app atual continua como estava.
    pub fn install(&self, app: &AppHandle, bandeja: bool) -> Result<(), String> {
        let m = {
            let mut s = self.0.lock().unwrap();
            if s.busy {
                return Err("A atualização já está baixando.".into());
            }
            let m = s.new.clone().ok_or("Não tem atualização para instalar.")?;
            (s.busy, s.pct) = (true, 0);
            m
        };
        let _ = app.emit("update", self.state());
        let r = (|| {
            let b = self.download(app, &m["windows"])?;
            // abriram o app enquanto baixava: fica para depois, com o botao
            if bandeja && !crate::parado(app) {
                return Err(ABERTO.to_string());
            }
            let exe = std::env::current_exe().map_err(|_| "Não achei o arquivo do app.")?;
            swap(&exe, &b, Duration::from_millis(2500))?;
            let mut c = std::process::Command::new(&exe);
            c.args(["--espera", &std::process::id().to_string()]);
            if bandeja {
                c.arg("--bandeja");
            }
            if c.spawn().is_err() {
                let _ = std::fs::remove_file(&exe);
                let _ = std::fs::rename(sibling(&exe, "antigo"), &exe);
                return Err("A versão nova não abriu, então mantive a atual.".to_string());
            }
            Ok(())
        })();
        if r.is_err() {
            self.0.lock().unwrap().busy = false;
            let _ = app.emit("update", self.state());
        } else {
            let h = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                h.exit(0);
                std::thread::sleep(Duration::from_secs(5));
                std::process::exit(0); // se a janela demorar a fechar, a versao nova nao espera
            });
        }
        r
    }
}

/// Ate a 0.4.1 o app se chamava The Gaming e a troca de versao mantem o nome do arquivo. Uma vez so,
/// roda o instalador novo em silencio: ele troca programa, atalhos e registro, e reabre o app.
fn rename_install(app: &AppHandle) -> Option<()> {
    let exe = std::env::current_exe().ok()?;
    if !exe.file_stem()?.eq_ignore_ascii_case("TheGaming") || sys::old_install()?.canonicalize().ok()? != exe.parent()?.canonicalize().ok()? {
        return None;
    }
    let a = app.state::<crate::App>();
    let n: i64 = crate::db::setting(&a.db.lock().unwrap(), "troca_nome").and_then(|x| x.parse().ok()).unwrap_or(0);
    if n >= 5 {
        return None; // algo bloqueia nesta maquina: segue funcionando com o arquivo antigo
    }
    let m = fetch().ok()?;
    let b = app.state::<Updater>().download(app, &m["instalador"]).ok()?;
    let _ = crate::db::set_setting(&a.db.lock().unwrap(), "troca_nome", &(n + 1).to_string());
    let p = std::env::temp_dir().join(format!("Tsuzuku-Instalador-{}.exe", std::process::id()));
    std::fs::write(&p, b).ok()?;
    // no comeco a janela pode ainda nao existir: vale tambem como o app foi aberto
    let aberta = !std::env::args().any(|x| x == "--bandeja") || app.get_webview_window("main").is_some();
    // o instalador fecha este programa; se ele nao abrir, nada muda
    std::process::Command::new(&p).args(["/S", if aberta { "/ABRIR" } else { "/BANDEJA" }]).spawn().ok()?;
    std::thread::sleep(Duration::from_secs(60));
    Some(())
}

pub fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Confere ao abrir e depois a cada 5 minutos.
pub fn run(app: AppHandle) {
    std::thread::spawn(cleanup);
    let mut retry = 15;
    rename_install(&app);
    let teste = option_env!("TG_ATUALIZA").is_some_and(|s| !s.is_empty());
    let (mut falhou, ini) = (0, std::time::Instant::now());
    loop {
        let up = app.state::<Updater>();
        // logo que abre, a janela ainda pode estar a caminho
        let sozinho = falhou < 3 && ini.elapsed().as_secs() >= if teste { 8 } else { 60 } && crate::parado(&app);
        let ok = up.check(&app, sozinho);
        // na bandeja, sem nada aberto: troca sem incomodar. A trava de 3 evita ficar baixando sem fim
        if sozinho && up.state()["new"].is_object() && crate::parado(&app) {
            falhou += up.install(&app, true).is_err_and(|e| e != ABERTO) as u8;
        }
        // no teste automatico de troca nao tem ninguem para clicar no botao
        if teste && !app.webview_windows().is_empty() && up.state()["new"].is_object() {
            let _ = up.install(&app, false);
        }
        std::thread::sleep(Duration::from_secs(if teste { 4 } else if ok { 300 } else { retry }));
        retry = if ok { 15 } else { (retry * 2).min(300) };
    }
}

fn sibling(exe: &Path, tag: &str) -> PathBuf {
    let ext = exe.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    exe.with_file_name(format!("{}.{tag}{ext}", exe.file_stem().unwrap_or_default().to_string_lossy()))
}

/// O Windows deixa renomear um programa aberto: o atual vira ".antigo" e o novo entra no lugar.
fn swap(exe: &Path, b: &[u8], antivirus: Duration) -> Result<(), String> {
    let (fresh, old) = (sibling(exe, "novo"), sibling(exe, "antigo"));
    std::fs::write(&fresh, b).map_err(|_| "Não consegui gravar na pasta do app. Instale de novo numa pasta sua e tente outra vez.")?;
    #[cfg(unix)]
    let _ = std::fs::set_permissions(&fresh, std::os::unix::fs::PermissionsExt::from_mode(0o755));
    std::thread::sleep(antivirus); // da tempo de o antivirus olhar o arquivo
    if std::fs::metadata(&fresh).map(|m| m.len()).ok() != Some(b.len() as u64) {
        let _ = std::fs::remove_file(&fresh);
        return Err("O antivírus apagou o arquivo baixado. Baixe a versão nova pela página do GitHub.".into());
    }
    let _ = std::fs::remove_file(&old);
    if std::fs::rename(exe, &old).is_err() {
        let _ = std::fs::remove_file(&fresh);
        return Err("O Windows não deixou trocar o arquivo do app. Baixe a versão nova pela página do GitHub.".into());
    }
    if std::fs::rename(&fresh, exe).is_err() {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&fresh);
        return Err("Não consegui trocar o arquivo do app. A versão atual continua funcionando.".into());
    }
    Ok(())
}

fn cleanup() {
    let Ok(exe) = std::env::current_exe() else { return };
    let _ = std::fs::remove_file(sibling(&exe, "novo"));
    for f in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if n.starts_with("Tsuzuku-Instalador-") && n.ends_with(".exe") && exe.file_stem().is_some_and(|x| x.eq_ignore_ascii_case("Tsuzuku")) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    for _ in 0..15 {
        match std::fs::remove_file(sibling(&exe, "antigo")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_secs(1)),
            _ => return,
        }
    }
}

/// A versao nova abre com "--espera PID" e aguarda a antiga fechar.
pub fn wait_arg() {
    let v: Vec<String> = std::env::args().collect();
    if let Some(p) = v.iter().position(|x| x == "--espera") {
        if let Some(Ok(pid)) = v.get(p + 1).map(|x| x.parse()) {
            sys::wait_pid(pid);
        }
    }
}

/// O endereco antigo e o novo do repositorio respondem? O app 0.4.1 ainda pergunta no antigo.
#[cfg(test)]
pub fn nomes_do_repositorio() {
    for r in [REPO, REPO_ANTIGO] {
        let a = get(&format!("https://api.github.com/repos/{r}/contents/versao.json?ref=main"), "application/vnd.github.raw").map(|v| v["versao"].clone());
        let b = get(&format!("https://raw.githubusercontent.com/{r}/main/versao.json"), "*/*").map(|v| v["versao"].clone());
        let c = api::agent().get(&format!("https://github.com/{r}/releases/download/v0.4.1/TheGaming.exe")).call().map(|x| x.header("Content-Length").unwrap_or("").to_string()).map_err(|e| e.to_string());
        println!("repositorio {r}: api {a:?} | direto {b:?} | download {c:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versoes() {
        for (a, b, w) in [("0.10.0", "0.9.9", true), ("v0.4.1", "0.4.0", true), ("0.4.0", "0.4.0", false), ("lixo", "0.4.0", false)] {
            assert_eq!(nums(a) > nums(b), w, "{a} {b}");
        }
        let v: Value = serde_json::from_str(CHANGELOG).unwrap();
        assert_eq!(v[0]["versao"], env!("CARGO_PKG_VERSION"), "Cargo.toml e changelog.json com versoes diferentes");
        assert!(!v[0]["itens"].as_array().unwrap().is_empty());
    }
    #[test]
    fn so_do_repositorio() {
        assert!(allowed("https://github.com/KrulTepesk/the-gaming/releases/download/v1.0.0/TheGaming.exe"));
        assert!(allowed("https://github.com/KrulTepesk/tsuzuku/releases/download/v1.0.0/Tsuzuku.exe"));
        assert!(!allowed("https://github.com/outro/the-gaming/releases/download/v1/TheGaming.exe"));
        assert!(!allowed("https://github.com/KrulTepesk/the-gaming/releases/download/../../../../x/y.exe"));
    }
    #[test]
    fn troca() {
        let d = std::env::temp_dir().join(format!("tg-troca-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("TheGaming.exe");
        std::fs::write(&exe, "atual").unwrap();
        swap(&exe, b"novo", Duration::ZERO).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"novo");
        assert_eq!(std::fs::read(d.join("TheGaming.antigo.exe")).unwrap(), b"atual");
        let _ = std::fs::remove_dir_all(d);
    }
}
