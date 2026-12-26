//! Leitura de um print que o próprio jogador tirou da seleção de campeões. Só recebe a
//! imagem colada na janela: não captura a tela nem olha o cliente.

use crate::lp::util::{cpus, par};
use image::{ImageDecoder, RgbImage};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

// Medidas da tela de seleção, em fração da largura do cliente.
const ALLY_X: f64 = 0.0664;
const FOE_X: f64 = 0.9614;
const ROW_Y: f64 = 0.1050;
const ROW_STEP: f64 = 0.0634;
const PORT_D: f64 = 0.0440;
const BAN_Y: f64 = 0.0350;
const BAN_STEP: f64 = 0.03125;
const BAN_A: f64 = 0.0236;
const BAN_F: f64 = 0.8507;
const BAN_D: f64 = 0.0205;

/// Integral guarda somas por canal para tirar a média de qualquer bloco na hora. As somas
/// dão a volta no limite do inteiro de propósito: a diferença entre elas segue exata.
struct Integral {
    w: usize,
    h: usize,
    s: Vec<[u32; 3]>,
}

impl Integral {
    fn new(im: &RgbImage) -> Self {
        let (w, h) = (im.width() as usize, im.height() as usize);
        let st = w + 1;
        let mut s = vec![[0u32; 3]; st * (h + 1)];
        for (y, row) in im.as_raw().chunks_exact(w * 3).enumerate() {
            let mut acc = [0u32; 3];
            for (x, p) in row.chunks_exact(3).enumerate() {
                for c in 0..3 {
                    acc[c] = acc[c].wrapping_add(p[c] as u32);
                    s[(y + 1) * st + x + 1][c] = s[y * st + x + 1][c].wrapping_add(acc[c]);
                }
            }
        }
        Integral { w, h, s }
    }
    fn mean(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> [f64; 3] {
        let st = self.w + 1;
        let (a, b, c, d) = (&self.s[y1 * st + x1], &self.s[y0 * st + x1], &self.s[y1 * st + x0], &self.s[y0 * st + x0]);
        let n = ((x1 - x0) * (y1 - y0)) as f64;
        std::array::from_fn(|i| a[i].wrapping_sub(b[i]).wrapping_sub(c[i]).wrapping_add(d[i]) as f64 / n)
    }

    /// desc descreve um quadrado de lado d centrado em (cx, cy): cor média de cada bloco,
    /// sem o brilho geral. Devolve false se sair da imagem ou for liso.
    fn desc(&self, out: &mut [f32], cs: &Cells, cx: f64, cy: f64, d: f64) -> bool {
        let half = d / cs.n as f64 / 2.0;
        let k = cs.v.len();
        let mut m = [0.0; 3];
        for (i, p) in cs.v.iter().enumerate() {
            let (x0, y0) = ((cx + p.0 * d - half) as i64, (cy + p.1 * d - half) as i64);
            let (mut x1, mut y1) = ((cx + p.0 * d + half + 0.5) as i64, (cy + p.1 * d + half + 0.5) as i64);
            x1 = x1.max(x0 + 1);
            y1 = y1.max(y0 + 1);
            if x0 < 0 || y0 < 0 || x1 > self.w as i64 || y1 > self.h as i64 {
                return false;
            }
            let v = self.mean(x0 as usize, y0 as usize, x1 as usize, y1 as usize);
            for c in 0..3 {
                out[c * k + i] = v[c] as f32;
                m[c] += v[c];
            }
        }
        let mut tot = 0.0;
        for c in 0..3 {
            let m = (m[c] / k as f64) as f32;
            for v in &mut out[c * k..(c + 1) * k] {
                *v -= m;
                tot += *v as f64 * *v as f64;
            }
        }
        if tot / ((3 * k) as f64) < 30.0 {
            return false;
        }
        let inv = (1.0 / tot.sqrt()) as f32;
        out[..3 * k].iter_mut().for_each(|v| *v *= inv);
        true
    }
}

/// Cells são os centros dos blocos, só dentro do círculo quando redondo.
struct Cells {
    n: usize,
    v: Vec<(f64, f64)>,
}
impl Cells {
    fn new(n: usize, round: bool) -> Self {
        let at = |i: usize| (i as f64 + 0.5) / n as f64 - 0.5;
        let v = (0..n * n).map(|k| (at(k % n), at(k / n))).filter(|(x, y)| !round || x.hypot(*y) < 0.45).collect();
        Cells { n, v }
    }
    fn buf(&self) -> Vec<f32> {
        vec![0.0; 3 * self.v.len()]
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0.0f32; 8];
    let (x, y) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = x.remainder().iter().zip(y.remainder()).map(|(p, q)| p * q).sum();
    for (p, q) in x.zip(y) {
        for i in 0..8 {
            s[i] += p[i] * q[i];
        }
    }
    s.iter().sum::<f32>() + rest
}

struct Tmpl {
    champ: String,
    fine: Vec<Vec<f32>>, // um por recorte
    square: Vec<Vec<f32>>,
    coarse: Vec<Vec<f32>>,
}

// o retrato é um recorte da arte centralizada: rosto no meio, zoom variável
const ZOOMS: [f64; 6] = [0.35, 0.39, 0.43, 0.47, 0.515, 0.56];
const CENTERS: [f64; 4] = [0.285, 0.305, 0.325, 0.345];

pub struct Vision {
    t: Vec<Tmpl>,
    fine: Cells,
    square: Cells,
    coarse: Cells,
}

fn decode(b: &[u8]) -> Option<RgbImage> {
    Some(image::load_from_memory(b).ok()?.into_rgb8())
}

#[derive(Clone, Default)]
struct Hit {
    champ: String,
    score: f32,
    second: f32,
    x: f64,
    y: f64,
}
impl Hit {
    fn ok(&self) -> bool {
        self.score >= 0.78 && self.score - self.second >= 0.06
    }
}

#[derive(Serialize, Clone, Copy, Default, Debug)]
struct Client {
    x: f64,
    y: f64,
    w: f64,
}

#[derive(Serialize, Clone, Default)]
pub struct PrintRes {
    client: Client,
    pub allies: Vec<String>, // de cima para baixo, "" quando vazio
    pub foes: Vec<String>,
    pub bans: Vec<String>,
    pub sure: bool, // as imagens bastam; senão o texto ao lado precisa confirmar
    #[serde(skip_serializing_if = "Vec::is_empty")]
    alt: Vec<PrintRes>, // outras posições possíveis da janela
    whole: bool, // o cliente foi achado dentro de um print maior
    #[serde(skip)]
    hits: Vec<Hit>,
}
impl PrintRes {
    /// weight mede o quanto uma posição da janela explica o print: retratos e banimentos.
    fn weight(&self) -> (f64, usize) {
        let v = self.hits.iter().enumerate().filter(|(i, h)| h.ok() || *i >= 10 && h.score >= 0.75 && h.score - h.second >= 0.08);
        v.fold((0.0, 0), |(s, n), (_, h)| (s + (h.score - h.second) as f64 + 0.3, n + 1))
    }
    fn seen(&self) -> usize {
        self.allies.iter().chain(&self.foes).filter(|c| !c.is_empty()).count()
    }
}

pub const NOT_FOUND: &str = "Não achei a seleção de campeões nesse print. Clique na janela do LoL, aperte Alt+PrtSc e cole aqui.";

impl Vision {
    /// new prepara as referências: art são as artes centralizadas (retratos) e icons os
    /// ícones quadrados (banimentos).
    pub fn new(art: &BTreeMap<String, Vec<u8>>, icons: &BTreeMap<String, Vec<u8>>) -> Self {
        let (fine, square, coarse) = Self::cells();
        let keys: Vec<&String> = art.keys().collect();
        let t = par(keys.len(), (cpus() / 2).max(1), |i| {
            crate::lp::os::quiet_thread();
            let k = keys[i];
            let mut t = Tmpl { champ: k.clone(), fine: vec![], square: vec![], coarse: vec![] };
            if let Some(im) = decode(&art[k]) {
                let g = Integral::new(&im);
                let (w, h) = (g.w as f64, g.h as f64);
                for (zi, z) in ZOOMS.iter().enumerate() {
                    for (ci, c) in CENTERS.iter().enumerate() {
                        let mut f = fine.buf();
                        if g.desc(&mut f, &fine, w / 2.0, h * c, h * z) {
                            t.fine.push(f);
                        }
                        let mut q = coarse.buf();
                        if zi % 2 == 1 && ci % 2 == 1 && g.desc(&mut q, &coarse, w / 2.0, h * c, h * z) {
                            t.coarse.push(q);
                        }
                    }
                }
            }
            if let Some(im) = icons.get(k).and_then(|b| decode(b)) {
                let g = Integral::new(&im);
                let s = g.w as f64;
                for z in [0.84, 0.92] {
                    let mut q = square.buf();
                    if g.desc(&mut q, &square, s / 2.0, s / 2.0, s * z) {
                        t.square.push(q);
                    }
                }
            }
            t
        });
        Vision { t, fine, square, coarse }
    }

    /// save guarda as referências prontas. Prepará-las custa mais de um segundo de
    /// processador; lê-las do disco, alguns milissegundos.
    pub fn save(&self, tag: &str) -> Vec<u8> {
        let mut o = Vec::with_capacity(8 << 20);
        let text = |o: &mut Vec<u8>, s: &str| {
            o.push(s.len() as u8);
            o.extend_from_slice(s.as_bytes());
        };
        text(&mut o, tag);
        o.extend((self.t.len() as u32).to_le_bytes());
        for t in &self.t {
            text(&mut o, &t.champ);
            for v in [&t.fine, &t.square, &t.coarse] {
                o.push(v.len() as u8);
                o.extend(v.iter().flatten().flat_map(|f| f.to_le_bytes()));
            }
        }
        o
    }
    /// is_from diz de que patch é um arquivo gravado, lendo só o começo dele.
    pub fn is_from(f: &std::path::Path, tag: &str) -> bool {
        use std::io::Read;
        let mut b = Vec::new();
        std::fs::File::open(f).is_ok_and(|f| f.take(1 + tag.len() as u64).read_to_end(&mut b).is_ok()) && b.split_first().is_some_and(|(n, t)| *n as usize == tag.len() && t == tag.as_bytes())
    }
    /// load devolve None quando o arquivo é de outro patch ou está estragado.
    pub fn load(mut b: &[u8], tag: &str) -> Option<Self> {
        fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            let (a, r) = b.split_at_checked(n)?;
            *b = r;
            Some(a)
        }
        fn text(b: &mut &[u8]) -> Option<String> {
            let n = take(b, 1)?[0] as usize;
            String::from_utf8(take(b, n)?.to_vec()).ok()
        }
        if text(&mut b)? != tag {
            return None;
        }
        let (fine, square, coarse) = Self::cells();
        let n = u32::from_le_bytes(take(&mut b, 4)?.try_into().ok()?) as usize;
        let mut t = Vec::with_capacity(n.min(1000));
        for _ in 0..n {
            let champ = text(&mut b)?;
            let mut read = |c: &Cells| -> Option<Vec<Vec<f32>>> {
                let k = take(&mut b, 1)?[0];
                (0..k).map(|_| Some(take(&mut b, 12 * c.v.len())?.chunks_exact(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect())).collect()
            };
            t.push(Tmpl { champ, fine: read(&fine)?, square: read(&square)?, coarse: read(&coarse)? });
        }
        b.is_empty().then_some(Vision { t, fine, square, coarse })
    }
    fn cells() -> (Cells, Cells, Cells) {
        (Cells::new(12, true), Cells::new(12, false), Cells::new(6, true))
    }

    /// slot procura o melhor campeão em volta de um ponto esperado.
    fn slot(&self, g: &Integral, cx: f64, cy: f64, d: f64, reach: f64, square: bool) -> Hit {
        let cs = if square { &self.square } else { &self.fine };
        let ks: &[f64] = if square { &[0.94, 1.04] } else { &[1.0] };
        let mut buf = cs.buf();
        let mut best = vec![0.0f32; self.t.len()];
        let mut bi = usize::MAX;
        let mut h = Hit::default();
        let mut attempt = |h: &mut Hit, bi: &mut usize, x: f64, y: f64| {
            for k in ks {
                if !g.desc(&mut buf, cs, x, y, d * k) {
                    continue;
                }
                for (i, t) in self.t.iter().enumerate() {
                    for r in if square { &t.square } else { &t.fine } {
                        let s = dot(&buf, r);
                        if s > best[i] {
                            best[i] = s;
                            if s > h.score {
                                *bi = i;
                                (h.score, h.x, h.y) = (s, x, y);
                            }
                        }
                    }
                }
            }
        };
        // primeiro uma varredura larga, depois o ajuste fino em volta do melhor ponto
        let step = (d * 0.1).max(1.0);
        let mut dy = -reach;
        while dy <= reach + 0.01 {
            let mut dx = -reach;
            while dx <= reach + 0.01 {
                attempt(&mut h, &mut bi, cx + dx, cy + dy);
                dx += step;
            }
            dy += step;
        }
        let (bx, by) = (h.x, h.y);
        if h.score > 0.6 {
            for (ox, oy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)] {
                attempt(&mut h, &mut bi, bx + ox * step / 2.0, by + oy * step / 2.0);
            }
        }
        if let Some(t) = self.t.get(bi) {
            h.champ = t.champ.clone();
        }
        h.second = best.iter().enumerate().filter(|(i, _)| *i != bi).fold(0.0, |m, (_, s)| m.max(*s));
        h
    }

    /// adjust acerta a janela pelo desvio médio dos retratos reconhecidos.
    fn adjust(&self, g: &Integral, mut c: Client) -> Client {
        let r = self.read(g, c);
        let (mut ax, mut fx, mut dy, mut na, mut nf) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, h) in r.hits[..10].iter().enumerate().filter(|(_, h)| h.ok()) {
            dy += h.y - (c.y + (ROW_Y + (i % 5) as f64 * ROW_STEP) * c.w);
            if i < 5 {
                ax += h.x - (c.x + ALLY_X * c.w);
                na += 1.0;
            } else {
                fx += h.x - (c.x + FOE_X * c.w);
                nf += 1.0;
            }
        }
        if na + nf == 0.0 {
            return c;
        }
        c.y += dy / (na + nf);
        if na >= 2.0 && nf >= 2.0 {
            let w = c.w + (fx / nf - ax / na) / (FOE_X - ALLY_X);
            c.x += ax / na - ALLY_X * (w - c.w);
            c.w = w;
        } else {
            c.x += (ax + fx) / (na + nf);
        }
        c
    }

    fn read(&self, g: &Integral, c: Client) -> PrintRes {
        let mut js: Vec<(f64, f64, f64, f64, bool)> = Vec::with_capacity(20);
        for x in [ALLY_X, FOE_X] {
            js.extend((0..5).map(|i| (c.x + x * c.w, c.y + (ROW_Y + i as f64 * ROW_STEP) * c.w, PORT_D * c.w, 0.009 * c.w, false)));
        }
        for x in [BAN_A, BAN_F] {
            js.extend((0..5).map(|i| (c.x + (x + i as f64 * BAN_STEP) * c.w, c.y + BAN_Y * c.w, BAN_D * c.w, 0.004 * c.w, true)));
        }
        let hits = par(js.len(), cpus(), |i| {
            let j = js[i];
            self.slot(g, j.0, j.1, j.2, j.3, j.4)
        });
        let mut r = PrintRes { client: c, ..Default::default() };
        let mut seen = HashSet::new();
        for (i, h) in hits.iter().enumerate() {
            let good = h.ok() || i >= 10 && h.score >= 0.72 && h.score - h.second >= 0.08;
            let k = if good && seen.insert(h.champ.clone()) { h.champ.clone() } else { String::new() };
            match i {
                0..5 => r.allies.push(k),
                5..10 => r.foes.push(k),
                _ if !k.is_empty() => r.bans.push(k),
                _ => {}
            }
        }
        r.hits = hits;
        r
    }

    /// locate acha a janela do cliente dentro de um print da tela inteira.
    fn locate(&self, g: &Integral, shrink: f64) -> Vec<Client> {
        let (gw, gh) = (g.w as f64, g.h as f64);
        // tamanhos que o cliente oferece, com e sem a escala do Windows
        let ws: Vec<f64> = [1024.0, 1280.0, 1600.0, 1920.0, 1152.0, 1408.0, 1440.0, 1536.0, 2000.0].into_iter().filter(|w| *w <= gw * 1.02).map(|w| w / shrink).collect();
        let outs = par(ws.len(), cpus(), |wi| {
            let w = ws[wi];
            let step = w * 0.008;
            let (nx, ny) = ((gw / step) as usize, (gh / step) as usize);
            let mut m = vec![0.0f32; nx * ny];
            let mut buf = self.coarse.buf();
            for y in 0..ny {
                for x in 0..nx {
                    if g.desc(&mut buf, &self.coarse, x as f64 * step, y as f64 * step, PORT_D * w) {
                        m[y * nx + x] = self.t.iter().flat_map(|t| &t.coarse).fold(0.0, |b, t| dot(&buf, t).max(b));
                    }
                }
            }
            let at = |x: f64, y: f64| {
                let (xi, yi) = ((x / step + 0.5) as i64, (y / step + 0.5) as i64);
                let mut b = 0.0f32;
                for j in yi - 1..=yi + 1 {
                    for i in xi - 1..=xi + 1 {
                        if i >= 0 && j >= 0 && i < nx as i64 && j < ny as i64 {
                            b = b.max(m[j as usize * nx + i as usize]);
                        }
                    }
                }
                (b as f64 - 0.72).max(0.0)
            };
            let mut all: Vec<(Client, f64)> = Vec::new();
            let mut y = -0.03 * w;
            while y + 0.5 * w <= gh + 0.06 * w {
                let mut x = -0.03 * w;
                while x + w <= gw + 0.03 * w {
                    let s: f64 = (0..5)
                        .map(|i| {
                            let yy = y + (ROW_Y + i as f64 * ROW_STEP) * w;
                            at(x + ALLY_X * w, yy) + at(x + FOE_X * w, yy)
                        })
                        .sum();
                    if s > 0.1 {
                        all.push((Client { x, y, w }, s));
                    }
                    x += step;
                }
                y += step;
            }
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut out: Vec<(Client, f64)> = Vec::new();
            for c in all {
                if out.iter().all(|o| (o.0.x - c.0.x).abs() > 3.0 * step || (o.0.y - c.0.y).abs() > 3.0 * step) {
                    out.push(c);
                    if out.len() == 5 {
                        break;
                    }
                }
            }
            out
        });
        let mut out: Vec<(Client, f64)> = outs.into_iter().flatten().collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (mut bs, mut bc, mut bn) = (0.0, Client::default(), 0);
        let mut tried: Vec<(Client, f64)> = Vec::new();
        for (c, _) in out.into_iter().take(24) {
            let (s, n) = self.read(g, c).weight();
            tried.push((c, s));
            if s > bs {
                (bs, bn, bc) = (s, n, c);
            }
            if bn >= 14 {
                break;
            }
        }
        if bn == 0 {
            return vec![];
        }
        // parte do retrato mais certo e testa em que linha, lado e tamanho ele se encaixa
        let r = self.read(g, bc);
        let mut a = Hit::default();
        for h in r.hits[..10].iter().filter(|h| h.ok()) {
            if h.score - h.second > a.score - a.second {
                a = h.clone();
            }
        }
        for &w in &ws {
            for col in [ALLY_X, FOE_X] {
                for row in 0..5 {
                    if bn >= 14 || a.champ.is_empty() {
                        break;
                    }
                    let c = Client { x: a.x - col * w, y: a.y - (ROW_Y + row as f64 * ROW_STEP) * w, w };
                    if c.x < -0.03 * w || c.y < -0.03 * w || c.x + w > gw + 0.03 * w || c.y + 0.5 * w > gh + 0.06 * w {
                        continue;
                    }
                    let (s, n) = self.read(g, c).weight();
                    tried.push((c, s));
                    if s > bs {
                        (bs, bn) = (s, n);
                    }
                }
            }
        }
        // as melhores posições diferentes entre si, da mais provável para a menos
        tried.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut res: Vec<Client> = Vec::new();
        for (c, s) in tried {
            if s > 0.0 && res.iter().all(|o| (o.x - c.x).abs() > 0.02 * o.w || (o.y - c.y).abs() > 0.02 * o.w || (o.w - c.w).abs() > 0.04 * o.w) {
                res.push(c);
                if res.len() == 5 {
                    break;
                }
            }
        }
        res
    }

    pub fn analyze(&self, b: &[u8]) -> Result<PrintRes, String> {
        let small = || "Essa imagem é pequena demais ou não é um print.".to_string();
        let rd = image::ImageReader::new(Cursor::new(b)).with_guessed_format().map_err(|_| small())?;
        let (w, h) = rd.into_decoder().map_err(|_| small())?.dimensions();
        if w < 600 || h < 300 || w as u64 * h as u64 > 40_000_000 {
            return Err(small());
        }
        let mut im = decode(b).ok_or("Não consegui abrir essa imagem.")?;
        let mut k = 1;
        while im.width() / k > 2100 {
            k += 1;
        }
        if k > 1 {
            im = shrink_by(&im, k);
        }
        let g = Integral::new(&im);
        drop(im);
        let f = k as f64;
        let scale = |c: Client| Client { x: c.x * f, y: c.y * f, w: c.w * f };
        let mut best = PrintRes::default();
        let a = g.w as f64 / g.h as f64;
        if a > 1.73 && a < 1.83 {
            best = self.read(&g, Client { x: 0.0, y: 0.0, w: g.w as f64 });
            best.sure = best.seen() > 0 && best.weight().1 >= 6;
        }
        if !best.sure {
            for c in self.locate(&g, f) {
                let mut r = self.read(&g, self.adjust(&g, c));
                // no começo da seleção, ou com skins, poucas imagens batem: a janela provável
                // segue adiante e só vale se os nomes escritos confirmarem
                (r.whole, r.sure) = (true, r.seen() > 0 && r.weight().1 >= 7);
                r.client = scale(r.client);
                if r.sure {
                    return Ok(r);
                }
                best.alt.push(r);
            }
        }
        if best.client.w == 0.0 {
            if best.alt.is_empty() {
                return Err(NOT_FOUND.into());
            }
            let mut r = best.alt.remove(0);
            r.alt = best.alt;
            return Ok(r);
        }
        best.client = scale(best.client);
        Ok(best)
    }
}

fn shrink_by(im: &RgbImage, k: u32) -> RgbImage {
    RgbImage::from_fn(im.width() / k, im.height() / k, |x, y| {
        let mut s = [0u32; 3];
        for j in 0..k {
            for i in 0..k {
                let p = im.get_pixel(x * k + i, y * k + j);
                (0..3).for_each(|c| s[c] += p[c] as u32);
            }
        }
        image::Rgb(s.map(|v| (v / (k * k)) as u8))
    })
}

/// smaller reduz uma imagem para a largura pedida, pela média de cada bloco.
pub fn smaller(b: &[u8], width: usize) -> Option<Vec<u8>> {
    let g = Integral::new(&decode(b)?);
    if g.w <= width {
        return Some(b.to_vec());
    }
    let h = g.h * width / g.w;
    let edge = |i: usize, from: usize, to: usize| (i * from / to, ((i + 1) * from / to).max(i * from / to + 1));
    let o = RgbImage::from_fn(width as u32, h as u32, |x, y| {
        let ((x0, x1), (y0, y1)) = (edge(x as usize, g.w, width), edge(y as usize, g.h, h));
        image::Rgb(g.mean(x0, y0, x1, y1).map(|v| (v + 0.5) as u8))
    });
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 84).encode_image(&o).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lp::statics::trait_rows;
    use std::path::PathBuf;

    #[test]
    fn miniatura() {
        let mut b = Vec::new();
        RgbImage::from_pixel(1280, 720, image::Rgb([200; 3])).write_to(&mut Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        let o = decode(&smaller(&b, 480).unwrap()).unwrap();
        assert!(o.dimensions() == (480, 270) && (196..=204).contains(&o.get_pixel(479, 269)[0]));
    }

    /// Com as artes reais em TG_LOL_ARTE, lê prints montados e conta os acertos.
    #[test]
    fn prints_montados() {
        let Some(dir) = std::env::var_os("TG_LOL_ARTE").map(PathBuf::from) else { return };
        let (mut art, mut ic) = (BTreeMap::new(), BTreeMap::new());
        for (k, r) in trait_rows() {
            if let Ok(b) = std::fs::read(dir.join("centered").join(format!("{}_0.jpg", r.alias))) {
                art.insert(k.clone(), b);
                ic.insert(k, std::fs::read(dir.join("icones").join(format!("{}.png", r.alias))).unwrap_or_default());
            }
        }
        let t = std::time::Instant::now();
        let v = Vision::new(&art, &ic);
        println!("preparo {:?}, {} campeões", t.elapsed(), v.t.len());
        let b = v.save("16.1");
        assert!(Vision::load(&b, "16.2").is_none() && Vision::load(&b[..b.len() - 1], "16.1").is_none());
        let v = Vision::load(&b, "16.1").expect("não leu o que gravou");
        #[derive(serde::Deserialize)]
        struct Want {
            allies: Vec<String>,
            foes: Vec<String>,
            bans: Vec<String>,
        }
        let (mut ok, mut tot, mut wrong, mut bans, mut btot, mut fails, mut worst) = (0, 0, 0, 0, 0, 0, 0.0f64);
        let mut fs: Vec<PathBuf> = std::fs::read_dir(dir.join("telas")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        fs.sort();
        for f in fs {
            let w: Want = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
            let t = std::time::Instant::now();
            let r = v.analyze(&std::fs::read(f.with_extension("png")).unwrap());
            worst = worst.max(t.elapsed().as_secs_f64());
            tot += 10;
            let Ok(r) = r else {
                fails += 1;
                continue;
            };
            for (a, b) in w.allies.iter().chain(&w.foes).zip(r.allies.iter().chain(&r.foes)) {
                ok += (a == b) as i32;
                if a != b && !b.is_empty() {
                    wrong += 1;
                    println!("{f:?} queria {a} leu {b}");
                }
            }
            btot += w.bans.len();
            bans += r.bans.iter().filter(|x| w.bans.contains(x)).count();
        }
        println!("retratos {ok}/{tot}, errados {wrong}, bans {bans}/{btot}, falhas {fails}, pior tempo {worst:.1} s");
        assert!(ok * 100 >= tot * 95 && wrong == 0, "reconhecimento piorou");
    }
}
