//! Estatística anônima das partidas do elo escolhido. Nenhum nome ou identificador de
//! jogador é guardado aqui, só contagens por campeão.

use crate::lp::buys::{purchases, situations, Order};
use crate::lp::riot::{Match, Participant, Timeline};
use crate::lp::statics::{Champ, Static};
use crate::lp::stats::BENCHES;
use crate::lp::util::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct WL {
    #[serde(rename = "N")]
    pub n: i64,
    #[serde(rename = "W")]
    pub w: i64,
}
impl WL {
    pub fn new(n: i64, w: i64) -> Self {
        WL { n, w }
    }
    pub fn add(&mut self, win: bool) {
        self.n += 1;
        self.w += win as i64;
    }
    pub fn sum(&mut self, o: WL) {
        self.n += o.n;
        self.w += o.w;
    }
    /// rate é a taxa de vitória. Só faz sentido com n > 0.
    pub fn rate(&self) -> f64 {
        self.w as f64 / self.n as f64
    }
}

pub type Count<K> = BTreeMap<K, WL>;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
pub struct ChampRole {
    #[serde(rename = "WL")]
    pub wl: WL,
    #[serde(rename = "Runes")]
    pub runes: Count<String>,
    #[serde(rename = "Items")]
    pub items: Count<i64>,
    #[serde(rename = "Spells")]
    pub spells: Count<String>,
    #[serde(rename = "Order")]
    pub order: Option<Box<Order>>, // só das partidas com linha do tempo
}

/// Draft é uma partida reduzida a campeões por rota: azul T J M B S, vermelho T J M B S.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Draft {
    #[serde(rename = "C")]
    pub c: [i16; 10],
    #[serde(rename = "Win")]
    pub win: bool, // azul venceu
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
pub struct PatchAgg {
    #[serde(rename = "Games")]
    pub games: i64,
    #[serde(rename = "CR")]
    pub cr: BTreeMap<String, ChampRole>, // "T|gangplank"
    #[serde(rename = "MU")]
    pub mu: Count<String>, // "T|gangplank|aatrox": vitórias do primeiro
    #[serde(rename = "Duo")]
    pub duo: Count<String>, // "jinx|lulu" (atirador|suporte)
    #[serde(rename = "Bans")]
    pub bans: BTreeMap<String, i64>,
    #[serde(rename = "Drafts")]
    pub drafts: Vec<Draft>,
    #[serde(rename = "Bench")]
    pub bench: Count<String>, // "T|cs10|7": vitórias de quem ficou naquela faixa
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Agg {
    #[serde(rename = "Patches")]
    pub patches: BTreeMap<String, PatchAgg>,
    #[serde(rename = "Seen")]
    pub seen: BTreeMap<String, i64>,
    #[serde(rename = "Tier")]
    pub tier: String,
}

pub const ROLES: [&str; 5] = ["T", "J", "M", "B", "S"];

pub fn pos_letter(p: &str) -> &'static str {
    match p {
        "TOP" => "T",
        "JUNGLE" => "J",
        "MIDDLE" => "M",
        "BOTTOM" => "B",
        "UTILITY" => "S",
        _ => "",
    }
}

pub fn patch_of(v: &str) -> String {
    let p: Vec<&str> = v.splitn(3, '.').collect();
    if p.len() < 2 {
        v.to_string()
    } else {
        format!("{}.{}", p[0], p[1])
    }
}

impl Match {
    pub fn valid(&self) -> bool {
        let i = &self.info;
        i.map == 11 && i.p.len() == 10 && i.duration >= 300 && i.p.iter().all(|p| !p.remake && !pos_letter(&p.pos).is_empty())
    }
}

const MAX_DRAFTS: usize = 60000;

pub fn spell_key(a: i64, b: i64) -> String {
    format!("{},{}", a.min(b), a.max(b))
}

pub fn uniq(v: &[i64]) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    for &x in v {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

fn patch_num(p: &str) -> i64 {
    let (a, b, _) = cut(p, '.');
    a.parse::<i64>().unwrap_or(0) * 100 + b.parse::<i64>().unwrap_or(0)
}

impl Agg {
    pub fn add(&mut self, m: &Match, tl: Option<&Timeline>, st: &Static) {
        if self.seen.contains_key(&m.metadata.id) {
            return;
        }
        self.seen.insert(m.metadata.id.clone(), now_s());
        if m.info.queue != 420 || !m.valid() {
            return;
        }
        let pa = self.patches.entry(patch_of(&m.info.version)).or_default();
        pa.games += 1;
        let mut side: [Vec<&Champ>; 2] = Default::default();
        let (mut dr, mut whole) = (Draft::default(), true);
        let mut by: BTreeMap<(i64, &str), &Participant> = BTreeMap::new();
        for p in &m.info.p {
            let r = pos_letter(&p.pos);
            by.insert((p.team, r), p);
            let s = (p.team == 200) as usize;
            let Some(c) = st.champs.get(&p.champ.to_lowercase()) else {
                whole = false;
                continue;
            };
            side[s].push(c);
            dr.c[s * 5 + ROLES.iter().position(|x| *x == r).unwrap_or(0)] = c.id as i16;
            if s == 0 {
                dr.win = p.win;
            }
        }
        if whole && !dr.c.contains(&0) && pa.drafts.len() < MAX_DRAFTS {
            pa.drafts.push(dr);
        }
        for p in &m.info.p {
            let (r, c) = (pos_letter(&p.pos), p.champ.to_lowercase());
            let foe = by.get(&(300 - p.team, r)).map(|o| o.champ.to_lowercase());
            let cr = pa.cr.entry(format!("{r}|{c}")).or_default();
            cr.wl.add(p.win);
            let ru = p.runes();
            if !ru.is_empty() {
                cr.runes.entry(ru).or_default().add(p.win);
            }
            for it in uniq(&p.items()) {
                if it != 0 && st.keep_item(it) {
                    cr.items.entry(it).or_default().add(p.win);
                }
            }
            for b in &BENCHES {
                if let (Some(v), true) = ((b.of)(p, m.info.duration), b.fits(r)) {
                    pa.bench.entry(format!("{r}|{}|{}", b.id, b.bucket(v))).or_default().add(p.win);
                }
            }
            cr.spells.entry(spell_key(p.s1, p.s2)).or_default().add(p.win);
            if let Some(o) = &foe {
                pa.mu.entry(format!("{r}|{c}|{o}")).or_default().add(p.win);
            }
            if let Some(tl) = tl.filter(|t| t.info.frames.len() > 5) {
                let mut sits: Vec<String> = situations(&side[(p.team != 200) as usize]).into_iter().map(String::from).collect();
                if let Some(o) = &foe {
                    sits.push(format!("o:{o}"));
                }
                let b = purchases(tl, p.id, st);
                cr.order.get_or_insert_default().add(&b.start, &b.buys, &b.skills, &sits, p.win, st);
            }
            if r == "B" {
                if let Some(s) = by.get(&(p.team, "S")) {
                    pa.duo.entry(format!("{c}|{}", s.champ.to_lowercase())).or_default().add(p.win);
                }
            }
        }
        for b in m.info.teams.iter().flat_map(|t| &t.bans) {
            if let Some(k) = st.by_id.get(&b.champ) {
                *pa.bans.entry(k.clone()).or_default() += 1;
            }
        }
    }

    /// prune guarda os 2 patches mais novos e esquece ids com mais de 40 dias.
    pub fn prune(&mut self) {
        while self.patches.len() > 2 {
            let low = self.patches.keys().min_by_key(|p| patch_num(p)).cloned().unwrap_or_default();
            self.patches.remove(&low);
        }
        let old = now_s() - 40 * 24 * 3600;
        self.seen.retain(|_, t| *t >= old);
    }

    pub fn games(&self) -> i64 {
        self.patches.values().map(|p| p.games).sum()
    }
    pub fn wl(&self, get: impl Fn(&PatchAgg) -> Option<&WL>) -> WL {
        let mut w = WL::default();
        for x in self.patches.values().filter_map(get) {
            w.sum(*x);
        }
        w
    }
    pub fn champ(&self, role: &str, c: &str) -> WL {
        let k = format!("{role}|{c}");
        self.wl(|p| p.cr.get(&k).map(|x| &x.wl))
    }
    pub fn matchup(&self, role: &str, c: &str, o: &str) -> WL {
        let k = format!("{role}|{c}|{o}");
        self.wl(|p| p.mu.get(&k))
    }
    pub fn duo(&self, adc: &str, sup: &str) -> WL {
        let k = format!("{adc}|{sup}");
        self.wl(|p| p.duo.get(&k))
    }
    /// merged soma um mapa de contagens dos patches guardados.
    pub fn merged<K: Ord + Clone>(&self, role: &str, c: &str, get: impl Fn(&ChampRole) -> &Count<K>) -> Count<K> {
        let key = format!("{role}|{c}");
        let mut out = Count::new();
        for x in self.patches.values().filter_map(|p| p.cr.get(&key)) {
            for (k, w) in get(x) {
                out.entry(k.clone()).or_default().sum(*w);
            }
        }
        out
    }
    pub fn drafts(&self) -> Vec<Draft> {
        self.patches.values().flat_map(|p| p.drafts.iter().cloned()).collect()
    }

    pub fn load(p: &Path) -> Option<Agg> {
        let mut b = Vec::new();
        flate2::read::GzDecoder::new(std::fs::File::open(p).ok()?).read_to_end(&mut b).ok()?;
        if p.extension().is_some_and(|e| e == "gob") {
            return serde_json::from_value(crate::lp::gob::decode(&b)?).ok(); // de quando o app era em Go
        }
        serde_json::from_slice(&b).ok()
    }
}

pub fn save_packed(p: &Path, json: &[u8]) -> std::io::Result<()> {
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(json)?;
    write_atomic(p, &z.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guarda_dois_patches() {
        let mut a = Agg::default();
        for p in ["16.9", "16.10", "16.11"] {
            a.patches.insert(p.into(), PatchAgg::default());
        }
        a.prune();
        assert!(a.patches.len() == 2 && !a.patches.contains_key("16.9"));
    }
}
