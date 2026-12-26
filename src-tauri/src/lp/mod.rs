//! A aba LoL. Veio do Last Pick: draft, dados da partida, runas e builds do elo, e a analise das partidas.
//! So usa a API oficial da Riot, com a chave da pessoa, e le as APIs locais do proprio jogo.
#![allow(dead_code)]
mod agg;
pub mod app;
mod buys;
mod draft;
mod evolve;
mod gob;
mod live;
mod local;
mod model;
mod os;
mod report;
mod riot;
pub mod server;
mod statics;
mod stats;
mod util;
mod vision;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// A pessoa esta com a aba LoL na frente.
pub static OLHANDO: AtomicBool = AtomicBool::new(false);
/// O Last Pick antigo esta aberto: os dois juntos gastariam o limite da mesma chave.
pub static ANTIGO: AtomicBool = AtomicBool::new(false);

pub fn ocupado() -> bool {
    crate::local::EM_JOGO.load(Relaxed) || ANTIGO.load(Relaxed)
}

/// O motor so liga quando a pessoa usa a aba, ou se ja tem uma conta configurada.
#[derive(Default)]
pub struct Lol(Mutex<Option<Arc<app::App>>>);

impl Lol {
    pub fn pega(&self) -> Option<Arc<app::App>> {
        self.0.lock().unwrap().clone()
    }
    pub fn liga(&self, dir: &Path) -> Arc<app::App> {
        let mut g = self.0.lock().unwrap();
        g.get_or_insert_with(|| {
            let d = dir.join("lol");
            traz(&antiga(), &d);
            let _ = std::fs::create_dir_all(&d);
            let a = app::App::new(&d);
            a.start();
            a
        })
        .clone()
    }
    /// Ao abrir o Tsuzuku: continua de onde parou, sem ligar nada para quem nunca usou.
    pub fn abre(&self, dir: &Path) {
        if dir.join("lol").join("config.json").exists() || antiga().join("config.json").exists() {
            self.liga(dir);
        }
    }
    pub fn guarda(&self) {
        if let Some(a) = self.pega() {
            a.save();
        }
    }
}

/// Onde o Last Pick guardava os dados.
fn antiga() -> PathBuf {
    if let Some(d) = std::env::var_os("TG_LASTPICK") {
        return d.into();
    }
    if !cfg!(windows) {
        return "/nao-existe".into();
    }
    let b = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default());
    ["LastPick", "UltimoPick"].iter().map(|n| b.join(n)).find(|d| d.join("config.json").exists()).unwrap_or_else(|| b.join("LastPick"))
}

/// Copia os dados do Last Pick uma vez: conta, chave, partidas lidas, estatistica do elo e icones.
/// O original fica como esta, para o app antigo continuar abrindo.
fn traz(de: &Path, para: &Path) {
    if para.join("config.json").exists() || !de.join("config.json").exists() {
        return;
    }
    let novo = para.with_extension("vindo");
    let _ = std::fs::remove_dir_all(&novo);
    if copia(de, &novo).is_ok() {
        // um "lol" pela metade, de uma copia que caiu no meio, nao vale
        let _ = std::fs::remove_dir_all(para);
        let _ = std::fs::rename(&novo, para);
    }
    let _ = std::fs::remove_dir_all(&novo);
}

fn copia(de: &Path, para: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(para)?;
    for e in std::fs::read_dir(de)? {
        let e = e?;
        let (n, t) = (e.file_name(), e.file_type()?);
        let s = n.to_string_lossy().to_lowercase();
        // o navegador do app antigo, as falhas e restos de atualizacao nao servem aqui
        if t.is_dir() {
            if ["partidas", "arte", "img", "ddragon"].contains(&s.as_str()) || para.file_name() != Some("lol.vindo".as_ref()) && !s.contains("webview") {
                copia(&e.path(), &para.join(n))?;
            }
        } else if [".json", ".gz", ".gob", ".png", ".jpg", ".svg", ".bin"].iter().any(|x| s.ends_with(x)) || ["version", "completo"].contains(&s.as_str()) {
            std::fs::copy(e.path(), para.join(n))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dados_do_last_pick() {
        let d = app::tests::temp("traz");
        let (de, para) = (d.join("LastPick"), d.join("lol"));
        for (f, t) in [("config.json", "{\"riotId\":\"Krul#BR1\"}"), ("elo-br1_EMERALD.json.gz", "x"), ("partidas/br1-krul-br1/BR1_1.json", "{}"), ("img/16.1/item/3006.png", "p"), ("img/16.1/completo", ""), ("ddragon/version", "16.1"), ("arte/leitura.bin", "b"), ("EBWebView/Default/Cookies.json", "nao"), ("falhas.txt", "nao")] {
            std::fs::create_dir_all(de.join(f).parent().unwrap()).unwrap();
            std::fs::write(de.join(f), t).unwrap();
        }
        traz(&de, &para);
        for f in ["config.json", "elo-br1_EMERALD.json.gz", "partidas/br1-krul-br1/BR1_1.json", "img/16.1/item/3006.png", "img/16.1/completo", "ddragon/version", "arte/leitura.bin"] {
            assert!(para.join(f).exists() && de.join(f).exists(), "{f}");
        }
        assert!(!para.join("EBWebView").exists() && !para.join("falhas.txt").exists() && !d.join("lol.vindo").exists());
        // a segunda vez nao passa por cima do que ja e daqui
        std::fs::write(para.join("config.json"), "{\"riotId\":\"Outro#BR1\"}").unwrap();
        traz(&de, &para);
        assert!(std::fs::read_to_string(para.join("config.json")).unwrap().contains("Outro"));
        let _ = std::fs::remove_dir_all(d);
    }
}
