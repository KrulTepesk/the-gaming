//! Dados públicos do patch (Data Dragon): campeões, itens e runas.

use crate::lp::util::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

const CHAMPS: &str = include_str!("champs.txt");

#[derive(Serialize, Clone, Default, Debug)]
pub struct Champ {
    pub key: String, // minúsculo, usado em tudo
    pub alias: String,
    pub id: i64,
    pub name: String,
    pub dmg: String,
    pub pos: String,
    pub traits: String,
}
impl Champ {
    pub fn has(&self, t: &str) -> bool {
        self.traits.contains(t)
    }
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub gold: i64,
    /// O que faz, sem os enfeites do texto original.
    #[serde(rename = "txt")]
    pub text: String,
    pub boots: bool,
    #[serde(rename = "final")]
    pub done: bool,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Rune {
    #[serde(deserialize_with = "int")]
    pub id: i64,
    #[serde(deserialize_with = "txt")]
    pub name: String,
    #[serde(deserialize_with = "txt")]
    pub icon: String,
    #[serde(rename(deserialize = "shortDesc", serialize = "txt"), deserialize_with = "txt")]
    pub text: String,
}
#[derive(Serialize, Clone, Default, Debug)]
pub struct RuneStyle {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub slots: Vec<Vec<Rune>>,
}

#[derive(Default, Debug)]
pub struct Static {
    pub version: String,
    pub champs: BTreeMap<String, Champ>,
    pub by_id: BTreeMap<i64, String>,
    pub items: BTreeMap<i64, Item>,
    pub runes: Vec<RuneStyle>,
}

pub struct Row {
    #[cfg_attr(not(test), allow(dead_code))]
    pub alias: &'static str,
    pub pos: &'static str,
    pub dmg: &'static str,
    pub traits: &'static str,
}

pub fn trait_rows() -> BTreeMap<String, Row> {
    let mut m = BTreeMap::new();
    for l in CHAMPS.lines() {
        let l = l.trim();
        let f: Vec<&str> = l.split('|').collect();
        if f.len() == 4 && !l.starts_with('#') {
            m.insert(f[0].to_lowercase(), Row { alias: f[0], pos: f[1], dmg: f[2], traits: f[3] });
        }
    }
    m
}

/// Endereço de teste.
pub fn test_base() -> Option<&'static str> {
    static B: OnceLock<Option<String>> = OnceLock::new();
    // so com o teste automatico ligado: a chave da Riot nunca vai para outro endereco
    B.get_or_init(|| std::env::var("TG_AUTOTESTE").ok().and(std::env::var("TG_LOL_BASE").ok()).filter(|s| !s.is_empty())).as_deref()
}

/// O mesmo para os icones: no Windows o teste usa os de verdade.
pub fn test_icons() -> Option<&'static str> {
    static B: OnceLock<Option<String>> = OnceLock::new();
    B.get_or_init(|| std::env::var("TG_AUTOTESTE").ok().and(std::env::var("TG_LOL_ICONES").ok()).filter(|s| !s.is_empty())).as_deref()
}

pub fn dd_base() -> String {
    match test_icons() {
        Some(t) => format!("{t}/ddragon"),
        None => "https://ddragon.leagueoflegends.com".into(),
    }
}

pub fn agent(timeout: u64) -> ureq3::Agent {
    use ureq3::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq3::Agent::config_builder()
        .timeout_global(Some(secs(timeout)))
        .timeout_connect(Some(secs(15)))
        .http_status_as_error(false)
        // os certificados são os do próprio Windows, como no navegador
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .user_agent("Tsuzuku")
        .build()
        .new_agent()
}

pub fn fetch(u: &str) -> Result<Vec<u8>, String> {
    static A: OnceLock<ureq3::Agent> = OnceLock::new();
    let mut res = A.get_or_init(|| agent(25)).get(u).call().map_err(|_| "sem conexão com o Data Dragon".to_string())?;
    if res.status().as_u16() != 200 {
        return Err(format!("Data Dragon respondeu {}", res.status()));
    }
    let mut b = Vec::new();
    res.body_mut().as_reader().take(30 << 20).read_to_end(&mut b).map_err(|_| "o Data Dragon cortou a resposta".to_string())?;
    Ok(b)
}

/// load baixa os dados públicos do patch; sem internet usa a última cópia.
pub fn load(dir: &Path) -> Result<Static, String> {
    let names = ["champion", "item", "runesReforged"];
    let cache = dir.join("ddragon");
    let ver = fetch(&(dd_base() + "/api/versions.json")).ok().and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok()).and_then(|v| v.into_iter().next()).unwrap_or_default();
    let vf = cache.join("version");
    let mut old = std::fs::read_to_string(&vf).unwrap_or_default();
    if !ver.is_empty() && ver != old {
        let got: Option<Vec<Vec<u8>>> = names
            .iter()
            .map(|n| fetch(&format!("{}/cdn/{ver}/data/pt_BR/{n}.json", dd_base())).ok().filter(|b| serde_json::from_slice::<serde::de::IgnoredAny>(b).is_ok()))
            .collect();
        if let Some(got) = got {
            for (n, b) in names.iter().zip(&got) {
                write_atomic(&cache.join(format!("{n}.json")), b).map_err(|e| format!("não consegui salvar no disco: {e}"))?;
            }
            let _ = write_atomic(&vf, ver.as_bytes());
            old = ver;
        }
    }
    if old.is_empty() {
        return Err("não consegui baixar os dados dos campeões. Verifique a internet".into());
    }
    let mut files = Vec::new();
    for n in names {
        match std::fs::read(cache.join(format!("{n}.json"))) {
            Ok(b) => files.push(b),
            Err(e) => {
                let _ = std::fs::remove_file(&vf);
                return Err(e.to_string());
            }
        }
    }
    parse(&old, &files[0], &files[1], &files[2])
}

#[derive(Deserialize)]
struct Data<T> {
    data: BTreeMap<String, T>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct ChampRaw {
    id: String,
    key: String,
    name: String,
    #[serde(deserialize_with = "nz")]
    tags: Vec<String>,
    #[serde(deserialize_with = "nz")]
    info: InfoRaw,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct InfoRaw {
    #[serde(deserialize_with = "int")]
    attack: i64,
    #[serde(deserialize_with = "int")]
    magic: i64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct ItemRaw {
    #[serde(deserialize_with = "txt")]
    name: String,
    #[serde(deserialize_with = "txt")]
    description: String,
    #[serde(deserialize_with = "nz")]
    gold: GoldRaw,
    #[serde(deserialize_with = "nz")]
    into: Vec<String>,
    #[serde(deserialize_with = "nz")]
    tags: Vec<String>,
    #[serde(deserialize_with = "nz")]
    maps: BTreeMap<String, bool>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct GoldRaw {
    #[serde(deserialize_with = "int")]
    total: i64,
    #[serde(deserialize_with = "yes")]
    purchasable: bool,
}
#[derive(Deserialize)]
struct StyleRaw {
    #[serde(flatten)]
    r: Rune,
    slots: Vec<SlotRaw>,
}
#[derive(Deserialize)]
struct SlotRaw {
    runes: Vec<Rune>,
}

/// O texto dos itens e das habilidades vem com marcacao: vira texto simples, curto.
pub fn plain_text(s: &str) -> String {
    let mut t = String::new();
    for p in s.replace("<br>", "\n").replace("</li>", "\n").replace("<li>", "\n").replace("</stats>", "\n").split('\n') {
        let p = no_html(p).replace("&nbsp;", " ").replace("&amp;", "&");
        let p = p.split_whitespace().collect::<Vec<_>>().join(" ");
        if !p.is_empty() {
            t += &p;
            t.push('\n');
        }
    }
    let t = t.trim_end().to_string();
    if t.chars().count() > 420 { t.chars().take(417).collect::<String>().trim_end().to_string() + "..." } else { t }
}

fn no_html(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        match rest[i..].find('>') {
            Some(j) => {
                out += &rest[..i];
                rest = &rest[i + j + 1..];
            }
            None => break,
        }
    }
    out + rest
}

pub fn parse(ver: &str, champion: &[u8], item: &[u8], runes: &[u8]) -> Result<Static, String> {
    let bad = |e: serde_json::Error| format!("dados do patch com problema: {e}");
    let mut s = Static { version: ver.to_string(), ..Default::default() };
    let rows = trait_rows();
    for c in serde_json::from_slice::<Data<ChampRaw>>(champion).map_err(bad)?.data.into_values() {
        let id = c.key.parse().unwrap_or(0);
        let k = c.id.to_lowercase();
        let mut ch = Champ { key: k.clone(), alias: c.id, id, name: c.name, ..Default::default() };
        if let Some(r) = rows.get(&k) {
            (ch.pos, ch.dmg, ch.traits) = (r.pos.into(), r.dmg.into(), r.traits.into());
        } else {
            // campeão novo: deduz pelas classes oficiais
            ch.dmg = if c.info.magic > c.info.attack { "M" } else { "P" }.into();
            for t in &c.tags {
                let (p, x) = match t.as_str() {
                    "Marksman" => ("B", "hi"),
                    "Support" => ("S", "p"),
                    "Mage" => ("M", ""),
                    "Assassin" => ("MJ", "d"),
                    "Tank" => ("TJ", "t"),
                    "Fighter" => ("TJ", ""),
                    _ => ("", ""),
                };
                ch.pos += p;
                ch.traits += x;
            }
        }
        s.by_id.insert(id, k.clone());
        s.champs.insert(k, ch);
    }
    for (k, it) in serde_json::from_slice::<Data<ItemRaw>>(item).map_err(bad)?.data {
        let id: i64 = k.parse().unwrap_or(0);
        let evolved = base_item(id) != 0;
        let cons = it.tags.iter().any(|t| t == "Consumable" || t == "Trinket");
        let boots = it.tags.iter().any(|t| t == "Boots") && it.gold.total >= 800 && !evolved;
        let done = !evolved && it.gold.purchasable && !boots && !cons && it.into.is_empty() && it.gold.total >= 2000 && it.maps.get("11") == Some(&true);
        s.items.insert(id, Item { id, name: no_html(&it.name), text: plain_text(&it.description), gold: it.gold.total, boots, done });
    }
    for r in serde_json::from_slice::<Vec<StyleRaw>>(runes).map_err(bad)? {
        s.runes.push(RuneStyle { id: r.r.id, name: r.r.name, icon: r.r.icon, slots: r.slots.into_iter().map(|x| x.runes.into_iter().map(|r| Rune { text: plain_text(&r.text), ..r }).collect()).collect() });
    }
    if s.champs.is_empty() || s.items.is_empty() {
        return Err("dados do patch incompletos".into());
    }
    Ok(s)
}

impl Static {
    pub fn list(&self) -> Vec<&Champ> {
        let mut v: Vec<&Champ> = self.champs.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
    pub fn name(&self, k: &str) -> String {
        self.champs.get(k).map(|c| c.name.clone()).unwrap_or_else(|| k.to_string())
    }
    pub fn id(&self, id: i64) -> Option<&Champ> {
        self.champs.get(self.by_id.get(&id)?)
    }
    pub fn keep_item(&self, id: i64) -> bool {
        self.items.get(&id).is_some_and(|it| it.done || it.boots || supp_item(id))
    }
}

pub fn supp_item(id: i64) -> bool {
    matches!(id, 3869 | 3870 | 3871 | 3876 | 3877)
}

/// Itens que evoluem durante a partida viram o que se compra na loja.
fn base_item(id: i64) -> i64 {
    match id {
        3042 => 3004,
        3040 => 3003,
        3121 => 3119,
        3013 | 3176 => 3010,
        3168 => 3008,
        3170 => 3009,
        3171 => 3158,
        3172 => 3006,
        3173 => 3111,
        3174 => 3047,
        3175 => 3020,
        _ => 0,
    }
}
pub fn shop_item(id: i64) -> i64 {
    match base_item(id) {
        0 => id,
        b => b,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn st0() -> Static {
        let mut s = Static::default();
        for (k, r) in trait_rows() {
            s.champs.insert(k.clone(), Champ { key: k, name: r.alias.into(), pos: r.pos.into(), dmg: r.dmg.into(), traits: r.traits.into(), ..Default::default() });
        }
        s
    }
    pub fn numbered() -> Static {
        let mut s = st0();
        let keys: Vec<String> = s.list().iter().map(|c| c.key.clone()).collect();
        for (i, k) in keys.into_iter().enumerate() {
            s.champs.get_mut(&k).unwrap().id = i as i64 + 1;
            s.by_id.insert(i as i64 + 1, k);
        }
        s
    }
    #[test]
    fn tira_html() {
        assert_eq!(no_html("<b>Força</b> da <i>Trindade</i>"), "Força da Trindade");
        assert_eq!(plain_text("<mainText><stats><attention>60</attention> de Poder<br>  <attention>10</attention> de Vida</stats><br><br><passive>Eco</passive><br>Cura você.</mainText>"), "60 de Poder\n10 de Vida\nEco\nCura você.");
        assert_eq!(plain_text(&"a".repeat(900)).chars().count(), 420);
    }
}
