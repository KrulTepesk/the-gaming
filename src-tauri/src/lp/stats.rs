//! Margem de erro, confiança e comparação das suas medidas com as do elo.

use crate::lp::agg::{Agg, ROLES, WL};
use crate::lp::report::Report;
use crate::lp::riot::Participant;
use serde::Serialize;

/// margin é a margem de erro (95%, intervalo de Wilson) de uma taxa de vitória.
pub fn margin(w: WL) -> f64 {
    if w.n == 0 {
        return 1.0;
    }
    let z = 1.96;
    let (n, p) = (w.n as f64, w.rate());
    z / (1.0 + z * z / n) * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt()
}

/// conf_level resume a amostra: 3 alta, 2 média, 1 baixa, 0 muito baixa.
pub fn conf_level(w: WL) -> i32 {
    match margin(w) {
        m if m <= 0.04 => 3,
        m if m <= 0.08 => 2,
        m if m <= 0.16 => 1,
        _ => 0,
    }
}

/// Bench é uma medida comparável com o elo sem depender da linha do tempo.
pub struct Bench {
    pub id: &'static str,
    label: &'static str,
    width: f64,
    lower: bool, // menor é melhor
    dec: i32,
    no_sup: bool,
    pub of: fn(&Participant, i64) -> Option<f64>,
    mine: fn(&Report) -> Option<f64>,
}
impl Bench {
    pub fn fits(&self, role: &str) -> bool {
        !self.no_sup || role != "S"
    }
    pub fn bucket(&self, v: f64) -> i64 {
        (v / self.width + 1e-9).floor() as i64
    }
}

fn mins(d: i64) -> f64 {
    d as f64 / 60.0
}

pub static BENCHES: [Bench; 4] = [
    Bench {
        id: "cs10",
        label: "Farm aos 10 minutos",
        width: 10.0,
        lower: false,
        dec: 0,
        no_sup: true,
        of: |p, _| Some(p.ch.lane10 + p.ch.jg10).filter(|v| *v > 5.0),
        mine: |r| (r.has_tl && r.cs10 > 0).then_some(r.cs10 as f64),
    },
    Bench { id: "csm", label: "Farm por minuto", width: 0.5, lower: false, dec: 1, no_sup: true, of: |p, d| Some(p.cs() as f64 / mins(d)), mine: |r| Some(r.cs as f64 / mins(r.dur)) },
    Bench {
        id: "dpm",
        label: "Mortes a cada 10 minutos",
        width: 0.5,
        lower: true,
        dec: 1,
        no_sup: false,
        of: |p, d| Some(p.d as f64 / (d as f64 / 600.0)),
        mine: |r| Some(r.d as f64 / (r.dur as f64 / 600.0)),
    },
    Bench { id: "vpm", label: "Visão por minuto", width: 0.25, lower: false, dec: 2, no_sup: false, of: |p, d| Some(p.vision as f64 / mins(d)), mine: |r| Some(r.vision as f64 / mins(r.dur)) },
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchTip {
    role: &'static str,
    label: &'static str,
    dec: i32,
    mine: f64,
    my_n: i64, // suas partidas na média
    wr: f64,   // vitória no elo de quem joga como você
    n: i64,
    goal_lo: f64,
    goal_hi: f64,
    goal_wr: f64,
    goal_n: i64,
    conf: i32,
}

/// bench_tips mostra quanto o elo vence na sua faixa e na faixa logo acima.
pub fn bench_tips(ag: &Agg, rs: &[&Report]) -> Vec<BenchTip> {
    let mut out = Vec::new();
    for role in ROLES {
        for b in BENCHES.iter().filter(|b| b.fits(role)) {
            let v: Vec<f64> = rs.iter().filter(|r| r.role == role).filter_map(|r| (b.mine)(r)).take(30).collect();
            if v.len() < 5 {
                continue;
            }
            let m = v.iter().sum::<f64>() / v.len() as f64;
            let get = |i: i64| {
                let k = format!("{role}|{}|{i}", b.id);
                ag.wl(|p| p.bench.get(&k))
            };
            let i = b.bucket(m);
            let g = if b.lower { i - 1 } else { i + 1 };
            let (a, c) = (get(i), get(g));
            if g < 0 || a.n < 100 || c.n < 100 {
                continue;
            }
            let (wa, wc) = (a.rate(), c.rate());
            if wc - wa < 0.015 {
                continue;
            }
            let z = (wc - wa) / (wa * (1.0 - wa) / a.n as f64 + wc * (1.0 - wc) / c.n as f64).sqrt();
            let conf = match z {
                z if z >= 2.33 => 3,
                z if z >= 1.64 => 2,
                z if z >= 1.28 => 1,
                _ => continue,
            };
            out.push(BenchTip {
                role,
                label: b.label,
                dec: b.dec,
                mine: m,
                my_n: v.len() as i64,
                wr: wa,
                n: a.n,
                goal_lo: g as f64 * b.width,
                goal_hi: (g + 1) as f64 * b.width,
                goal_wr: wc,
                goal_n: c.n,
                conf,
            });
        }
    }
    out.sort_by(|x, y| (y.goal_wr - y.wr).total_cmp(&(x.goal_wr - x.wr)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confianca() {
        for (n, w, c) in [(10, 9, 0), (60, 30, 1), (200, 100, 2), (1000, 520, 3)] {
            assert_eq!(conf_level(WL::new(n, w)), c, "{n} {w}");
        }
    }
}
