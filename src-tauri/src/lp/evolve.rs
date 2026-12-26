//! O que muda de uma partida para outra: PdL, meta, resumo e evolução por semana.

use crate::lp::report::*;
use crate::lp::riot::LeagueEntry;
use crate::lp::util::nz;
use chrono::{DateTime, Datelike, Days, Local, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};

/* ---------- histórico de PdL ---------- */

/// LP é o seu elo em um momento. V conta os PdL desde o Ferro IV, para medir subida e
/// queda mesmo quando muda de divisão.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Lp {
    pub t: i64,
    pub q: String,
    pub v: i64,
    pub w: i64,
    pub l: i64,
}

fn lp_value(tier: &str, rank: &str, lp: i64) -> i64 {
    match ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND"].iter().position(|t| *t == tier) {
        None => 2800 + lp, // Mestre para cima não tem divisão
        Some(i) => i as i64 * 400 + ["IV", "III", "II", "I"].iter().position(|r| *r == rank).unwrap_or(0) as i64 * 100 + lp,
    }
}

/// note_lp guarda o elo quando ele muda. Devolve se há o que salvar.
pub fn note_lp(lps: &mut Vec<Lp>, lg: &[LeagueEntry], now: i64) -> bool {
    let mut changed = false;
    for e in lg {
        let n = Lp { t: now, q: e.queue.clone(), v: lp_value(&e.tier, &e.rank, e.lp), w: e.wins, l: e.losses };
        if !lps.iter().rev().find(|x| x.q == e.queue).is_some_and(|x| (x.v, x.w, x.l) == (n.v, n.w, n.l)) {
            lps.push(n);
            changed = true;
        }
    }
    if lps.len() > 3000 {
        lps.drain(..lps.len() - 3000);
    }
    changed
}

/// lp_of diz quantos PdL a partida valeu. Só responde quando dá para ter certeza: uma
/// única partida entre as duas medições, com o mesmo resultado.
fn lp_of(lps: &[Lp], r: &Report) -> Option<i64> {
    let q = match r.queue {
        420 => "RANKED_SOLO_5x5",
        440 => "RANKED_FLEX_SR",
        _ => return None,
    };
    let end = r.when + r.dur * 1000;
    let v: Vec<&Lp> = lps.iter().filter(|c| c.q == q).collect();
    v.windows(2).map(|w| (w[0], w[1])).find(|(p, c)| p.t < end && c.t >= end - 60000 && c.w + c.l == p.w + p.l + 1 && (c.w > p.w) == r.win).map(|(p, c)| c.v - p.v)
}

/* ---------- meta ---------- */

/// Goal é um erro para eliminar, uma partida de cada vez.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub since: i64,
    #[serde(deserialize_with = "nz")]
    pub done: Vec<String>, // cumpridas ou trocadas há pouco, para variar
    pub won: String,    // a última meta cumprida 3 vezes seguidas
    pub won_at: String, // e a partida em que isso aconteceu
}

const GOALS: [(&str, &str); 9] = [
    ("alone", "Não morrer longe do time no lado inimigo depois dos 14 minutos"),
    ("bounty", "Não entregar recompensa de 300 ou mais de ouro"),
    ("cs", "Chegar aos 10 minutos com menos de 15 de farm atrás do oponente"),
    ("csdrop", "Manter o ritmo de farm depois dos 15 minutos"),
    ("early", "Morrer no máximo 2 vezes antes dos 14 minutos"),
    ("gank", "Não morrer na rota para 2 ou mais inimigos"),
    ("kp", "Participar de 40% ou mais dos abates do time"),
    ("objective", "Estar vivo quando o inimigo for pegar dragão, Arauto ou Barão"),
    ("vision", "Terminar com pelo menos 70% da visão do seu oponente"),
];
fn goal_text(id: &str) -> &'static str {
    GOALS.iter().find(|g| g.0 == id).map(|g| g.1).unwrap_or("")
}

const GOAL_STREAK: usize = 3;

/// goal_run lê as partidas desde que a meta começou, da mais nova para a mais velha.
fn goal_run(g: &Goal, rs: &[&Report]) -> Vec<bool> {
    rs.iter().filter(|r| r.when >= g.since && applies(&g.id, r)).map(|r| !r.has(&g.id)).collect()
}
fn streak(hit: &[bool]) -> usize {
    hit.iter().take_while(|x| **x).count()
}

/// pick_goal escolhe o erro mais frequente nas suas últimas partidas, com mais peso para
/// os que comprovadamente aparecem nas derrotas.
fn pick_goal(rs: &[&Report], avoid: &[String]) -> String {
    let rs = &rs[..rs.len().min(25)];
    let an = analyze(rs);
    let (mut best, mut bs) = ("", 0.0);
    for (f, _) in GOALS {
        let v: Vec<&&Report> = rs.iter().filter(|r| applies(f, r)).collect();
        let k = v.iter().filter(|r| r.has(f)).count();
        if v.len() < MIN_SAMPLE || k < 2 || avoid.iter().any(|a| a == f) {
            continue;
        }
        let cost = an.patterns.iter().find(|p| p.id == f).map(|p| (p.wo_wr - p.with_wr).max(0.0)).unwrap_or(0.0);
        let s = k as f64 / v.len() as f64 * (0.15 + cost);
        if s > bs {
            (best, bs) = (f, s);
        }
    }
    best.into()
}

impl Goal {
    /// check escolhe a primeira meta e passa para a próxima quando a atual é cumprida 3
    /// vezes seguidas. Devolve se há o que salvar.
    pub fn check(&mut self, rs: &[&Report], now: i64) -> bool {
        if !goal_text(&self.id).is_empty() {
            if streak(&goal_run(self, rs)) < GOAL_STREAK {
                return false;
            }
            self.won = self.id.clone();
            if let Some(r) = rs.iter().find(|r| applies(&self.id, r)) {
                self.won_at = r.id.clone();
            }
        }
        self.next(rs, now)
    }
    pub fn next(&mut self, rs: &[&Report], now: i64) -> bool {
        let old = std::mem::take(&mut self.id);
        if !old.is_empty() {
            self.done.push(old.clone());
            if self.done.len() > 3 {
                self.done.drain(..self.done.len() - 3);
            }
        }
        self.id = pick_goal(rs, &self.done);
        self.since = now;
        !old.is_empty() || !self.id.is_empty()
    }
    /// swap troca a meta a pedido. Sem outro erro frequente, volta aos já vistos.
    pub fn swap(&mut self, rs: &[&Report], now: i64) {
        self.next(rs, now);
        if self.id.is_empty() {
            self.done.clear();
            self.next(rs, now);
        }
    }
    pub fn view(&self, rs: &[&Report], at: &str) -> Option<GoalView> {
        let text = goal_text(&self.id);
        if text.is_empty() {
            return None;
        }
        let run = goal_run(self, rs);
        let here = match rs.iter().find(|r| r.id == at && r.when >= self.since && applies(&self.id, r)) {
            Some(r) if r.has(&self.id) => "no",
            Some(_) => "ok",
            None => "",
        };
        Some(GoalView { id: self.id.clone(), text, tip: flag_text(&self.id).unwrap_or_default().1, streak: streak(&run), hits: run.iter().filter(|x| **x).count(), of: run.len(), here })
    }
}

/* ---------- resumo da partida ---------- */

#[derive(Serialize, Debug)]
struct Fault {
    id: String,
    title: &'static str,
    why: String,
    tip: &'static str,
}
#[derive(Serialize, Debug)]
pub struct GoalView {
    id: String,
    text: &'static str,
    tip: &'static str,
    streak: usize,
    hits: usize,
    of: usize,
    here: &'static str, // nesta partida: ok, no ou vazio (não se aplicava)
}
#[derive(Serialize, Debug)]
pub struct Summary {
    id: String,
    lp: Option<i64>,
    moments: Vec<String>,
    faults: Vec<Fault>,
    good: Vec<String>,
    goal: Option<GoalView>,
    won: &'static str, // meta que esta partida completou
}

fn clock(s: i64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}
fn dec1(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}
fn thousands(v: i64) -> String {
    if v >= 1000 {
        format!("{}.{:03}", v / 1000, v % 1000)
    } else {
        v.to_string()
    }
}
fn gold(v: i64) -> String {
    match v {
        100.. => thousands(v) + " à frente",
        ..=-100 => thousands(-v) + " atrás",
        _ => "empatado".into(),
    }
}
fn round(v: f64) -> i64 {
    v.round() as i64
}

/// moments acha os trechos de até 5 minutos em que mais mudou a diferença de ouro contra
/// o oponente de rota.
fn moments(r: &Report, opp: &str) -> Vec<String> {
    let g = &r.gold_diff;
    const SPAN: usize = 5;
    let (mut lo, mut hi) = ((0, 0), (0, 0));
    for i in SPAN..g.len() {
        let d = g[i] - g[i - SPAN];
        if d < lo.0 {
            lo = (d, i);
        } else if d > hi.0 {
            hi = (d, i);
        }
    }
    let text = |i: usize, deaths: bool| {
        let a = i - SPAN;
        let n = r.deaths.iter().filter(|d| d.t >= a as i64 * 60 && d.t < i as i64 * 60).count();
        let end = match n {
            1 if deaths => ", com 1 morte sua no trecho".into(),
            2.. if deaths => format!(", com {n} mortes suas no trecho"),
            _ => String::new(),
        };
        format!("Entre {a} e {i} minutos você foi de {} para {}{end}.", gold(g[a]), gold(g[i]))
    };
    let mut out = Vec::new();
    if lo.0 <= -600 {
        out.push(text(lo.1, true));
    }
    if hi.0 >= 600 {
        out.push(text(hi.1, false));
    }
    if let (true, Some(v)) = (out.is_empty(), r.gold15()) {
        out.push(if v.abs() < 500 {
            format!("Rota equilibrada contra {opp}: {} em ouro aos 15 minutos, sem nenhuma virada grande.", gold(v))
        } else {
            format!("Aos 15 minutos você estava {} em ouro. A diferença veio aos poucos, sem um lance que mudou tudo.", gold(v))
        });
    }
    out
}

fn fault_why(f: &str, r: &Report) -> String {
    match f {
        "early" | "gank" | "alone" | "objective" | "bounty" => {
            let at: Vec<String> = r.deaths.iter().filter(|d| d.why.iter().any(|w| w == f) || f == "early" && d.t < 14 * 60).map(|d| clock(d.t)).collect();
            if at.is_empty() {
                String::new()
            } else {
                format!("Aos {}", at.join(", "))
            }
        }
        "lead" => r.gold15().map(|g| format!("Aos 15 minutos você estava {} em ouro", gold(g))).unwrap_or_default(),
        "cs" => format!("Você tinha {} de farm aos 10 minutos, {} a menos que ele", r.cs10, -r.csd10),
        "csdrop" => format!("De {} por minuto até os 15 para {} depois", dec1(r.cs15 as f64 / 15.0), dec1((r.cs - r.cs15) as f64 / (r.mins() - 15.0))),
        "vision" => format!("{} de visão contra {} dele", r.vision, r.opp_vis),
        "kp" => format!("{}% dos abates do time", round(r.kp * 100.0)),
        _ => String::new(),
    }
}

/// strengths compara a partida com a sua própria média na mesma rota.
fn strengths(r: &Report, rs: &[&Report]) -> Vec<String> {
    let prev: Vec<&&Report> = rs.iter().filter(|x| x.when < r.when && x.role == r.role).take(20).collect();
    let mut out = Vec::new();
    if prev.len() >= MIN_SAMPLE {
        let avg = |f: &dyn Fn(&Report) -> f64| prev.iter().map(|x| f(x)).sum::<f64>() / prev.len() as f64;
        let csm = |x: &Report| x.cs as f64 / x.mins();
        let (d, cs, kp) = (avg(&|x| x.d as f64), avg(&csm), avg(&|x| x.kp));
        if r.d as f64 <= d - 2.0 {
            let t = match r.d {
                0 => "Não morreu nenhuma vez".into(),
                1 => "Morreu 1 vez só".into(),
                n => format!("Morreu {n} vezes"),
            };
            out.push(format!("{t}; sua média é {}.", dec1(d)));
        }
        if r.role != "S" && csm(r) >= cs + 0.7 {
            out.push(format!("Farm de {} por minuto; sua média é {}.", dec1(csm(r)), dec1(cs)));
        }
        if r.kp >= kp + 0.12 {
            out.push(format!("Participou de {}% dos abates; sua média é {}%.", round(r.kp * 100.0), round(kp * 100.0)));
        }
    }
    if let Some(g) = r.gold15().filter(|g| *g >= 500) {
        out.push(format!("Saiu da rota {} em ouro.", gold(g)));
    }
    out.truncate(2);
    out
}

/// summary monta o resumo de uma partida.
pub fn summary(r: &Report, rs: &[&Report], g: &Goal, lps: &[Lp], opp: &str) -> Summary {
    // primeiro a meta, depois os erros que mais custam a você, depois os outros
    let order: Vec<String> = analyze(rs).patterns.into_iter().map(|p| p.id).collect();
    let rest = ["lead", "objective", "early", "gank", "alone", "bounty", "cs", "csdrop", "kp", "vision"];
    let rank = |f: &str| {
        if f == g.id {
            return -1;
        }
        order.iter().position(|x| x == f).map(|i| i as i32).unwrap_or_else(|| 50 + rest.iter().position(|x| *x == f).map_or(-1, |i| i as i32))
    };
    let mut fl = r.flags.clone();
    fl.sort_by_key(|f| rank(f));
    let faults = fl.into_iter().filter_map(|f| flag_text(&f).map(|(title, tip)| Fault { why: fault_why(&f, r), id: f, title, tip })).take(3).collect();
    Summary { id: r.id.clone(), lp: lp_of(lps, r), moments: moments(r, opp), faults, good: strengths(r, rs), goal: g.view(rs, &r.id), won: if g.won_at == r.id { goal_text(&g.won) } else { "" } }
}

/* ---------- evolução por semana ---------- */

/// Week resume as partidas de uma semana, de segunda a domingo. Sem dado, o campo é nulo.
#[derive(Serialize, Default, Debug)]
pub struct Week {
    start: i64,
    n: usize,
    w: usize,
    deaths: Option<f64>,
    csm: Option<f64>,
    gold15: Option<f64>,
    kp: Option<f64>,
    err: Option<f64>,
}

/// monday é a meia-noite da segunda-feira daquela semana, no horário do computador.
fn monday(t: DateTime<Local>) -> DateTime<Local> {
    let d = t.date_naive() - Days::new(t.weekday().num_days_from_monday() as u64);
    midnight(d)
}
fn midnight(d: chrono::NaiveDate) -> DateTime<Local> {
    // em troca de horário de verão, a meia-noite pode não existir: vale a hora seguinte
    let n = d.and_time(NaiveTime::MIN);
    Local.from_local_datetime(&n).earliest().or_else(|| Local.from_local_datetime(&(n + chrono::Duration::hours(1))).earliest()).unwrap_or_else(|| Local.from_utc_datetime(&n))
}
fn plus_week(t: DateTime<Local>) -> DateTime<Local> {
    midnight(t.date_naive() + Days::new(7))
}

const MAX_WEEKS: u64 = 12;

pub fn weeks(rs: &[&Report], now: DateTime<Local>) -> Vec<Week> {
    let Some(oldest) = rs.last().and_then(|r| Local.timestamp_millis_opt(r.when).single()) else { return vec![] };
    let mut s = midnight(monday(now).date_naive() - Days::new(7 * (MAX_WEEKS - 1))).max(monday(oldest));
    let mut out = Vec::new();
    while s <= now {
        let end = plus_week(s);
        let v: Vec<&&Report> = rs.iter().filter(|r| r.when >= s.timestamp_millis() && r.when < end.timestamp_millis()).collect();
        let avg = |f: &dyn Fn(&Report) -> Option<f64>| {
            let x: Vec<f64> = v.iter().filter_map(|r| f(r)).collect();
            (!x.is_empty()).then(|| x.iter().sum::<f64>() / x.len() as f64)
        };
        out.push(Week {
            start: s.timestamp_millis(),
            n: v.len(),
            w: v.iter().filter(|r| r.win).count(),
            deaths: avg(&|r| Some(r.d as f64)),
            csm: avg(&|r| (r.role != "S").then(|| r.cs as f64 / r.mins())),
            gold15: avg(&|r| r.gold15().map(|g| g as f64)),
            kp: avg(&|r| Some(r.kp * 100.0)),
            err: avg(&|r| r.has_tl.then_some(r.flags.len() as f64)),
        });
        s = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(id: &str, when: i64, win: bool, flags: &[&str]) -> Report {
        Report {
            id: id.into(),
            when,
            dur: 1800,
            queue: 420,
            role: "T".into(),
            champ: "gangplank".into(),
            opp: "aatrox".into(),
            win,
            d: 5,
            cs: 210,
            kp: 0.5,
            has_tl: true,
            flags: flags.iter().map(|f| f.to_string()).collect(),
            gold_diff: vec![0; 30],
            ..Default::default()
        }
    }
    fn newest(v: &[Report]) -> Vec<&Report> {
        let mut o: Vec<&Report> = v.iter().collect();
        o.sort_by_key(|r| -r.when);
        o
    }

    #[test]
    fn pdl_da_partida() {
        let r = rep("a", 1_000_000, true, &[]);
        let end = r.when + 1_800_000;
        let lp = |t, v, w, l| Lp { t, q: "RANKED_SOLO_5x5".into(), v, w, l };
        let before = lp(r.when - 5000, lp_value("EMERALD", "I", 90), 10, 10);
        let v = lp_value("DIAMOND", "IV", 12);
        let flex = Lp { t: 1, q: "RANKED_FLEX_SR".into(), v: 5, w: 1, l: 1 };
        assert_eq!(lp_of(&[before.clone(), flex, lp(end + 60000, v, 11, 10)], &r), Some(22));
        assert_eq!(lp_of(&[before.clone(), lp(end + 60000, v, 12, 10)], &r), None, "duas partidas entre as medições");
        assert_eq!(lp_of(&[before, lp(end + 60000, v, 10, 11)], &r), None, "o resultado não bate");
        assert!(lp_value("MASTER", "I", 30) == 2830 && lp_value("DIAMOND", "I", 99) == 2799);
    }

    #[test]
    fn meta() {
        let mut all: Vec<Report> = (0..12)
            .map(|i| {
                let mut f = if i % 3 == 0 { vec![] } else { vec!["gank"] };
                if i % 4 == 0 {
                    f.push("vision");
                }
                rep(&format!("p{i}"), i * 10_000_000, i % 3 == 0, &f)
            })
            .collect();
        let now = 130_000_000;
        let mut g = Goal::default();
        assert!(g.check(&newest(&all), now) && g.id == "gank", "{g:?}");
        let mut add = |g: &mut Goal, id: &str, k: i64, f: &[&str]| {
            all.push(rep(id, now + k * 10_000_000, true, f));
            g.check(&newest(&all), now + k * 10_000_000 + 1);
            all.clone()
        };
        add(&mut g, "m1", 1, &[]);
        add(&mut g, "m2", 2, &[]);
        let v = add(&mut g, "m3", 3, &["gank"]); // quebra a sequência
        let x = g.view(&newest(&v), "m3").unwrap();
        assert!(x.streak == 0 && x.hits == 2 && x.of == 3 && x.here == "no", "{x:?}");
        add(&mut g, "m4", 4, &[]);
        add(&mut g, "m5", 5, &[]);
        let v = add(&mut g, "m6", 6, &[]);
        assert!(g.won == "gank" && g.won_at == "m6" && g.id != "gank" && g.done.contains(&"gank".to_string()), "{g:?}");
        let rs = newest(&v);
        assert!(!summary(rs[0], &rs, &g, &[], "Aatrox").won.is_empty());
    }

    #[test]
    fn momentos() {
        let mut r = rep("a", 1, false, &[]);
        for (i, g) in r.gold_diff.iter_mut().enumerate() {
            *g = if i >= 20 { -900 } else if i >= 12 { 1200 } else { 0 };
        }
        r.deaths = [18 * 60 + 5, 19 * 60].map(|t| Death { t, ..Default::default() }).to_vec();
        let m = moments(&r, "Aatrox");
        assert!(m.len() == 2 && m[0].contains("de 1.200 à frente para 900 atrás, com 2 mortes suas"), "{m:?}");
        let m = moments(&rep("b", 1, true, &[]), "Aatrox");
        assert!(m.len() == 1 && m[0].contains("Rota equilibrada"), "{m:?}");
        let mut slow = rep("c", 1, true, &[]);
        slow.gold_diff = (0..30).map(|i| i * 45).collect();
        let m = moments(&slow, "Aatrox");
        assert!(m.len() == 1 && m[0].contains("675 à frente"), "{m:?}");
        assert!(moments(&Report::default(), "x").is_empty());
    }

    #[test]
    fn semanas() {
        let at = |d, h| Local.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap();
        assert!(monday(at(22, 9)).day() == 21 && monday(at(20, 23)).day() == 14);
        let now = at(22, 9); // terça
        let v: Vec<Report> = (0..40).map(|i| rep("x", now.timestamp_millis() - i * 36 * 3_600_000, i % 2 == 0, &[])).collect();
        let rs: Vec<&Report> = v.iter().collect();
        let w = weeks(&rs, now);
        assert!(w.iter().map(|x| x.n).sum::<usize>() == 40 && w.len() == 10, "{w:?}");
        assert!(w.iter().filter(|x| x.n > 0).all(|x| x.deaths == Some(5.0) && x.csm == Some(7.0)));
        assert!(weeks(&[], now).is_empty());
    }
}
