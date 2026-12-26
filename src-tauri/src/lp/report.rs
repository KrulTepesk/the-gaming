//! O resumo de cada partida sua e a análise do conjunto delas.

use crate::lp::agg::{patch_of, pos_letter, spell_key, Count, WL};
use crate::lp::buys::purchases;
use crate::lp::riot::{Match, Participant, Timeline};
use crate::lp::statics::Static;
use crate::lp::stats::conf_level;
use crate::lp::util::nz;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const REPORT_VERSION: i64 = 3;

/// Report é o resumo de uma partida sua. Dos outros jogadores fica só o campeão.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Report {
    pub v: i64,
    pub id: String,
    pub when: i64,
    pub dur: i64,
    pub queue: i64,
    pub patch: String,
    pub role: String,
    pub champ: String,
    pub opp: String,
    pub win: bool,
    pub k: i64,
    pub d: i64,
    pub a: i64,
    pub cs: i64,
    pub kp: f64,
    pub dmg_share: f64,
    pub vision: i64,
    #[serde(rename = "oppVision")]
    pub opp_vis: i64,
    pub opp_cs: i64,
    pub pinks: i64,
    #[serde(deserialize_with = "nz")]
    pub items: Vec<i64>,
    #[serde(deserialize_with = "nz")]
    pub buys: Vec<Buy>,
    #[serde(deserialize_with = "nz")]
    pub start: Vec<i64>,
    pub skills: String,
    pub runes: String,
    pub spells: String,
    #[serde(deserialize_with = "nz")]
    pub allies: Vec<String>,
    #[serde(deserialize_with = "nz")]
    pub foes: Vec<String>,
    pub blue: bool,
    #[serde(deserialize_with = "nz")]
    pub gold_diff: Vec<i64>, // por minuto, contra seu oponente de rota
    pub csd10: i64,
    pub cs10: i64,
    pub cs15: i64,
    #[serde(deserialize_with = "nz")]
    pub deaths: Vec<Death>,
    #[serde(deserialize_with = "nz")]
    pub flags: Vec<String>,
    pub has_tl: bool,
}
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Buy {
    pub item: i64,
    pub t: i64,
}
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Death {
    pub t: i64,
    pub x: i64,
    pub y: i64,
    pub by: String,
    pub n: i64,
    pub bounty: i64,
    #[serde(deserialize_with = "nz")]
    pub why: Vec<String>,
}
impl Report {
    pub fn mins(&self) -> f64 {
        self.dur as f64 / 60.0
    }
    pub fn has(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }
    /// gold15 é a diferença de ouro na rota aos 15 minutos, se a partida chegou lá.
    pub fn gold15(&self) -> Option<i64> {
        self.gold_diff.get(15).copied()
    }
}

/// Erros que o app reconhece: código, nome e o que fazer.
pub const FLAGS: [(&str, &str, &str); 10] = [
    ("early", "3 ou mais mortes antes dos 14 minutos", "Depois da segunda morte na rota, jogue pelo farm embaixo da torre até o próximo item, em vez de tentar recuperar a troca."),
    ("gank", "Morte na rota para 2 ou mais inimigos", "Antes de avançar a onda, confira onde o caçador inimigo apareceu por último. Sem essa informação, segure a onda no seu lado."),
    ("alone", "Morte longe do time, no lado inimigo, depois dos 14 minutos", "Só passe do rio na lateral quando souber onde estão pelo menos 3 inimigos."),
    ("objective", "Morte até 1 minuto antes de o inimigo pegar dragão, Arauto ou Barão", "Um minuto antes do objetivo, pare de disputar onda lateral: volte à base ou chegue junto com o time."),
    ("lead", "Derrota depois de estar 500 de ouro à frente aos 15 minutos", "Com vantagem, reveja o que fez entre 15 e 25 minutos: é ali que ela costuma ser devolvida."),
    ("cs", "15 ou mais de farm atrás do oponente aos 10 minutos", "Treine os 10 primeiros minutos e aceite perder troca para não perder onda batendo na torre."),
    ("csdrop", "Farm por minuto cai mais de 30% depois da rota", "Entre um objetivo e outro, pegue a onda lateral mais próxima antes de agrupar."),
    ("vision", "Placar de visão bem abaixo do oponente da mesma função", "Compre sentinela de controle em cada volta à base e use o amuleto assim que recarregar."),
    ("kp", "Participação em menos de 40% dos abates do time", "Olhe o mapa a cada onda limpa e vá junto quando o time começar uma luta perto."),
    ("bounty", "Entregou recompensa de 300 ou mais de ouro", "Com recompensa na cabeça, sua morte vale mais que o abate. Entre na luta por último."),
];
/// flag_text devolve o nome e a dica de um erro.
pub fn flag_text(f: &str) -> Option<(&'static str, &'static str)> {
    FLAGS.iter().find(|x| x.0 == f).map(|x| (x.1, x.2))
}

/// build_report resume a partida do jogador "puuid". tl pode faltar.
pub fn build_report(m: &Match, tl: Option<&Timeline>, puuid: &str, st: &Static) -> Option<Report> {
    if !m.valid() {
        return None;
    }
    let me = m.info.p.iter().find(|p| p.puuid == puuid)?;
    let mut r = Report {
        v: REPORT_VERSION,
        id: m.metadata.id.clone(),
        when: m.info.creation,
        dur: m.info.duration,
        queue: m.info.queue,
        patch: patch_of(&m.info.version),
        role: pos_letter(&me.pos).into(),
        champ: me.champ.to_lowercase(),
        win: me.win,
        k: me.k,
        d: me.d,
        a: me.a,
        cs: me.cs(),
        vision: me.vision,
        pinks: me.pinks,
        runes: me.runes(),
        spells: spell_key(me.s1, me.s2),
        blue: me.team == 100,
        ..Default::default()
    };
    let (mut kills, mut dmg) = (0, 0);
    let mut op: Option<&Participant> = None;
    for p in &m.info.p {
        let c = p.champ.to_lowercase();
        if p.team == me.team {
            kills += p.k;
            dmg += p.dmg;
            if !std::ptr::eq(p, me) {
                r.allies.push(c);
            }
        } else {
            r.foes.push(c);
            if p.pos == me.pos {
                op = Some(p);
            }
        }
    }
    if kills > 0 {
        r.kp = (me.k + me.a) as f64 / kills as f64;
    }
    if dmg > 0 {
        r.dmg_share = me.dmg as f64 / dmg as f64;
    }
    r.items = me.items().into_iter().filter(|it| st.items.get(it).is_some_and(|x| *it != me.quest || x.boots)).collect();
    let op = op?;
    (r.opp, r.opp_vis, r.opp_cs) = (op.champ.to_lowercase(), op.vision, op.cs());

    let mut flags: BTreeSet<&str> = BTreeSet::new();
    if let Some(tl) = tl.filter(|t| t.info.frames.len() > 5) {
        r.has_tl = true;
        let fr = &tl.info.frames;
        for (i, f) in fr.iter().enumerate() {
            let (a, b) = (f.of(me.id), f.of(op.id));
            r.gold_diff.push(a.gold - b.gold);
            if i == 10 {
                r.cs10 = a.minions + a.jungle;
                r.csd10 = r.cs10 - b.minions - b.jungle;
            }
            if i == 15 {
                r.cs15 = a.minions + a.jungle;
            }
        }
        let events = || fr.iter().flat_map(|f| &f.events);
        let lost: Vec<i64> = events().filter(|e| e.kind == "ELITE_MONSTER_KILL" && e.team != me.team && e.team != 0 && e.monster != "HORDE").map(|e| e.t).collect();
        let b = purchases(tl, me.id, st);
        (r.start, r.buys, r.skills) = (b.start, b.buys, b.skills);
        let mut early = 0;
        for e in events().filter(|e| e.kind == "CHAMPION_KILL" && e.victim == me.id) {
            let by = m.info.p.iter().find(|p| p.id == e.killer).map(|p| p.champ.to_lowercase()).unwrap_or_default();
            let mut d = Death { t: e.t / 1000, x: e.pos.x, y: e.pos.y, by, n: (e.killer > 0) as i64 + e.assists.len() as i64, bounty: e.shutdown, why: vec![] };
            if e.t < 14 * 60000 {
                early += 1;
                if d.n >= 2 {
                    d.why.push("gank".into());
                }
            } else {
                // lado inimigo: acima da diagonal do rio para o azul, abaixo para o vermelho
                let foe_side = if me.team == 200 { d.x + d.y < 13800 } else { d.x + d.y > 15800 };
                if foe_side {
                    // posição dos aliados no minuto mais próximo (a API só dá por minuto)
                    let j = (((e.t + 30000) / 60000) as usize).min(fr.len() - 1);
                    let near = m.info.p.iter().any(|p| {
                        let q = fr[j].of(p.id).pos;
                        p.team == me.team && p.id != me.id && ((q.x - d.x) as f64).hypot((q.y - d.y) as f64) < 3500.0
                    });
                    if !near {
                        d.why.push("alone".into());
                    }
                }
            }
            if lost.iter().any(|o| *o > e.t && o - e.t <= 60000) {
                d.why.push("objective".into());
            }
            if d.bounty >= 300 {
                d.why.push("bounty".into());
            }
            for f in ["gank", "alone", "objective", "bounty"] {
                if d.why.iter().any(|w| w == f) {
                    flags.insert(f);
                }
            }
            r.deaths.push(d);
        }
        let mut on = |f: &'static str, b: bool| {
            if b {
                flags.insert(f);
            }
        };
        on("early", early >= 3);
        on("lead", !r.win && r.gold15().is_some_and(|g| g >= 500));
        on("cs", r.role != "S" && r.gold_diff.len() > 10 && r.csd10 <= -15);
        on("csdrop", ["T", "M", "B"].contains(&r.role.as_str()) && r.mins() >= 22.0 && r.cs15 > 0 && (r.cs - r.cs15) as f64 / (r.mins() - 15.0) < 0.7 * r.cs15 as f64 / 15.0);
    }
    if r.opp_vis >= 10 && (r.vision as f64) < 0.7 * r.opp_vis as f64 {
        flags.insert("vision");
    }
    if kills >= 10 && r.kp < 0.4 {
        flags.insert("kp");
    }
    r.flags = flags.into_iter().map(String::from).collect();
    Some(r)
}

#[derive(Serialize, Debug)]
pub struct Pattern {
    pub id: String,
    title: &'static str,
    tip: &'static str,
    games: i64,
    of: i64,
    #[serde(rename = "withWr")]
    pub with_wr: f64,
    #[serde(rename = "withoutWr")]
    pub wo_wr: f64,
    conf: i32,
    matches: Vec<String>,
}
#[derive(Serialize)]
struct Avg {
    label: &'static str,
    me: f64,
    opp: f64,
    unit: &'static str,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Trend {
    label: &'static str,
    prev: f64,
    now: f64,
    dec: i32,
    lower_is_better: bool,
    unit: &'static str,
    real: bool, // a diferença dificilmente é só variação entre partidas
}
#[derive(Serialize)]
struct ChampLine {
    champ: String,
    n: i64,
    w: i64,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    n: usize,
    w: usize,
    pub patterns: Vec<Pattern>,
    avgs: Vec<Avg>,
    trends: Vec<Trend>,
    trend_n: usize,
    champs: Vec<ChampLine>,
    hard: Vec<ChampLine>,
    deaths: Vec<Death>,
}

pub const MIN_SAMPLE: usize = 5;

/// applies diz se dava para medir este erro na partida.
pub fn applies(f: &str, r: &Report) -> bool {
    let need_tl = !matches!(f, "vision" | "kp" | "lead");
    !(need_tl && !r.has_tl || f == "cs" && r.role == "S" || f == "csdrop" && (r.role == "S" || r.role == "J"))
}

fn mean(set: &[&Report], f: impl Fn(&Report) -> Option<f64>) -> (f64, usize) {
    let v: Vec<f64> = set.iter().filter_map(|r| f(r)).collect();
    (if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 }, v.len())
}

pub fn analyze(rs: &[&Report]) -> Analysis {
    let min = MIN_SAMPLE as i64;
    let mut a = Analysis { n: rs.len(), w: rs.iter().filter(|r| r.win).count(), ..Default::default() };
    let (mut ch, mut hard, mut hits): (Count<String>, Count<String>, Count<&str>) = Default::default();
    let mut at: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for r in rs {
        ch.entry(r.champ.clone()).or_default().add(r.win);
        hard.entry(r.opp.clone()).or_default().add(r.win);
        for f in r.flags.iter().filter(|f| *f != "lead") {
            // "lead" só existe em derrota; entra separado
            hits.entry(f).or_default().add(r.win);
            at.entry(f).or_default().push(r.id.clone());
        }
        for d in &r.deaths {
            let mut d = d.clone();
            // espelha o lado vermelho para ler tudo como se fosse o time azul
            if !r.blue {
                (d.x, d.y) = (14870 - d.x, 14980 - d.y);
            }
            a.deaths.push(d);
        }
    }
    for (f, w) in &hits {
        let mut all = WL::default();
        rs.iter().filter(|r| applies(f, r)).for_each(|r| all.add(r.win));
        let Some((title, tip)) = flag_text(f) else { continue };
        if w.n < min || all.n - w.n < min {
            continue;
        }
        let (n1, n2) = (w.n as f64, (all.n - w.n) as f64);
        let (with_wr, wo_wr) = (w.rate(), (all.w - w.w) as f64 / n2);
        // só entra o que dificilmente é coincidência (teste de duas proporções)
        let pool = all.rate();
        let sd = (pool * (1.0 - pool) * (1.0 / n1 + 1.0 / n2)).sqrt();
        let z = if sd > 0.0 { (wo_wr - with_wr) / sd } else { 0.0 };
        if z >= 1.28 {
            let conf = 1 + (z >= 1.64) as i32 + (z >= 2.33) as i32;
            a.patterns.push(Pattern { id: f.to_string(), title, tip, games: w.n, of: all.n, with_wr, wo_wr, conf, matches: at.remove(f).unwrap_or_default() });
        }
    }
    let cost = |p: &Pattern| p.games as f64 * (p.wo_wr - p.with_wr);
    a.patterns.sort_by(|x, y| cost(y).total_cmp(&cost(x)));
    let ahead: Vec<&&Report> = rs.iter().filter(|r| r.gold15().is_some_and(|g| g >= 500)).collect();
    let lost: Vec<String> = ahead.iter().filter(|r| !r.win).map(|r| r.id.clone()).collect();
    let (n, l) = (ahead.len() as i64, lost.len() as i64);
    if n >= min && l as f64 / n as f64 >= 0.35 {
        let (title, tip) = flag_text("lead").unwrap_or_default();
        a.patterns.push(Pattern { id: "lead".into(), title, tip, games: l, of: n, with_wr: -1.0, wo_wr: -1.0, conf: conf_level(WL::new(n, n - l)), matches: lost });
    }

    let lane = |r: &Report, v: i64| (r.role != "S").then_some(v as f64 / r.mins());
    let (v, n) = mean(rs, |r| lane(r, r.cs));
    if n > 0 {
        a.avgs.push(Avg { label: "Farm por minuto", me: v, opp: mean(rs, |r| lane(r, r.opp_cs)).0, unit: "" });
    }
    if !rs.is_empty() {
        a.avgs.push(Avg { label: "Visão por minuto", me: mean(rs, |r| Some(r.vision as f64 / r.mins())).0, opp: mean(rs, |r| Some(r.opp_vis as f64 / r.mins())).0, unit: "" });
    }

    // evolução: partidas mais novas contra as anteriores (rs vem do mais novo ao mais velho)
    let h = (rs.len() / 2).min(20);
    if h >= MIN_SAMPLE {
        let (now, prev) = (&rs[..h], &rs[h..2 * h]);
        a.trend_n = h;
        let mut add = |label, unit, dec, lower, f: &dyn Fn(&Report) -> Option<f64>| {
            let ((x, n1), (y, n2)) = (mean(now, f), mean(prev, f));
            if n1 >= MIN_SAMPLE && n2 >= MIN_SAMPLE {
                let var = |set: &[&Report], m: f64, n: usize| mean(set, |r| f(r).map(|z| (z - m) * (z - m))).0 / (n - 1) as f64;
                let se = (var(now, x, n1) + var(prev, y, n2)).sqrt();
                a.trends.push(Trend { label, prev: y, now: x, dec, lower_is_better: lower, unit, real: se > 0.0 && (x - y).abs() >= 1.64 * se });
            }
        };
        add("Mortes por partida", "", 1, true, &|r| Some(r.d as f64));
        add("Ouro contra a rota aos 15", "", 0, false, &|r| r.gold15().map(|g| g as f64));
        add("Farm por minuto", "", 1, false, &|r| lane(r, r.cs));
        add("Participação em abates", "%", 0, false, &|r| Some(r.kp * 100.0));
    }
    let lines = |m: Count<String>| {
        let mut v: Vec<ChampLine> = m.into_iter().map(|(champ, w)| ChampLine { champ, n: w.n, w: w.w }).collect();
        v.sort_by(|a, b| b.n.cmp(&a.n).then_with(|| a.champ.cmp(&b.champ)));
        v
    };
    a.champs = lines(ch);
    a.hard = lines(hard).into_iter().filter(|l| l.n >= 3 && l.w * 2 < l.n).collect();
    a.hard.sort_by_key(|l| 2 * l.w - l.n);
    a
}
