//! Aprende, nas partidas do elo, quanto cada fator do draft pesa de verdade, e mede o
//! acerto em partidas separadas que não entraram no aprendizado.

use crate::lp::agg::{Draft, WL};
use crate::lp::statics::{Champ, Static};
use crate::lp::stats::margin;
use crate::lp::util::Fixed;
use serde::Serialize;
use std::collections::HashMap;

struct Factor {
    label: &'static str,
    sign: f64,  // sentido esperado do efeito; o contrário é descartado
    guess: f64, // peso provisório enquanto não há partidas suficientes
}

pub const BASE: usize = 0;
pub const LANE: usize = 1;
pub const DUO: usize = 2;
pub const NO_MAGIC: usize = 3;
pub const NO_PHYS: usize = 4;
pub const NO_FRONT: usize = 5;
pub const NO_ENGAGE: usize = 6;
pub const PROTECT: usize = 7;
pub const EXPOSED: usize = 8;
pub const PEEL: usize = 9;
pub const SHRED: usize = 10;
pub const NF: usize = 11;
pub type Feats = [f64; NF];

const fn f(label: &'static str, sign: f64, guess: f64) -> Factor {
    Factor { label, sign, guess }
}
static FACTORS: [Factor; NF] = [
    f("Força do campeão no elo", 1.0, 1.0),
    f("Confronto direto na rota", 1.0, 0.7),
    f("Dupla de atirador e suporte", 1.0, 0.7),
    f("Time sem dano mágico", -1.0, -0.03),
    f("Time sem dano físico", -1.0, -0.03),
    f("Time sem linha de frente", -1.0, -0.03),
    f("Time sem início de luta", -1.0, -0.02),
    f("Hypercarry com suporte de proteção", 1.0, 0.03),
    f("Campeões imóveis contra 2 ou mais que mergulham", -1.0, -0.03),
    f("Proteção contra 2 ou mais que mergulham", 1.0, 0.03),
    f("Hypercarry contra 3 ou mais tanques", 1.0, 0.02),
];

pub fn logit(p: f64) -> f64 {
    (p / (1.0 - p)).ln()
}
fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

pub fn shrink(w: WL, center: f64, k: f64) -> f64 {
    (w.w as f64 + center * k) / (w.n as f64 + k)
}

pub fn count(cs: &[&Champ], t: &str) -> usize {
    cs.iter().filter(|c| c.has(t)).count()
}

/// comp_feats são os fatores de composição de um time contra o outro.
pub fn comp_feats(team: &[&Champ], foe: &[&Champ]) -> Feats {
    let mut f = [0.0; NF];
    // suportes de proteção não contam como fonte de dano
    let src: Vec<&&Champ> = team.iter().filter(|x| !(x.has("p") && !x.has("h") && !x.has("d"))).collect();
    let mut on = |i: usize, b: bool| f[i] = b as i32 as f64;
    let dive = count(foe, "d") >= 2;
    on(NO_MAGIC, src.iter().all(|x| x.dmg == "P"));
    on(NO_PHYS, src.iter().all(|x| x.dmg == "M"));
    on(NO_FRONT, count(team, "t") == 0);
    on(NO_ENGAGE, count(team, "e") == 0);
    on(PROTECT, count(team, "p") > 0 && count(team, "h") > 0);
    on(PEEL, dive && count(team, "p") > 0);
    on(SHRED, count(foe, "t") >= 3 && count(team, "h") > 0);
    if dive {
        f[EXPOSED] = count(team, "i") as f64;
    }
    f
}

#[derive(Default)]
struct Tables {
    base: HashMap<(usize, i16), WL>,     // rota, campeão
    mu: HashMap<(usize, i16, i16), WL>,  // rota, campeão, oponente
    duo: HashMap<(i16, i16), WL>,        // atirador, suporte
}

pub fn base_logit(w: WL) -> f64 {
    logit(shrink(w, 0.5, 150.0))
}

/// delta_logit é o quanto o resultado foge do esperado, puxado para zero em amostra pequena.
pub fn delta_logit(w: WL, expected: f64, k: f64) -> f64 {
    if w.n == 0 {
        return 0.0;
    }
    logit(shrink(w, sigmoid(expected), k)) - expected
}

impl Tables {
    fn new<'a>(ds: impl Iterator<Item = &'a Draft>) -> Self {
        let mut t = Tables::default();
        for d in ds {
            for s in 0..2 {
                let win = d.win == (s == 0);
                for r in 0..5 {
                    let c = d.c[s * 5 + r];
                    t.base.entry((r, c)).or_default().add(win);
                    t.mu.entry((r, c, d.c[(1 - s) * 5 + r])).or_default().add(win);
                }
                t.duo.entry((d.c[s * 5 + 3], d.c[s * 5 + 4])).or_default().add(win);
            }
        }
        t
    }
    fn feats(&self, d: &Draft, st: &Static) -> Feats {
        let mut f = [0.0; NF];
        let mut b = [0.0; 10];
        let mut teams: [Vec<&Champ>; 2] = Default::default();
        for s in 0..2 {
            let sg = if s == 1 { -1.0 } else { 1.0 };
            for r in 0..5 {
                let c = d.c[s * 5 + r];
                b[s * 5 + r] = base_logit(self.base.get(&(r, c)).copied().unwrap_or_default());
                f[BASE] += sg * b[s * 5 + r];
                teams[s].extend(st.id(c as i64));
            }
            let duo = self.duo.get(&(d.c[s * 5 + 3], d.c[s * 5 + 4])).copied().unwrap_or_default();
            f[DUO] += sg * delta_logit(duo, b[s * 5 + 3] + b[s * 5 + 4], 80.0);
        }
        for r in 0..5 {
            let mu = self.mu.get(&(r, d.c[r], d.c[5 + r])).copied().unwrap_or_default();
            f[LANE] += delta_logit(mu, b[r] - b[5 + r], 60.0);
        }
        let (x, y) = (comp_feats(&teams[0], &teams[1]), comp_feats(&teams[1], &teams[0]));
        for i in NO_MAGIC..NF {
            f[i] = x[i] - y[i];
        }
        f
    }
}

/// cross_feats calcula os fatores de cada partida sem usar o resultado dela mesma.
fn cross_feats(ds: &[Draft], st: &Static) -> Vec<Feats> {
    const K: usize = 5;
    let mut out = vec![[0.0; NF]; ds.len()];
    for k in 0..K {
        let t = Tables::new(ds.iter().enumerate().filter(|(i, _)| i % K != k).map(|(_, d)| d));
        for i in (k..ds.len()).step_by(K) {
            out[i] = t.feats(&ds[i], st);
        }
    }
    out
}

const N: usize = NF + 1;
type Mat = [[f64; N]; N];

/// fit_logit ajusta os pesos por Newton, com um freio que puxa para o palpite neutro.
fn fit_logit(x: &[Feats], ds: &[Draft]) -> (Feats, Feats, f64) {
    let (mut prior, mut prec) = ([0.0; N], [0.0; N]);
    for j in 0..NF {
        if j <= DUO {
            (prior[j], prec[j]) = (0.5, 1.0 / (0.6 * 0.6));
        } else {
            prec[j] = 1.0 / (0.12 * 0.12);
        }
    }
    prec[NF] = 1.0;
    let mut b = prior;
    let mut inv: Mat = [[0.0; N]; N];
    for _ in 0..12 {
        let mut g = [0.0; N];
        let mut h: Mat = [[0.0; N]; N];
        for j in 0..N {
            g[j] = -prec[j] * (b[j] - prior[j]);
            h[j][j] = prec[j];
        }
        for (xi, d) in x.iter().zip(ds) {
            let mut v = [1.0; N];
            v[..NF].copy_from_slice(xi);
            let z: f64 = b.iter().zip(&v).map(|(a, b)| a * b).sum();
            let p = sigmoid(z);
            let y = d.win as i32 as f64;
            for j in 0..N {
                g[j] += (y - p) * v[j];
                for k in 0..=j {
                    h[j][k] += p * (1.0 - p) * v[j] * v[k];
                }
            }
        }
        let half = h;
        for (j, row) in h.iter_mut().enumerate() {
            for (k, v) in row.iter_mut().enumerate().skip(j + 1) {
                *v = half[k][j];
            }
        }
        inv = invert(h);
        let mut step: f64 = 0.0;
        for j in 0..N {
            let d: f64 = (0..N).map(|k| inv[j][k] * g[k]).sum();
            b[j] += d;
            step = step.max(d.abs());
        }
        if step < 1e-6 {
            break;
        }
    }
    (std::array::from_fn(|j| b[j]), std::array::from_fn(|j| inv[j][j].sqrt()), b[NF])
}

fn invert(mut a: Mat) -> Mat {
    let mut r: Mat = std::array::from_fn(|i| std::array::from_fn(|j| (i == j) as i32 as f64));
    for c in 0..N {
        let p = (c..N).max_by(|i, j| a[*i][c].abs().total_cmp(&a[*j][c].abs())).unwrap_or(c);
        a.swap(c, p);
        r.swap(c, p);
        let d = a[c][c];
        for k in 0..N {
            a[c][k] /= d;
            r[c][k] /= d;
        }
        for i in 0..N {
            let f = a[i][c];
            if i != c && f != 0.0 {
                for k in 0..N {
                    a[i][k] -= f * a[c][k];
                    r[i][k] -= f * r[c][k];
                }
            }
        }
    }
    r
}

#[derive(Serialize, Clone, Debug)]
pub struct FactorInfo {
    label: &'static str,
    effect: f64, // pontos de chance de vitória; 0 nos três primeiros
    used: bool,
    conf: i32,
}

#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[serde(skip)]
    pub w: Feats,
    pub learned: bool, // passou no teste e está valendo
    games: usize,
    test_n: usize,
    acc: f64,    // acerto em todas as partidas de teste
    margin: f64, // margem do acerto
    top_n: i64,  // terço em que ele estava mais seguro
    top_acc: f64,
    factors: Vec<FactorInfo>,
}

pub const MIN_DRAFTS: usize = 1500;

pub fn guess_model(n: usize) -> Model {
    Model { w: std::array::from_fn(|i| FACTORS[i].guess), games: n, ..Default::default() }
}

/// clean zera o que não se provou: efeito fraco ou no sentido contrário do esperado.
fn clean(w: &Feats, se: &Feats) -> Feats {
    std::array::from_fn(|i| {
        let need = if i > DUO { 1.64 } else { 1.0 };
        if w[i] * FACTORS[i].sign <= 0.0 || w[i].abs() < need * se[i] {
            0.0
        } else if i <= DUO {
            w[i].min(1.2)
        } else {
            w[i]
        }
    })
}

pub fn train(mut ds: Vec<Draft>, st: &Static) -> Model {
    if ds.len() < MIN_DRAFTS {
        return guess_model(ds.len());
    }
    let mut r = Fixed(1);
    for i in (1..ds.len()).rev() {
        ds.swap(i, (r.next() % (i as u64 + 1)) as usize);
    }
    let (tr, te) = ds.split_at(ds.len() * 4 / 5);
    let (w0, se0, ic) = fit_logit(&cross_feats(tr, st), tr);
    let used = clean(&w0, &se0);
    let t = Tables::new(tr.iter());
    let blue = tr.iter().filter(|d| d.win).count() as f64 / tr.len() as f64;
    let (mut hit, mut ll, mut l0) = (0, 0.0, 0.0);
    let mut ps = Vec::with_capacity(te.len());
    for d in te {
        let f = t.feats(d, st);
        let p = sigmoid(ic + used.iter().zip(&f).map(|(a, b)| a * b).sum::<f64>());
        hit += ((p >= 0.5) == d.win) as i64;
        ll -= if d.win { p.ln() } else { (1.0 - p).ln() };
        l0 -= if d.win { blue.ln() } else { (1.0 - blue).ln() };
        ps.push((p, d.win));
    }
    let mut m = guess_model(ds.len());
    m.test_n = te.len();
    (m.acc, m.margin) = (hit as f64 / te.len() as f64, margin(WL::new(te.len() as i64, hit)));
    let mut abs: Vec<f64> = ps.iter().map(|(p, _)| (p - 0.5).abs()).collect();
    abs.sort_by(f64::total_cmp);
    let lim = abs[(2.0 / 3.0 * (abs.len() - 1) as f64) as usize];
    let mut top = WL::default();
    ps.iter().filter(|(p, _)| (p - 0.5).abs() >= lim).for_each(|(p, y)| top.add((*p >= 0.5) == *y));
    if top.n > 0 {
        (m.top_n, m.top_acc) = (top.n, top.rate());
    }
    // só passa a valer se prever melhor que não olhar o draft
    m.learned = ll < l0;
    let (w, se, _) = fit_logit(&cross_feats(&ds, st), &ds);
    let fin = clean(&w, &se);
    if m.learned {
        m.w = fin;
    } else {
        // testado e reprovado: composição deixa de pontuar
        m.w[NO_MAGIC..].fill(0.0);
    }
    for i in 0..NF {
        let z = w[i].abs() / se[i];
        m.factors.push(FactorInfo {
            label: FACTORS[i].label,
            effect: if i > DUO { w[i] * 25.0 } else { 0.0 },
            used: m.learned && fin[i] != 0.0,
            conf: (z >= 1.0) as i32 + (z >= 1.64) as i32 + (z >= 2.33) as i32,
        });
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lp::agg::ROLES;
    use crate::lp::statics::tests::numbered;

    fn unit(r: &mut Fixed) -> f64 {
        (r.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(r: &mut Fixed) -> f64 {
        (-2.0 * (1.0 - unit(r)).ln()).sqrt() * (std::f64::consts::TAU * unit(r)).cos()
    }

    /// simulate cria partidas em que se conhece a verdade: força de cada campeão e w dos fatores.
    fn simulate(s: &Static, n: usize, w: &Feats, spread: f64) -> Vec<Draft> {
        let mut r = Fixed(5);
        let pool: Vec<Vec<(&Champ, f64)>> = ROLES.iter().map(|l| s.list().into_iter().filter(|c| c.pos.starts_with(l)).map(|c| (c, normal(&mut r) * spread)).collect()).collect();
        (0..n)
            .map(|_| {
                let mut d = Draft::default();
                let mut tm: [Vec<&Champ>; 2] = Default::default();
                let mut z = 0.0;
                for k in 0..10 {
                    let p = &pool[k % 5];
                    let (c, v) = p[(r.next() % p.len() as u64) as usize];
                    d.c[k] = c.id as i16;
                    tm[k / 5].push(c);
                    z += v * (1.0 - 2.0 * (k / 5) as f64);
                }
                let (x, y) = (comp_feats(&tm[0], &tm[1]), comp_feats(&tm[1], &tm[0]));
                z += (0..NF).map(|j| w[j] * (x[j] - y[j])).sum::<f64>();
                d.win = unit(&mut r) < sigmoid(z);
                d
            })
            .collect()
    }

    #[test]
    fn acha_o_efeito_plantado() {
        let s = numbered();
        let mut w = [0.0; NF];
        (w[NO_FRONT], w[PROTECT]) = (-0.30, 0.20);
        let m = train(simulate(&s, 12000, &w, 0.12), &s);
        assert!(m.learned && m.acc > 0.53, "{m:?}");
        assert!((-0.40..=-0.08).contains(&m.w[NO_FRONT]), "{:?}", m.w);
    }

    #[test]
    fn nao_aprende_com_ruido() {
        let s = numbered();
        let m = train(simulate(&s, 6000, &[0.0; NF], 0.0), &s);
        assert!((0.47..=0.53).contains(&m.acc), "{}", m.acc);
    }

    /// Quantas vezes, sem efeito nenhum de composição, ele aceita um que não existe?
    #[test]
    fn inventa_pouco() {
        let s = numbered();
        let (mut bad, mut tot) = (0, 0);
        for k in 0..12 {
            let mut ds = simulate(&s, 4000 + k, &[0.0; NF], 0.12);
            let mut r = Fixed(100 + k as u64);
            ds.iter_mut().for_each(|d| d.win = unit(&mut r) < 0.5); // resultado novo, mesmos campeões
            let (w, se, _) = fit_logit(&cross_feats(&ds, &s), &ds);
            let c = clean(&w, &se);
            tot += NF - NO_MAGIC;
            bad += c[NO_MAGIC..].iter().filter(|x| **x != 0.0).count();
        }
        assert!(bad as f64 / tot as f64 <= 0.12, "{bad} de {tot}");
    }
}
