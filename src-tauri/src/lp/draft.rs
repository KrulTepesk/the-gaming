//! Sugestões de escolha e banimento, e a build de cada campeão.

use crate::lp::agg::{uniq, Agg, Count, ROLES, WL};
use crate::lp::buys::{top, Order, OrderRes, Ranked};
use crate::lp::model::*;
use crate::lp::report::Report;
use crate::lp::statics::{supp_item, Champ, Static};
use crate::lp::stats::{conf_level, margin};
use crate::lp::util::nz;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type ByRole = BTreeMap<String, String>;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct DraftReq {
    pub role: String, // T J M B S
    #[serde(deserialize_with = "nz")]
    pub allies: ByRole, // rota -> campeão
    #[serde(deserialize_with = "nz")]
    pub foes: ByRole,
    #[serde(deserialize_with = "nz")]
    pub bans: Vec<String>,
}

#[derive(Serialize)]
pub struct Reason {
    text: String,
    pts: f64,
    conf: i32, // -1 quando não vem de estatística
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub champ: String,
    score: f64,
    reasons: Vec<Reason>,
    n: i64,
    wr: f64,
    margin: f64,
    conf: i32,
    my_n: i64,
    my_w: i64,
}
#[derive(Serialize)]
pub struct BanIdea {
    champ: String,
    text: String,
    #[serde(skip)]
    pts: f64,
}
#[derive(Serialize)]
pub struct DraftRes {
    pub picks: Vec<Suggestion>,
    bans: Vec<BanIdea>,
    notes: Vec<String>,
}

pub fn pct(x: f64) -> String {
    format!("{:.1}%", x * 100.0).replace('.', ",")
}

pub fn games(n: i64) -> String {
    if n == 1 {
        "1 jogo".into()
    } else {
        format!("{n} jogos")
    }
}

pub fn personal(rs: &[&Report], role: &str, champ: &str, opp: &str) -> WL {
    let mut w = WL::default();
    for r in rs {
        if (role.is_empty() || r.role == role) && (champ.is_empty() || r.champ == champ) && (opp.is_empty() || r.opp == opp) {
            w.add(r.win);
        }
    }
    w
}

/// candidates são os campeões que de fato jogam a rota.
fn candidates<'a>(st: &'a Static, ag: &Agg, rs: &[&Report], role: &str) -> BTreeSet<&'a str> {
    let total = ag.games();
    let mut mine: BTreeMap<&str, i32> = BTreeMap::new();
    for r in rs.iter().filter(|r| r.role == role) {
        *mine.entry(&r.champ).or_default() += 1;
    }
    st.champs
        .iter()
        .filter(|(k, c)| {
            let n = ag.champ(role, k).n;
            (if total >= 300 { n >= 5 && n as f64 >= (2 * total) as f64 * 0.004 } else { c.pos.contains(role) }) || mine.get(k.as_str()).is_some_and(|n| *n >= 3)
        })
        .map(|(k, _)| k.as_str())
        .collect()
}

pub fn vals<'a>(m: &ByRole, st: &'a Static) -> Vec<&'a Champ> {
    ROLES.iter().filter_map(|r| st.champs.get(m.get(*r)?)).collect()
}

fn names(cs: &[&Champ], t: &str) -> String {
    let v: Vec<&str> = cs.iter().filter(|c| c.has(t)).map(|c| c.name.as_str()).collect();
    match v.split_last() {
        Some((l, r)) if !r.is_empty() => format!("{} e {l}", r.join(", ")),
        _ => v.concat(),
    }
}

fn get<'a>(m: &'a ByRole, r: &str) -> &'a str {
    m.get(r).map(|s| s.as_str()).unwrap_or("")
}

pub fn suggest(st: &Static, ag: &Agg, rs: &[&Report], sty: &ByRole, md: &Model, q: &DraftReq) -> DraftRes {
    let role = q.role.as_str();
    let ally: ByRole = q.allies.iter().filter(|(r, _)| *r != role).map(|(r, c)| (r.clone(), c.clone())).collect();
    let taken: BTreeSet<&str> = q.bans.iter().chain(ally.values()).chain(q.foes.values()).map(|s| s.as_str()).collect();
    let (al, fo) = (vals(&ally, st), vals(&q.foes, st));
    let opp = st.champs.get(get(&q.foes, role));
    let cand = candidates(st, ag, rs, role);
    // composição: cada campeão é comparado com a média das opções da rota
    let mut avg = [0.0; NF];
    let feat: BTreeMap<&str, Feats> = cand
        .iter()
        .map(|k| {
            let mut team = al.clone();
            team.push(&st.champs[*k]);
            let f = comp_feats(&team, &fo);
            (0..NF).for_each(|i| avg[i] += f[i] / cand.len() as f64);
            (*k, f)
        })
        .collect();
    // com o time incompleto, pesa menos
    let known = if al.len() < 2 { 0.0 } else { (al.len() as f64 / 4.0).min(1.0) };
    let my_avg = shrink(personal(rs, "", "", ""), 0.5, 30.0);
    let pref = get(sty, role);

    let mut picks: Vec<Suggestion> = Vec::new();
    for k in cand.iter().copied().filter(|k| !taken.contains(k)) {
        let c = &st.champs[k];
        let mut s = Suggestion { champ: k.into(), ..Default::default() };
        let mut add = |p: f64, conf: i32, text: String| {
            s.score += p;
            s.reasons.push(Reason { text, pts: (p * 10.0).round() / 10.0, conf });
        };
        let base = ag.champ(role, k);
        if base.n >= 30 {
            add(md.w[BASE] * base_logit(base) * 25.0, conf_level(base), format!("{} de vitória no seu elo em {}", pct(base.rate()), games(base.n)));
        }
        if let Some(opp) = opp {
            let mu = ag.matchup(role, k, &opp.key);
            if mu.n >= 8 {
                // só afirma vantagem quando ela passa da oscilação normal dessa amostra
                let p = mu.rate();
                let exp = base_logit(base) - base_logit(ag.champ(role, &opp.key));
                let z = (p - 0.5) / (0.25 / mu.n as f64).sqrt();
                let word = if z >= 1.28 {
                    "Leva vantagem"
                } else if z <= -1.28 {
                    "Sofre"
                } else {
                    "Equilibrado"
                };
                add(md.w[LANE] * delta_logit(mu, exp, 60.0) * 25.0, conf_level(mu), format!("{word} contra {}: {} em {}", opp.name, pct(p), games(mu.n)));
            }
            let p = personal(rs, role, k, &opp.key);
            if p.n >= 2 {
                add((shrink(p, my_avg, 20.0) - my_avg) * 100.0, conf_level(p), format!("Você tem {} vitórias em {} com ele contra {}", p.w, games(p.n), opp.name));
            }
        }
        if role == "B" || role == "S" {
            let o = get(&ally, if role == "B" { "S" } else { "B" });
            let (a, b) = if role == "B" { (k, o) } else { (o, k) };
            let d = ag.duo(a, b);
            if d.n >= 8 && ((d.rate() - 0.5) / (0.25 / d.n as f64).sqrt()).abs() >= 1.28 {
                let word = if shrink(d, 0.5, 80.0) < 0.5 { "Dupla fraca" } else { "Boa dupla" };
                let exp = base_logit(ag.champ("B", a)) + base_logit(ag.champ("S", b));
                add(md.w[DUO] * delta_logit(d, exp, 80.0) * 25.0, conf_level(d), format!("{word} com {}: {} em {}", st.name(o), pct(d.rate()), games(d.n)));
            }
        }
        let me = personal(rs, role, k, "");
        if me.n >= 3 {
            let fam = (me.n as f64).min(20.0) / 20.0;
            add(fam + (shrink(me, my_avg, 25.0) - my_avg) * 100.0, conf_level(me), format!("Você: {} vitórias em {}", me.w, games(me.n)));
        }
        if let Some(p) = pref.strip_prefix("champ:") {
            if p == k {
                add(1.5, -1, "É o seu principal nesta rota".into());
            }
        } else if !pref.is_empty() && c.has(pref) {
            add(
                1.5,
                -1,
                match pref {
                    "p" => "Suporte de proteção, o seu estilo",
                    "h" => "Hypercarry, o seu estilo",
                    _ => "Combina com o estilo que você escolheu",
                }
                .into(),
            );
        }
        // composição, com o peso que cada fator mostrou ter nas partidas do elo
        let f = feat[k];
        let mut quiet = 0.0;
        for i in NO_MAGIC..NF {
            let d = md.w[i] * (f[i] - avg[i]) * 25.0 * known;
            if d.abs() < 0.05 {
                continue;
            }
            let on = f[i] == 1.0;
            let tx = match i {
                NO_MAGIC if f[i] == 0.0 && c.dmg != "P" => "Traz dano mágico, que falta no time".into(),
                NO_MAGIC if on => "O time ficaria sem dano mágico".into(),
                NO_PHYS if f[i] == 0.0 && c.dmg != "M" => "Traz dano físico, que falta no time".into(),
                NO_PHYS if on => "O time ficaria sem dano físico".into(),
                NO_FRONT if f[i] == 0.0 && c.has("t") => "Dá linha de frente ao time".into(),
                NO_ENGAGE if f[i] == 0.0 && c.has("e") => "Dá início de luta ao time".into(),
                PROTECT if on && c.has("p") && count(&al, "h") > 0 => format!("Protege {}", names(&al, "h")),
                PROTECT if on && c.has("h") => format!("{} {} você", names(&al, "p"), if count(&al, "p") > 1 { "protegem" } else { "protege" }),
                EXPOSED if c.has("i") && f[i] > 0.0 => format!("Pouca mobilidade contra {}", names(&fo, "d")),
                PEEL if on && c.has("p") => format!("Segura o mergulho de {}", names(&fo, "d")),
                SHRED if on && c.has("h") => "Dano constante contra muitos tanques".into(),
                _ => String::new(),
            };
            if tx.is_empty() {
                quiet += d;
            } else {
                add(d, -1, tx);
            }
        }
        s.score += quiet;
        if base.n > 0 {
            (s.n, s.wr, s.margin, s.conf) = (base.n, base.rate(), margin(base), conf_level(base));
        }
        (s.my_n, s.my_w) = (me.n, me.w);
        s.reasons.sort_by(|a, b| b.pts.abs().total_cmp(&a.pts.abs()));
        picks.push(s);
    }
    let level = |s: &Suggestion| (s.score * 1e6).round(); // empate é empate, mesmo com sobra de arredondamento
    picks.sort_by(|a, b| level(b).total_cmp(&level(a)).then_with(|| a.champ.cmp(&b.champ)));
    picks.truncate(12);

    // banimentos: fortes no elo, ruins para o seu campeão ou para você
    let mut plan = get(&q.allies, role);
    if plan.is_empty() {
        plan = pref.strip_prefix("champ:").unwrap_or("");
    }
    let total = ag.games();
    let mut bans: Vec<BanIdea> = Vec::new();
    for k in candidates(st, ag, &[], role) {
        if taken.contains(k) || k == plan {
            continue;
        }
        let w = ag.champ(role, k);
        let (mut pts, mut tx) = (0.0, Vec::new());
        if total >= 300 && w.n >= 30 {
            let pick = w.n as f64 / (2 * total) as f64;
            pts += (shrink(w, 0.5, 150.0) - 0.5) * 100.0 * (pick * 12.0).min(1.0);
            tx.push(format!("{} de vitória em {}", pct(w.rate()), games(w.n)));
        }
        if !plan.is_empty() {
            let mu = ag.matchup(role, k, plan);
            if mu.n >= 8 {
                let d = shrink(mu, 0.5, 40.0) - 0.5;
                pts += d * 100.0;
                if d > 0.004 {
                    tx.push(format!("vence {} em {} de {}", st.name(plan), pct(mu.rate()), games(mu.n)));
                }
            }
        }
        let p = personal(rs, role, "", k);
        if p.n >= 3 && p.w * 2 < p.n {
            pts += (0.5 - shrink(p, 0.5, 6.0)) * 30.0;
            tx.push(format!("você perdeu {} de {} contra ele", p.n - p.w, p.n));
        }
        if pts > 0.3 && !tx.is_empty() {
            bans.push(BanIdea { champ: k.into(), text: tx.join(", "), pts });
        }
    }
    bans.sort_by(|a, b| b.pts.total_cmp(&a.pts).then_with(|| a.champ.cmp(&b.champ)));
    bans.truncate(5);

    let mut full = al.clone();
    full.extend(st.champs.get(get(&q.allies, role)));
    let mut notes = Vec::new();
    if full.len() >= 4 {
        if count(&full, "t") == 0 {
            notes.push("Seu time está sem linha de frente.".into());
        }
        if count(&full, "e") == 0 {
            notes.push("Seu time tem pouco início de luta. Jogar por contra-ataque ajuda.".into());
        }
    }
    notes.extend(foe_notes(&fo));
    DraftRes { picks, bans, notes }
}

pub fn foe_notes(fo: &[&Champ]) -> Vec<String> {
    let mut n = Vec::new();
    if fo.len() < 3 {
        return n;
    }
    let ph = fo.iter().filter(|c| c.dmg == "P").count();
    let mg = fo.iter().filter(|c| c.dmg == "M").count();
    if ph >= 3 && ph > mg {
        n.push(format!("{ph} dos {} inimigos causam dano físico: armadura rende mais.", fo.len()));
    }
    if mg >= 3 && mg > ph {
        n.push(format!("{mg} dos {} inimigos causam dano mágico: resistência mágica rende mais.", fo.len()));
    }
    if count(fo, "u") >= 2 {
        n.push(format!("Muita cura do outro lado ({}): considere um item que reduz cura.", names(fo, "u")));
    }
    if count(fo, "t") >= 3 {
        n.push("Muitos tanques do outro lado: considere penetração ou dano por vida máxima.".into());
    }
    n
}

#[derive(Serialize)]
struct BuildItem {
    id: i64,
    pick: f64,
    n: i64,
    w: i64,
}
#[derive(Serialize)]
struct BuildSide {
    n: i64,
    w: i64,
    runes: Vec<Ranked>,
    boots: Vec<BuildItem>,
    items: Vec<BuildItem>,
    supp: Vec<BuildItem>,
    spells: Vec<Ranked>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildRes {
    elo: BuildSide,
    mine: BuildSide,
    start: Vec<i64>,
    order: Vec<i64>,
    notes: Vec<String>,
    buy: OrderRes,    // ordem de compra no elo
    my_buy: OrderRes, // a sua
}

fn side(st: &Static, w: WL, runes: &Count<String>, spells: &Count<String>, items: &Count<i64>) -> BuildSide {
    let mut v: Vec<BuildItem> = items.iter().map(|(id, x)| BuildItem { id: *id, pick: if w.n > 0 { x.n as f64 / w.n as f64 } else { 0.0 }, n: x.n, w: x.w }).collect();
    v.sort_by(|a, b| b.n.cmp(&a.n).then(a.id.cmp(&b.id)));
    let mut o = BuildSide { n: w.n, w: w.w, runes: top(runes, 3), boots: vec![], items: vec![], supp: vec![], spells: top(spells, 2) };
    for b in v {
        let it = st.items.get(&b.id);
        let (to, max) = if supp_item(b.id) {
            (&mut o.supp, 2)
        } else if it.is_some_and(|i| i.boots) {
            (&mut o.boots, 3)
        } else if it.is_some_and(|i| i.done) {
            (&mut o.items, 10)
        } else {
            continue;
        };
        if to.len() < max {
            to.push(b);
        }
    }
    o
}

pub fn build(st: &Static, ag: &Agg, rs: &[&Report], champ: &str, role: &str, foes: &ByRole) -> BuildRes {
    let elo = side(st, ag.champ(role, champ), &ag.merged(role, champ, |c| &c.runes), &ag.merged(role, champ, |c| &c.spells), &ag.merged(role, champ, |c| &c.items));
    let (mut ru, mut sp, mut it) = (Count::new(), Count::new(), Count::new());
    let (mut starts, mut orders): (Count<Vec<i64>>, Count<Vec<i64>>) = Default::default();
    let mut w = WL::default();
    let mut mo = Order::default();
    for r in rs.iter().filter(|r| r.champ == champ && r.role == role) {
        w.add(r.win);
        if !r.runes.is_empty() {
            ru.entry(r.runes.clone()).or_default().add(r.win);
        }
        sp.entry(r.spells.clone()).or_default().add(r.win);
        for i in uniq(&r.items).into_iter().filter(|i| st.keep_item(*i)) {
            it.entry(i).or_default().add(r.win);
        }
        if !r.start.is_empty() {
            let mut s = r.start.clone();
            s.sort();
            starts.entry(s).or_default().add(r.win);
        }
        let done: Vec<i64> = r.buys.iter().map(|b| b.item).filter(|i| st.items.get(i).is_some_and(|x| x.done)).collect();
        let o = uniq(&done);
        if o.len() >= 3 {
            orders.entry(o[..3].to_vec()).or_default().add(r.win);
        }
        if r.has_tl {
            mo.add(&r.start, &r.buys, &r.skills, &[], r.win, st);
        }
    }
    let best = |m: &Count<Vec<i64>>| m.iter().rev().max_by_key(|(_, v)| v.n).map(|(k, _)| k.clone()).unwrap_or_default();
    let fo = vals(foes, st);
    BuildRes {
        elo,
        mine: side(st, w, &ru, &sp, &it),
        start: best(&starts),
        order: best(&orders),
        notes: foe_notes(&fo),
        buy: Order::merge(ag, role, champ).result(st, get(foes, role), &fo),
        my_buy: mo.result(st, "", &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lp::statics::tests::st0;
    fn roles(v: &[(&str, &str)]) -> ByRole {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    #[test]
    fn regras_do_draft() {
        let s = st0();
        let sty = roles(&[("T", "champ:gangplank"), ("B", "h"), ("S", "p")]);
        let ask = |q: DraftReq| suggest(&s, &Agg::default(), &[], &sty, &guess_model(0), &q).picks;
        let r = ask(DraftReq { role: "S".into(), allies: roles(&[("B", "jinx")]), foes: roles(&[("T", "camille"), ("M", "zed"), ("J", "lulu")]), bans: vec!["janna".into()] });
        assert!(r.iter().all(|p| p.champ != "janna" && p.champ != "lulu"), "sugeriu campeão indisponível");
        assert!(r[..5].iter().all(|p| s.champs[&p.champ].has("p")), "esperava proteção no topo da lista");
        assert_eq!(ask(DraftReq { role: "T".into(), ..Default::default() })[0].champ, "gangplank");
        assert_ne!(ask(DraftReq { role: "T".into(), foes: roles(&[("T", "gangplank")]), ..Default::default() })[0].champ, "gangplank");
    }
}
