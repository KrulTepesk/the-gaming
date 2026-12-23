//! Uma pasta para tudo: olha o que foi baixado, liga cada arquivo a obra certa e avisa do que chegou.
use crate::{db, local, App, R};
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn re(s: &'static str) -> regex_lite::Regex {
    static M: OnceLock<Mutex<HashMap<&'static str, regex_lite::Regex>>> = OnceLock::new();
    M.get_or_init(Default::default).lock().unwrap().entry(s).or_insert_with(|| regex_lite::Regex::new(s).unwrap()).clone()
}

/// So letras e numeros, palavras separadas por um espaco e sem acento.
fn chave(s: &str) -> String {
    let s: String = s.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’' | '`')).map(|c| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a', 'é' | 'ê' | 'è' | 'ë' => 'e', 'í' | 'î' | 'ï' => 'i', 'ó' | 'ô' | 'õ' | 'ö' | 'ō' => 'o', 'ú' | 'û' | 'ü' | 'ū' => 'u', 'ç' => 'c', 'ñ' => 'n',
        c if c.is_alphanumeric() => c, _ => ' ',
    }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tira a temporada do fim do nome: "Jujutsu Kaisen 2nd Season" -> ("jujutsu kaisen", 2).
fn separa(k: &str) -> (String, Option<i64>) {
    for r in [r"^(.+?) (?:season|temporada|s) ?0*(\d{1,2})$", r"^(.+?) (\d{1,2})(?:st|nd|rd|th|a|ª)? (?:season|temporada)$", r"^(.+?) s0*(\d{1,2})$"] {
        if let Some(c) = re(r).captures(k) {
            return (c[1].to_string(), c[2].parse().ok());
        }
    }
    for (f, n) in [(" ii", 2), (" iii", 3), (" iv", 4)] {
        if let Some(b) = k.strip_suffix(f) {
            return (b.to_string(), Some(n));
        }
    }
    (k.to_string(), None)
}

/// Nome da obra no nome do arquivo ou da pasta, do mais completo para o mais curto.
fn nomes(s: &str, ler: bool) -> Vec<String> {
    let s = re(r"\[[^\]]*\]|\{[^}]*\}|\([^)]*\)").replace_all(s, " ").replace('_', " ");
    // "Nome.Da.Serie.S01E02": ponto no lugar do espaco
    let s = if s.trim().contains(' ') { s } else { s.replace('.', " ") };
    let s = re(r"(?i)\b(?:\d{3,4}[pi]|4k|x26[45]|h\.?26[45]|10.?bits?|hevc|av1|aac|flac|web(?:-?dl|rip)?|blu-?ray|bd(?:rip)?|dvdrip|hdtv|dual[ .-]?audio|dublado|legendado|completo)\b.*$").replace(&s, "").to_string();
    let corta = |s: &str, r: &'static str| re(r).find(s).map(|m| s[..m.start()].to_string()).unwrap_or(s.to_string());
    let s = if ler {
        corta(&s, r"(?i)(?:^|[ ._-])(?:c(?:ap(?:[ií]tulo)?s?|h(?:apter|ap)?)?|vol(?:ume)?\.?|v)[ ._#-]*\d{1,4}(?:[.,]\d)?\b.*$")
    } else {
        corta(&s, r"(?i)(?:^|[ ._-])(?:s\d{1,2}[ ._-]?e(?:p)?\d{1,4}|\d{1,2}x\d{1,3}\b|(?:ep(?:is[oó]d(?:io|e))?s?|e|#)[ ._#-]*\d{1,4}\b).*$")
    };
    let s = corta(&s, r" - \d{1,4}(?:[.,]\d)?(?:v\d)?\s*(?:$| -).*$");
    let sem_ano = re(r"\b(?:19|20)\d{2}\s*$").replace(s.trim_end(), "").to_string();
    let mut out = vec![];
    for x in [&s, &sem_ano, &re(r"[ ._-]+\d{1,4}(?:[.,]\d)?\s*$").replace(&sem_ano, "").to_string()] {
        let k = chave(x);
        if !k.is_empty() && !out.contains(&k) && !re(r"^(?:season|temporada|temp|s|vol|volume|disc|disco|cd)? ?\d{1,2}(?: ?a? ?(?:season|temporada))?$").is_match(&k) || k == "86" && !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

#[derive(Debug, PartialEq, Clone)]
pub enum Casa {
    Certo(i64),
    Talvez(i64),
    Nada,
}

/// Qual obra da estante tem esse nome? So liga sozinho quando o nome e o mesmo.
fn casa(cands: &[String], temp: Option<i64>, ler: bool, itens: &[Value]) -> Casa {
    let e_ler = |i: &Value| matches!(i["kind"].as_str(), Some("manga" | "manhua" | "manhwa"));
    let l: Vec<(&Value, Vec<String>)> = itens.iter().filter(|i| i["kind"] != "jogo" && e_ler(i) == ler)
        .map(|i| (i, [&i["title"], &i["alt"]].iter().filter_map(|x| x.as_str()).map(chave).filter(|k| !k.is_empty()).collect())).collect();
    for c in cands {
        let (cb, ct) = separa(c);
        let t = ct.or(temp).unwrap_or(1);
        // o mesmo nome; numa serie, todas as temporadas ficam na mesma ficha
        for (i, ks) in &l {
            let serie = ler || i["kind"] == "serie";
            if ks.iter().any(|k| k == c && (serie || ct.is_some() || t == 1 || separa(k).1 == Some(t)) || serie && *k == cb) {
                return Casa::Certo(i["id"].as_i64().unwrap_or(0));
            }
        }
        // anime: cada temporada e uma ficha
        for (i, ks) in &l {
            if ks.iter().any(|k| { let (b, s) = separa(k); b == cb && s.unwrap_or(1) == t }) {
                return Casa::Certo(i["id"].as_i64().unwrap_or(0));
            }
        }
    }
    let mut melhor: Option<(usize, i64)> = None;
    let mut empate = false;
    for c in cands {
        let (cb, ct) = separa(c);
        let t = ct.or(temp).unwrap_or(1);
        if cb.chars().count() < 4 {
            continue;
        }
        for (i, ks) in &l {
            for k in ks {
                let (b, s) = separa(k);
                let dentro = |a: &str, x: &str| format!(" {a} ").contains(&format!(" {x} "));
                if b.chars().count() < 4 || !(ler || i["kind"] == "serie" || s.unwrap_or(1) == t) || !(dentro(&b, &cb) || dentro(&cb, &b)) {
                    continue;
                }
                let (n, id) = (b.len().min(cb.len()), i["id"].as_i64().unwrap_or(0));
                match melhor {
                    Some((m, x)) if m > n || x == id => {}
                    Some((m, _)) if m == n => empate = true,
                    _ => (melhor, empate) = (Some((n, id)), false),
                }
            }
        }
        if melhor.is_some() {
            break;
        }
    }
    melhor.filter(|_| !empate).map(|x| Casa::Talvez(x.1)).unwrap_or(Casa::Nada)
}

pub struct Grupo {
    pub chave: String,
    pub nome: String,
    pub ler: bool,
    temp: Option<i64>,
    cands: Vec<String>,
    arqs: Vec<(PathBuf, u64)>, // caminho e segundos desde a ultima mudanca
}

/// Separa por obra tudo o que esta na pasta.
pub fn varre(raiz: &Path, fora: &[PathBuf]) -> Vec<Grupo> {
    let mut g: BTreeMap<String, Grupo> = BTreeMap::new();
    for (p, ler, idade) in local::midias(raiz) {
        if fora.iter().any(|d| p.starts_with(d)) {
            continue; // os clipes tem a aba deles
        }
        let pasta = p.is_dir();
        let nome = if pasta { p.file_name() } else { p.file_stem() }.map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        let mut pais = vec![];
        let mut d = p.parent();
        while let Some(x) = d.filter(|x| x.starts_with(raiz) && *x != raiz) {
            pais.push(x.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            d = x.parent();
        }
        let mut cands = nomes(&nome, ler);
        // pasta com capitulos numerados ("Solo Leveling/012"): o nome esta na pasta de cima
        if ler && pasta && re(r"^\D{0,4}\d+(?:[.,]\d+)?\D{0,4}$").is_match(nome.trim()) {
            cands.clear();
        }
        for x in &pais {
            for k in nomes(x, ler) {
                if !cands.contains(&k) {
                    cands.push(k);
                }
            }
        }
        if cands.is_empty() {
            continue;
        }
        let temp = local::numero(&nome, pais.first().map(|x| x.as_str()).unwrap_or(""), ler).0.or_else(|| cands.iter().find_map(|c| separa(c).1));
        // o jeito mais curto do primeiro nome serve para todos os episodios
        let curto = nomes(&nome, ler).pop().filter(|k| cands.contains(k)).unwrap_or_else(|| cands[0].clone());
        let ch = format!("{}|{curto}|{}", if ler { "ler" } else { "ver" }, temp.unwrap_or(1));
        let mostra = pais.last().cloned().unwrap_or_else(|| curto.clone());
        let e = g.entry(ch.clone()).or_insert(Grupo { chave: ch, nome: if pais.is_empty() { bonito(&nome, &curto) } else { mostra }, ler, temp, cands: vec![], arqs: vec![] });
        for c in cands {
            if !e.cands.contains(&c) && e.cands.len() < 12 {
                e.cands.push(c);
            }
        }
        e.arqs.push((p, idade));
    }
    g.into_values().collect()
}

/// O nome como estava escrito, sem o numero e as marcas.
fn bonito(nome: &str, k: &str) -> String {
    let s = re(r"\[[^\]]*\]|\{[^}]*\}|\([^)]*\)").replace_all(nome, " ").replace(['_', '.'], " ");
    let p: Vec<&str> = s.split_whitespace().collect();
    (1..=p.len()).map(|n| p[..n].join(" ")).find(|x| chave(x) == k).unwrap_or_else(|| k.to_string())
}

fn lista_json(c: &Connection, k: &str) -> Vec<String> {
    db::setting(c, k).and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default()
}

/// Olha as pastas e atualiza o que esta ligado. Devolve os avisos: (obra, nome, texto, ler).
pub fn procura(a: &App, fora: &[PathBuf]) -> R<Vec<(i64, String, String, bool)>> {
    static UM: Mutex<()> = Mutex::new(());
    let _um = UM.lock().unwrap();
    let (raizes, mut lidas, alias, itens) = {
        let c = a.db.lock().unwrap();
        let al: Map<String, Value> = db::setting(&c, "baixados_alias").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
        (lista_json(&c, "baixados"), lista_json(&c, "baixados_lidas"), al, db::rows(&c, "SELECT id, kind, title, alt, status, season, progress, local FROM items WHERE kind<>'jogo'", &[]).map_err(|e| e.to_string())?)
    };
    let existe = |id: i64| itens.iter().any(|i| i["id"] == id);
    // (caminho, obra, raiz, ainda pode estar copiando)
    let mut achei: Vec<(String, i64, String, bool)> = vec![];
    let (mut ok, mut sobra) = (vec![], vec![]);
    for r in &raizes {
        let d = Path::new(r);
        if !d.is_dir() {
            continue; // HD desligado: guarda o que ja sabia
        }
        ok.push(r.clone());
        for g in varre(d, fora) {
            let manual = alias.get(&g.chave).and_then(|v| v.as_i64());
            let c = match manual {
                Some(0) => continue,
                Some(id) if existe(id) => Casa::Certo(id),
                _ => casa(&g.cands, g.temp, g.ler, &itens),
            };
            match c {
                Casa::Certo(id) => achei.extend(g.arqs.iter().map(|(p, i)| (p.display().to_string(), id, r.clone(), *i < 20))),
                Casa::Talvez(_) | Casa::Nada => sobra.push(json!({"chave": g.chave, "nome": g.nome, "ler": g.ler, "n": g.arqs.len(), "temp": g.temp, "talvez": if let Casa::Talvez(i) = c { json!(i) } else { Value::Null }})),
            }
        }
    }
    for i in &itens {
        // a pasta que a pessoa ligou na ficha tambem avisa quando chega arquivo
        let (Some(l), Some(id)) = (i["local"].as_str().filter(|x| !x.is_empty()), i["id"].as_i64()) else { continue };
        if !Path::new(l).is_dir() {
            continue;
        }
        let (r, ler) = (format!("ficha|{id}|{l}"), matches!(i["kind"].as_str(), Some("manga" | "manhua" | "manhwa")));
        ok.push(r.clone());
        achei.retain(|x| x.1 != id);
        achei.extend(local::midias(Path::new(l)).into_iter().filter(|x| x.1 == ler).map(|(p, _, i)| (p.display().to_string(), id, r.clone(), i < 20)));
    }
    let mut c = a.db.lock().unwrap();
    let t = c.transaction().map_err(|e| e.to_string())?;
    let agora = db::now();
    let mut novos: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut vivos = HashSet::new();
    for (p, id, r, copiando) in &achei {
        vivos.insert(p.clone());
        if *copiando {
            continue;
        }
        let tinha: Option<i64> = t.query_row("SELECT item FROM achados WHERE path=?1", [p], |x| x.get(0)).ok();
        let novo = tinha.is_none() && lidas.contains(r);
        // a obra pode ter saido da estante enquanto olhava
        if t.execute("INSERT INTO achados(path,item,raiz,ts,novo) SELECT ?1,?2,?3,?4,?5 WHERE EXISTS(SELECT 1 FROM items WHERE id=?2) ON CONFLICT(path) DO UPDATE SET item=?2, raiz=?3", params![p, id, r, agora, novo as i64]).unwrap_or(0) > 0 && novo {
            novos.entry(*id).or_default().push(p.clone());
        }
    }
    for x in db::rows(&t, "SELECT path, raiz FROM achados", &[]).map_err(|e| e.to_string())? {
        let (p, r) = (x["path"].as_str().unwrap_or(""), x["raiz"].as_str().unwrap_or(""));
        let conhecida = raizes.iter().any(|y| y == r) || r.starts_with("ficha|") && itens.iter().any(|i| r == format!("ficha|{}|{}", i["id"], i["local"].as_str().unwrap_or("")));
        if !conhecida || ok.iter().any(|y| y == r) && !vivos.contains(p) {
            let _ = t.execute("DELETE FROM achados WHERE path=?1", [p]);
        }
    }
    for r in ok {
        // enquanto tudo ainda esta copiando, a primeira leitura nao terminou
        if !lidas.contains(&r) && !achei.iter().any(|x| x.2 == r && x.3) {
            lidas.push(r);
        }
    }
    lidas.retain(|r| r.starts_with("ficha|") || raizes.contains(r));
    db::set_setting(&t, "baixados_lidas", &json!(lidas).to_string()).map_err(|e| e.to_string())?;
    db::set_setting(&t, "baixados_sobra", &json!(sobra).to_string()).map_err(|e| e.to_string())?;
    t.commit().map_err(|e| e.to_string())?;
    let mut av = vec![];
    for (id, ps) in novos {
        let Some(i) = itens.iter().find(|i| i["id"] == id) else { continue };
        if matches!(i["status"].as_str(), Some("completo" | "largado")) {
            continue;
        }
        let ler = matches!(i["kind"].as_str(), Some("manga" | "manhua" | "manhwa"));
        let mut l: Vec<Value> = local::do_banco(&c, id, i["kind"].as_str().unwrap_or("")).into_iter().filter(|x| ps.iter().any(|p| x["path"] == json!(p)) && falta(i, x)).collect();
        l.dedup_by(|a, b| a["num"] == b["num"] && a["temp"] == b["temp"]);
        let un = if ler { ("Capítulo", "capítulos novos") } else { ("Episódio", "episódios novos") };
        let txt = match (l.len(), i["kind"].as_str()) {
            (0, _) => continue,
            (_, Some("filme")) => "O filme já está no PC.".to_string(),
            (1, _) => match l[0]["num"].as_f64() { Some(n) => format!("{} {} já está no PC.", un.0, n.to_string().replace('.', ",")), None => "Chegou um arquivo novo.".into() },
            (n, _) => format!("{n} {} já estão no PC.", un.1),
        };
        av.push((id, i["title"].as_str().unwrap_or("").to_string(), txt, ler));
    }
    Ok(av)
}

/// Ainda nao foi visto (ou lido)?
fn falta(i: &Value, x: &Value) -> bool {
    let (s, p) = (i["season"].as_i64().unwrap_or(1), i["progress"].as_f64().unwrap_or(0.0));
    match x["num"].as_f64() {
        Some(n) if i["kind"] == "serie" => (x["temp"].as_i64().unwrap_or(s), n) > (s, p),
        Some(n) => n > p,
        None => x["visto"] == false,
    }
}

/// O que esta baixado e ainda nao foi visto, para a pagina Hoje.
pub fn prontos(c: &Connection) -> Vec<Value> {
    let l = db::rows(c, "SELECT id, kind, title, status, season, progress, MAX(a.ts*a.novo) AS chegou FROM items i JOIN achados a ON a.item=i.id WHERE status IN ('andamento','quero','pausado') GROUP BY i.id ORDER BY chegou DESC, status='andamento' DESC, updated DESC", &[]).unwrap_or_default();
    let mut out = vec![];
    for i in l {
        let id = i["id"].as_i64().unwrap_or(0);
        let v: Vec<Value> = local::do_banco(c, id, i["kind"].as_str().unwrap_or("")).into_iter().filter(|x| falta(&i, x)).collect();
        // so conta o que vem logo depois de onde a pessoa parou
        let Some(x) = v.iter().find(|x| Path::new(x["path"].as_str().unwrap_or("")).exists()) else { continue };
        out.push(json!({"id": id, "path": x["path"], "num": x["num"], "temp": x["temp"], "n": v.len(), "chegou": i["chegou"]}));
        if out.len() >= 20 {
            break;
        }
    }
    out
}

/// O que a janela "Pasta dos baixados" mostra.
pub fn estado(c: &Connection) -> Value {
    let raizes: Vec<Value> = lista_json(c, "baixados").into_iter().map(|p| json!({"existe": Path::new(&p).is_dir(), "pasta": p})).collect();
    let sobra: Value = db::setting(c, "baixados_sobra").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or(json!([]));
    let ign = db::setting(c, "baixados_alias").and_then(|x| serde_json::from_str::<Map<String, Value>>(&x).ok()).unwrap_or_default().values().filter(|v| v.as_i64() == Some(0)).count();
    let lig = db::rows(c, "SELECT a.item AS id, COUNT(*) AS n FROM achados a JOIN items i ON i.id=a.item WHERE a.raiz NOT LIKE 'ficha|%' GROUP BY a.item ORDER BY i.title", &[]).unwrap_or_default();
    json!({"pastas": raizes, "sobra": sobra, "ligadas": lig, "ignoradas": ign})
}

pub fn muda_pasta(c: &Connection, poe: Option<&str>, tira: Option<&str>) -> R<()> {
    let mut l = lista_json(c, "baixados");
    if let Some(t) = tira {
        l.retain(|x| x != t);
        let _ = c.execute("DELETE FROM achados WHERE raiz=?1", [t]);
        let mut d = lista_json(c, "baixados_lidas");
        d.retain(|x| x != t);
        db::set_setting(c, "baixados_lidas", &json!(d).to_string()).map_err(|e| e.to_string())?;
    }
    if let Some(p) = poe {
        if let Some(x) = l.iter().find(|x| Path::new(p).starts_with(x)) {
            return Err(format!("O app já olha essa pasta, dentro de {x}."));
        }
        l.retain(|x| !Path::new(x).starts_with(p));
        l.push(p.into());
    }
    db::set_setting(c, "baixados", &json!(l).to_string()).map_err(|e| e.to_string())
}

/// A pessoa disse de qual obra e o grupo. 0 = nao mostrar mais; sem numero = esquecer a escolha.
pub fn liga(c: &Connection, chave: Option<&str>, id: Option<i64>) -> R<()> {
    let mut m: Map<String, Value> = db::setting(c, "baixados_alias").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
    match (chave, id) {
        (Some(k), Some(i)) => { m.insert(k.into(), json!(i)); }
        (Some(k), None) => { m.remove(k); }
        _ => m.retain(|_, v| v.as_i64() != Some(0)),
    }
    db::set_setting(c, "baixados_alias", &Value::Object(m).to_string()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn it() -> Vec<Value> {
        vec![
            json!({"id":1,"kind":"anime","title":"Sousou no Frieren","alt":"Frieren: Beyond Journey’s End"}),
            json!({"id":2,"kind":"anime","title":"Jujutsu Kaisen"}),
            json!({"id":3,"kind":"anime","title":"Jujutsu Kaisen 2nd Season"}),
            json!({"id":4,"kind":"serie","title":"Breaking Bad"}),
            json!({"id":5,"kind":"filme","title":"Toy Story 3"}),
            json!({"id":6,"kind":"manhwa","title":"Solo Leveling","alt":"Na Honjaman Level-Up"}),
            json!({"id":7,"kind":"anime","title":"Naruto: Shippuuden"}),
            json!({"id":8,"kind":"anime","title":"86 EIGHTY-SIX","alt":"86"}),
            json!({"id":9,"kind":"filme","title":"Your Name."}),
            json!({"id":10,"kind":"anime","title":"Mob Psycho 100 II"}),
            json!({"id":11,"kind":"manga","title":"Vinland Saga"}),
        ]
    }
    fn v(arq: &str, pasta: &str) -> Casa {
        let mut n = nomes(arq, false);
        n.extend(nomes(pasta, false));
        casa(&n, local::numero(arq, pasta, false).0, false, &it())
    }
    #[test]
    fn reconhece() {
        use Casa::*;
        assert_eq!(v("[SubsPlease] Sousou no Frieren - 05 (1080p) [ABCD1234]", ""), Certo(1));
        assert_eq!(v("Frieren Beyond Journeys End S01E07 1080p WEB-DL", ""), Certo(1));
        assert_eq!(v("[X] Frieren - 05", ""), Talvez(1));
        assert_eq!(v("[SubsPlease] Jujutsu Kaisen - 24 (1080p)", ""), Certo(2));
        assert_eq!(v("Jujutsu Kaisen S2 - 05", ""), Certo(3));
        assert_eq!(v("Jujutsu.Kaisen.S02E05.1080p", ""), Certo(3));
        assert_eq!(v("Jujutsu Kaisen 2nd Season - 05", ""), Certo(3));
        assert_eq!(v("Jujutsu Kaisen S03E01", ""), Nada, "nao marca na temporada errada");
        assert_eq!(v("Breaking.Bad.S03E07.720p.BluRay.x264", ""), Certo(4));
        assert_eq!(v("Breaking Bad 2x04", ""), Certo(4));
        assert_eq!(v("Toy Story 3 (2010) 1080p", ""), Certo(5));
        assert_eq!(v("Your.Name.2016.1080p.BluRay", ""), Certo(9));
        assert_eq!(v("Ep 05", "Breaking Bad"), Certo(4));
        assert_eq!(v("05", "Sousou no Frieren"), Certo(1));
        assert_eq!(v("Naruto - 12", ""), Talvez(7), "pergunta antes de ligar");
        assert_eq!(v("86 - 03", ""), Certo(8));
        assert_eq!(v("[Fan] Mob Psycho 100 II - 04", ""), Certo(10));
        assert_eq!(v("Mob Psycho 100 S2 04", ""), Certo(10));
        assert_eq!(v("Ferias na praia", ""), Nada);
    }
    #[test]
    fn pasta_unica() {
        let d = std::env::temp_dir().join(format!("tsz-bx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let f = |p: &str| { let p = d.join(p); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, b"x").unwrap(); std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(90)).unwrap(); };
        f("animes/[A] Jujutsu Kaisen - 01.mkv");
        f("animes/[A] Jujutsu Kaisen - 02.mkv");
        f("series/Breaking Bad/Season 1/01.mkv");
        f("series/Breaking Bad/Season 2/03.mkv");
        f("manga/Solo Leveling/Capitulo 12/001.jpg");
        f("manga/Solo Leveling/013/001.jpg");
        f("manga/Vinland Saga - Cap 200.cbz");
        f("Outra Coisa - 01.mkv");
        let a = App { dir: d.clone(), sug: Default::default(), db: std::sync::Arc::new(Mutex::new(Connection::open_in_memory().unwrap())), now: Default::default(), syncing: Default::default() };
        {
            let c = a.db.lock().unwrap();
            db::init(&c).unwrap();
            for i in it() {
                db::save_item(&c, &json!({"kind": i["kind"], "title": i["title"], "alt": i["alt"], "status": "andamento"})).unwrap();
            }
            muda_pasta(&c, Some(&d.display().to_string()), None).unwrap();
            assert!(muda_pasta(&c, Some(&d.join("animes").display().to_string()), None).is_err());
        }
        assert!(procura(&a, &[]).unwrap().is_empty(), "a primeira leitura nao avisa");
        let n = |id: i64| local::do_banco(&a.db.lock().unwrap(), id, it()[id as usize - 1]["kind"].as_str().unwrap()).len();
        assert_eq!((n(2), n(4), n(6), n(11)), (2, 2, 2, 1));
        let bb = local::do_banco(&a.db.lock().unwrap(), 4, "serie");
        assert_eq!((bb[1]["temp"].as_i64(), bb[1]["num"].as_f64()), (Some(2), Some(3.0)));
        let e = estado(&a.db.lock().unwrap());
        assert_eq!((e["sobra"].as_array().unwrap().len(), e["sobra"][0]["nome"].as_str()), (1, Some("Outra Coisa")));
        f("animes/[A] Jujutsu Kaisen - 03.mkv");
        let av = procura(&a, &[]).unwrap();
        assert_eq!(av, vec![(2, "Jujutsu Kaisen".to_string(), "Episódio 3 já está no PC.".to_string(), false)]);
        assert!(procura(&a, &[]).unwrap().is_empty(), "avisa uma vez so");
        let p = prontos(&a.db.lock().unwrap());
        assert_eq!((p[0]["id"].as_i64(), p[0]["num"].as_f64(), p[0]["n"].as_i64()), (Some(2), Some(1.0), Some(3)));
        db::mark(&a.db.lock().unwrap(), 2, 1, 3.0).unwrap();
        assert!(prontos(&a.db.lock().unwrap()).iter().all(|x| x["id"] != 2));
        let k = e["sobra"][0]["chave"].as_str().unwrap().to_string();
        liga(&a.db.lock().unwrap(), Some(&k), Some(1)).unwrap();
        procura(&a, &[]).unwrap();
        assert_eq!((n(1), estado(&a.db.lock().unwrap())["sobra"].as_array().unwrap().len()), (1, 0));
        std::fs::remove_file(d.join("Outra Coisa - 01.mkv")).unwrap();
        procura(&a, &[]).unwrap();
        assert_eq!(n(1), 0, "apagado sai da lista");
        std::fs::rename(&d, d.with_extension("fora")).unwrap();
        procura(&a, &[]).unwrap();
        assert_eq!(n(2), 3, "HD desligado nao perde nada");
        let _ = std::fs::remove_dir_all(d.with_extension("fora"));
    }
}
