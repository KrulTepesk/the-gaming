//! Pular a abertura: a pessoa marca uma vez e o app acha a mesma musica nos outros episodios pelo som.
use crate::{db, player, som, App};
use rusqlite::params;
use serde_json::{json, Value};
use std::path::Path;
use tauri::{AppHandle, Emitter};

/// So procura no comeco do episodio, onde a abertura fica.
const ATE: f64 = 900.0;

fn texto(m: &[u32]) -> String {
    m.iter().map(|x| format!("{x:08x}")).collect()
}
fn le(t: &str) -> Vec<u32> {
    t.as_bytes().chunks_exact(8).filter_map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

/// As aberturas marcadas numa obra: (ids juntos, [(id, marcas)]). Cada temporada pode ter a sua.
fn da_obra(a: &App, item: i64) -> (String, Vec<Vec<u32>>) {
    let l = db::rows(&a.db.lock().unwrap(), "SELECT id, marcas FROM aberturas WHERE item=?1 ORDER BY id DESC", &[&item]).unwrap_or_default();
    (l.iter().map(|x| x["id"].to_string()).collect::<Vec<_>>().join(","), l.iter().map(|x| le(x["marcas"].as_str().unwrap_or(""))).collect())
}

fn guarda(a: &App, path: &str, item: i64, quais: &str, de: f64, ate: f64) {
    let _ = a.db.lock().unwrap().execute("INSERT INTO abertura_em(path,item,quais,de,ate) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(path) DO UPDATE SET item=?2, quais=?3, de=?4, ate=?5", params![path, item, quais, de, ate]);
}

/// Onde comeca e termina a abertura neste arquivo. Procura uma vez e guarda; de<0 = nao tem.
pub fn onde(a: &App, item: i64, path: &str) -> Option<(f64, f64)> {
    let (quais, l) = da_obra(a, item);
    if l.is_empty() {
        return None;
    }
    let ja: Option<(f64, f64)> = a.db.lock().unwrap().query_row("SELECT de, ate FROM abertura_em WHERE path=?1 AND (quais=?2 OR quais='mao')", params![path, quais], |r| Ok((r.get(0)?, r.get(1)?))).ok();
    if let Some(x) = ja {
        return Some(x).filter(|x| x.0 >= 0.0);
    }
    let s = som::pcm(&player::mpv(a)?, &a.dir.join("som"), path, 0.0, Some(ATE))?;
    let m = som::marcas(&s);
    let r = l.iter().filter_map(|p| som::acha(&m, p).map(|(t, e)| (t, t + som::dura(p.len()), e))).min_by(|a, b| a.2.total_cmp(&b.2));
    let (de, ate) = r.map(|x| (x.0, x.1)).unwrap_or((-1.0, -1.0));
    guarda(a, path, item, &quais, de, ate);
    Some((de, ate)).filter(|x| x.0 >= 0.0)
}

/// A pessoa disse onde a abertura comeca e termina neste episodio. Acha nos outros em segundo plano.
pub fn marca(app: &AppHandle, a: &App, item: i64, path: &str, de: f64, ate: f64, outros: Vec<String>) -> Result<(), String> {
    if ate - de < 10.0 || ate - de > 240.0 {
        return Err("A abertura precisa ter entre 10 segundos e 4 minutos. Confira onde ela começa e termina.".into());
    }
    let mpv = player::mpv(a).ok_or("O player ainda não está pronto.")?;
    let mut s = som::pcm(&mpv, &a.dir.join("som"), path, de, Some(ate - de)).ok_or("Não consegui ouvir esse trecho.")?;
    s.truncate(((ate - de) * 8000.0) as usize); // o mpv passa um pouco do fim pedido
    let m = som::marcas(&s);
    // silencio nao serve para reconhecer
    if m.len() < 60 || s.iter().map(|x| (x * x) as f64).sum::<f64>() / (s.len() as f64) < 1e-7 {
        return Err("Esse trecho não tem som suficiente para reconhecer nos outros episódios.".into());
    }
    {
        let c = a.db.lock().unwrap();
        // marcar de novo no mesmo episodio troca a que saiu dele
        let _ = c.execute("DELETE FROM aberturas WHERE item=?1 AND path=?2", params![item, path]);
        c.execute("INSERT INTO aberturas(item,path,marcas) VALUES(?1,?2,?3)", params![item, path, texto(&m)]).map_err(|e| e.to_string())?;
    }
    guarda(a, path, item, "mao", de, ate);
    let (h, a, eu) = (app.clone(), a.clone(), path.to_string());
    std::thread::spawn(move || {
        let (mut n, l) = (0, outros.into_iter().filter(|p| *p != eu && Path::new(p).is_file()).collect::<Vec<_>>());
        for (i, p) in l.iter().enumerate() {
            n += onde(&a, item, p).is_some() as usize;
            let _ = h.emit_to("player", "pl_ab", json!({"feitos": i + 1, "de": l.len(), "achou": n}));
        }
    });
    Ok(())
}

pub fn esquece(a: &App, item: i64) -> Result<(), String> {
    let c = a.db.lock().unwrap();
    c.execute("DELETE FROM aberturas WHERE item=?1", [item]).map_err(|e| e.to_string())?;
    c.execute("DELETE FROM abertura_em WHERE item=?1", [item]).map(|_| ()).map_err(|e| e.to_string())
}

/// O que a pagina do player precisa: se a obra tem abertura marcada e onde ela fica neste arquivo.
pub fn estado(a: &App, item: i64, path: &str) -> Value {
    let r = onde(a, item, path);
    json!({"path": path, "tem": !da_obra(a, item).1.is_empty(), "de": r.map(|x| x.0), "ate": r.map(|x| x.1)})
}

#[cfg(test)]
#[test]
fn vai_e_volta() {
    let m = vec![0u32, 1, 0xdeadbeef, u32::MAX];
    assert_eq!(le(&texto(&m)), m);
}
