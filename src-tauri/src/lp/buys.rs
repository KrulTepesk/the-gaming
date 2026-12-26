//! O que se compra, em que ordem, e o que muda contra cada tipo de time.

use crate::lp::agg::{Agg, Count, WL};
use crate::lp::report::Buy;
use crate::lp::riot::Timeline;
use crate::lp::statics::{Champ, Static};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Default, Debug)]
pub struct Purchases {
    pub start: Vec<i64>,
    pub buys: Vec<Buy>,
    pub skills: String,
}

const QWE: [&str; 3] = ["Q", "W", "E"];

/// purchases lê, na linha do tempo, o que um jogador comprou e em que ordem.
pub fn purchases(tl: &Timeline, pid: i64, st: &Static) -> Purchases {
    let mut o = Purchases::default();
    let mut lv = [0; 3];
    let mut maxed: Vec<usize> = Vec::new();
    let mut seen = HashSet::new();
    for e in tl.info.frames.iter().flat_map(|f| &f.events).filter(|e| e.part == pid) {
        match e.kind.as_str() {
            "ITEM_PURCHASED" => {
                if e.t < 75000 {
                    o.start.push(e.item);
                }
                if st.keep_item(e.item) {
                    o.buys.push(Buy { item: e.item, t: e.t / 1000 });
                }
            }
            "ITEM_UNDO" if e.before != 0 => {
                if e.t < 90000 {
                    if let Some(n) = o.start.iter().rposition(|x| *x == e.before) {
                        o.start.remove(n);
                    }
                }
                if o.buys.last().is_some_and(|b| b.item == e.before) {
                    o.buys.pop();
                }
            }
            // a API às vezes repete o mesmo evento
            "SKILL_LEVEL_UP" if (1..=3).contains(&e.skill) && e.level != "EVOLVE" && seen.insert((e.t, e.skill)) => {
                let k = e.skill as usize - 1;
                lv[k] += 1;
                if lv[k] == 5 {
                    maxed.push(k);
                }
            }
            _ => {}
        }
    }
    if !maxed.is_empty() {
        let mut rest: Vec<usize> = (0..3).filter(|k| !maxed.contains(k)).collect();
        rest.sort_by(|a, b| lv[*b].cmp(&lv[*a]));
        // com menos de duas dominadas e empate no resto, a ordem não é conhecida
        if rest.len() < 2 || lv[rest[0]] != lv[rest[1]] {
            o.skills = maxed.iter().chain(&rest).map(|k| QWE[*k]).collect();
        }
    }
    o
}

/// core são os itens completos na ordem de compra, sem repetir, e a primeira bota.
fn core(buys: &[Buy], st: &Static) -> (Vec<Buy>, i64) {
    let (mut items, mut boots, mut seen) = (Vec::new(), 0, HashSet::new());
    for b in buys {
        let Some(it) = st.items.get(&b.item) else { continue };
        if !seen.insert(b.item) {
            continue;
        }
        if it.done {
            items.push(b.clone());
        } else if it.boots && boots == 0 {
            boots = b.item;
        }
    }
    (items, boots)
}

fn start_key(v: &[i64]) -> String {
    let mut s = v.to_vec();
    s.sort();
    s.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct SlotStat {
    #[serde(rename = "WL")]
    wl: WL,
    #[serde(rename = "T")]
    t: i64, // soma dos segundos em que o item ficou pronto
}

/// Order guarda a ordem de compra de um campeão em uma rota.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Order {
    n: WL,
    slot: [BTreeMap<i64, SlotStat>; 3],
    reach: [WL; 3], // quem chegou a ter 1, 2 e 3 itens
    start: Count<String>,
    boots: Count<i64>,
    skills: Count<String>,
    sit: Count<String>, // "phys|3078": item entre os 3 primeiros naquela situação; item 0 é o total
}

impl Order {
    pub fn add(&mut self, start: &[i64], buys: &[Buy], skills: &str, sits: &[String], win: bool, st: &Static) {
        self.n.add(win);
        if !start.is_empty() {
            self.start.entry(start_key(start)).or_default().add(win);
        }
        if !skills.is_empty() {
            self.skills.entry(skills.into()).or_default().add(win);
        }
        let (items, boots) = core(buys, st);
        if boots != 0 {
            self.boots.entry(boots).or_default().add(win);
        }
        for (i, b) in items.iter().take(3).enumerate() {
            let s = self.slot[i].entry(b.item).or_default();
            s.wl.add(win);
            s.t += b.t;
            self.reach[i].add(win);
        }
        if items.len() < 2 {
            return;
        }
        for k in std::iter::once("all").chain(sits.iter().map(|s| s.as_str())) {
            self.sit.entry(format!("{k}|0")).or_default().add(win);
            if boots != 0 {
                self.sit.entry(format!("{k}|{boots}")).or_default().add(win);
            }
            for b in items.iter().take(3) {
                self.sit.entry(format!("{k}|{}", b.item)).or_default().add(win);
            }
        }
    }

    pub fn merge(a: &Agg, role: &str, c: &str) -> Order {
        fn wl<K: Ord + Clone>(d: &mut Count<K>, s: &Count<K>) {
            for (k, v) in s {
                d.entry(k.clone()).or_default().sum(*v);
            }
        }
        let mut o = Order::default();
        let key = format!("{role}|{c}");
        for q in a.patches.values().filter_map(|p| p.cr.get(&key)?.order.as_ref()) {
            o.n.sum(q.n);
            wl(&mut o.start, &q.start);
            wl(&mut o.skills, &q.skills);
            wl(&mut o.sit, &q.sit);
            wl(&mut o.boots, &q.boots);
            for i in 0..3 {
                o.reach[i].sum(q.reach[i]);
                for (k, v) in &q.slot[i] {
                    let s = o.slot[i].entry(*k).or_default();
                    s.wl.sum(v.wl);
                    s.t += v.t;
                }
            }
        }
        o
    }

    pub fn result(&self, st: &Static, opp: &str, foe: &[&Champ]) -> OrderRes {
        let mut r = OrderRes { n: self.n.n, w: self.n.w, starts: top(&self.start, 2), skills: top(&self.skills, 2), ..Default::default() };
        let by = |mut v: Vec<SlotItem>, n: usize| {
            v.sort_by(|a, b| b.n.cmp(&a.n).then(a.id.cmp(&b.id)));
            v.truncate(n);
            v
        };
        for i in 0..3 {
            r.slots.push(by(self.slot[i].iter().map(|(id, s)| slot_item(*id, s.wl, self.reach[i], s.t)).collect(), 4));
        }
        let mut bt = WL::default();
        self.boots.values().for_each(|w| bt.sum(*w));
        r.boots = by(self.boots.iter().map(|(id, w)| slot_item(*id, *w, bt, 0)).collect(), 3);

        // o que muda contra este time: item comprado bem mais que o normal
        let sit = |k: &str| self.sit.get(k).copied().unwrap_or_default();
        let mut keys: Vec<String> = Vec::new();
        if !opp.is_empty() {
            keys.push(format!("o:{opp}"));
        }
        keys.extend(situations(foe).into_iter().map(String::from));
        let all = sit("all|0");
        let mut seen = HashSet::new();
        for k in keys {
            let t = sit(&format!("{k}|0"));
            let rest = (all.n - t.n) as f64;
            if t.n < 15 || rest < 15.0 {
                continue;
            }
            let mut v = Vec::new();
            for (q, w) in &self.sit {
                let Some((key, ids)) = q.split_once('|') else { continue };
                let id: i64 = ids.parse().unwrap_or(0);
                if key != k || id == 0 || seen.contains(&id) || w.n < 6 {
                    continue;
                }
                let total = sit(&format!("all|{ids}")).n;
                let u = (total - w.n) as f64 / rest;
                let p = w.n as f64 / t.n as f64;
                let m = total as f64 / all.n as f64;
                let z = (p - u) / (m * (1.0 - m) * (1.0 / t.n as f64 + 1.0 / rest) + 1e-9).sqrt();
                if z >= 1.64 && p >= 1.2 * u {
                    let label = match k.as_str() {
                        "phys" => "times com muito dano físico".into(),
                        "magic" => "times com muito dano mágico".into(),
                        "tank" => "times com 2 ou mais tanques".into(),
                        "heal" => "times com muita cura".into(),
                        _ => st.name(opp),
                    };
                    v.push(VsItem { id, label, pick: p, usual: u, n: w.n, w: w.w });
                }
            }
            v.sort_by(|a, b| (b.pick - b.usual).total_cmp(&(a.pick - a.usual)).then(a.id.cmp(&b.id)));
            v.truncate(3);
            seen.extend(v.iter().map(|x| x.id));
            r.versus.extend(v);
        }
        r
    }
}

/// situations descreve o time inimigo em poucas palavras-chave.
pub fn situations(foe: &[&Champ]) -> Vec<&'static str> {
    let mut s = Vec::new();
    if foe.len() < 4 {
        return s;
    }
    let ph = foe.iter().filter(|c| c.dmg == "P").count();
    let mg = foe.iter().filter(|c| c.dmg == "M").count();
    let has = |t| foe.iter().filter(|c| c.has(t)).count();
    if ph >= 3 && ph >= mg + 2 {
        s.push("phys");
    }
    if mg >= 3 && mg > ph {
        s.push("magic");
    }
    if has("t") >= 2 {
        s.push("tank");
    }
    if has("u") >= 2 {
        s.push("heal");
    }
    s
}

#[derive(Serialize, Default, Debug)]
pub struct SlotItem {
    pub id: i64,
    pub n: i64,
    w: i64,
    pick: f64,
    diff: f64,  // vitória acima ou abaixo da média de quem chegou a esse item
    sure: bool, // a diferença passa da oscilação normal
    min: f64,
}
#[derive(Serialize, Default, Debug)]
pub struct VsItem {
    pub id: i64,
    label: String,
    pick: f64,
    usual: f64,
    pub n: i64,
    w: i64,
}
#[derive(Serialize, Default, Debug)]
pub struct OrderRes {
    n: i64,
    w: i64,
    pub slots: Vec<Vec<SlotItem>>,
    starts: Vec<Ranked>,
    boots: Vec<SlotItem>,
    skills: Vec<Ranked>,
    pub versus: Vec<VsItem>,
}
#[derive(Serialize, Default, Debug)]
pub struct Ranked {
    pub key: String,
    pub n: i64,
    pub w: i64,
}

fn slot_item(id: i64, w: WL, all: WL, t: i64) -> SlotItem {
    let (p, q) = (w.rate(), all.rate());
    let z = (p - q) / ((q * (1.0 - q)).max(0.01) / w.n as f64).sqrt();
    SlotItem { id, n: w.n, w: w.w, pick: w.n as f64 / all.n as f64, diff: p - q, sure: z.abs() >= 1.64 && w.n >= 20, min: t as f64 / w.n as f64 / 60.0 }
}

/// top são os n mais usados.
pub fn top(m: &Count<String>, n: usize) -> Vec<Ranked> {
    let mut v: Vec<Ranked> = m.iter().map(|(k, x)| Ranked { key: k.clone(), n: x.n, w: x.w }).collect();
    v.sort_by(|a, b| b.n.cmp(&a.n).then_with(|| a.key.cmp(&b.key)));
    v.truncate(n);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lp::statics::{tests::st0, Item};
    use serde_json::json;

    fn item(s: &mut Static, id: i64, done: bool, boots: bool) {
        s.items.insert(id, Item { id, done, boots, ..Default::default() });
    }

    #[test]
    fn compras_e_habilidades() {
        let mut s = st0();
        item(&mut s, 3078, true, false);
        item(&mut s, 3508, true, false);
        item(&mut s, 3158, false, true);
        item(&mut s, 1055, false, false);
        let buy = |t: i64, p: i64, i: i64| json!({"type":"ITEM_PURCHASED","timestamp":t,"participantId":p,"itemId":i});
        let undo = |t: i64, i: i64| json!({"type":"ITEM_UNDO","timestamp":t,"participantId":1,"beforeId":i,"afterId":0});
        let mut ev = vec![buy(9000, 1, 1055), buy(9500, 2, 1055), buy(10000, 1, 2003), undo(11000, 2003), buy(400000, 1, 3158), buy(600000, 1, 3508), undo(601000, 3508), buy(602000, 1, 3078), buy(900000, 1, 3508)];
        for (sk, n, t0) in [(2, 1, 1), (1, 5, 1000), (3, 5, 9000)] {
            for i in 0..n {
                for _ in 0..2 {
                    ev.push(json!({"type":"SKILL_LEVEL_UP","timestamp":t0+i,"participantId":1,"skillSlot":sk,"levelUpType":"NORMAL"})); // repetido, como a API às vezes manda
                }
            }
        }
        let tl: Timeline = serde_json::from_value(json!({"info":{"frames":[{"events":ev}]}})).unwrap();
        let p = purchases(&tl, 1, &s);
        let (it, bt) = core(&p.buys, &s);
        assert!(start_key(&p.start) == "1055" && p.skills == "QEW" && bt == 3158 && it.len() == 2 && it[0].item == 3078 && it[1].item == 3508, "{p:?}");
    }

    #[test]
    fn item_contra_oponente() {
        let mut s = st0();
        (1..=3).for_each(|i| item(&mut s, i, true, false));
        let mut o = Order::default();
        for i in 0..200 {
            let sits: Vec<String> = if i % 4 == 0 { vec!["o:aatrox".into()] } else { vec![] };
            let second = if i % 8 == 0 { 3 } else { 2 };
            o.add(&[], &[Buy { item: 1, t: 600 }, Buy { item: second, t: 900 }], "", &sits, i % 2 == 0, &s);
        }
        let r = o.result(&s, "aatrox", &[]);
        assert!(r.versus.len() == 1 && r.versus[0].id == 3 && r.versus[0].n == 25 && r.slots[0][0].n == 200, "{r:?}");
    }
}
