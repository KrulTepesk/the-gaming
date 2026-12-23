//! O som dos videos em numeros: acha os momentos mais barulhentos e a abertura dos episodios.
use crate::player;
use std::path::Path;
use std::process::{Command, Stdio};

/// Som em mono, 8000 amostras por segundo, de -1 a 1.
pub fn pcm(mpv: &Path, tmp: &Path, path: &str, de: f64, dura: Option<f64>) -> Option<Vec<f32>> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::fs::create_dir_all(tmp).ok()?;
    let t = tmp.join(format!("som-{}-{}.wav", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let mut c = Command::new(mpv);
    c.args(["--no-config", "--no-terminal", "--load-scripts=no", "--ytdl=no", "--no-video", "--no-sub", "--of=wav", "--oac=pcm_s16le", "--audio-samplerate=8000", "--audio-channels=mono"]);
    if de > 0.0 {
        c.arg(format!("--start={de:.2}"));
    }
    if let Some(a) = dura {
        c.arg(format!("--length={a:.2}"));
    }
    c.arg(format!("--o={}", t.display())).arg("--").arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    player::discreto(&mut c);
    let mut f = c.spawn().ok()?;
    crate::sys::tie(&f);
    // o mpv pode nao fechar sozinho dentro do app: quando o arquivo para de crescer, acabou
    let (mut antes, mut parado) = (0, 0);
    for _ in 0..3000 {
        if matches!(f.try_wait(), Ok(Some(_)) | Err(_)) {
            break;
        }
        let n = std::fs::metadata(&t).map(|m| m.len()).unwrap_or(0);
        parado = if n == antes && n > 1000 { parado + 1 } else { 0 };
        antes = n;
        if parado > 40 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = f.kill();
    let _ = f.wait();
    let b = std::fs::read(&t).ok();
    let _ = std::fs::remove_file(&t);
    le_wav(&b?)
}

fn le_wav(b: &[u8]) -> Option<Vec<f32>> {
    let i = b.windows(4).take(4096).position(|w| w == b"data")? + 8;
    Some(b.get(i..)?.chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.0).collect())
}

/// Ate 5 pontos em que o som sobe bem acima do resto: (segundo, forca de 0 a 1), em ordem de tempo.
pub fn momentos(s: &[f32]) -> Vec<(f64, f64)> {
    const P: usize = 2000; // um quarto de segundo
    let e: Vec<f64> = s.chunks(P).map(|c| (c.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / c.len() as f64).sqrt()).collect();
    if e.len() < 12 {
        return vec![];
    }
    // media de 1,5 s, para um clique isolado nao contar
    let m: Vec<f64> = (0..e.len()).map(|i| { let (a, b) = (i.saturating_sub(3), (i + 3).min(e.len())); e[a..b].iter().sum::<f64>() / (b - a) as f64 }).collect();
    let med = m.iter().sum::<f64>() / m.len() as f64;
    let dp = (m.iter().map(|x| (x - med).powi(2)).sum::<f64>() / m.len() as f64).sqrt();
    if med < 0.0005 || dp < med * 0.08 {
        return vec![]; // sem som, ou tudo na mesma altura
    }
    let mut c: Vec<usize> = (0..m.len()).filter(|&i| m[i] > med + dp).collect();
    c.sort_by(|a, b| m[*b].total_cmp(&m[*a]));
    let mut v: Vec<usize> = vec![];
    for i in c {
        if v.iter().all(|x| x.abs_diff(i) >= 16) {
            v.push(i);
        }
        if v.len() == 5 {
            break;
        }
    }
    let max = v.iter().map(|&i| m[i]).fold(0.0, f64::max);
    v.sort();
    v.into_iter().map(|i| (i as f64 * 0.25, m[i] / max)).collect()
}

#[cfg(test)]
#[test]
fn acha_o_barulho() {
    let s: Vec<f32> = (0..8000 * 60).map(|i| { let t = i as f32 / 8000.0; let v = if (20.0..22.0).contains(&t) { 0.8 } else if (41.0..43.0).contains(&t) { 0.6 } else { 0.05 }; v * (t * 2000.0).sin() }).collect();
    let m = momentos(&s);
    assert_eq!(m.len(), 2, "{m:?}");
    assert!((m[0].0 - 21.0).abs() < 1.5 && (m[1].0 - 42.0).abs() < 1.5, "{m:?}");
    assert!(momentos(&vec![0.0; 80_000]).is_empty());
    assert!(momentos(&(0..80_000).map(|i| (i as f32).sin() * 0.3).collect::<Vec<_>>()).is_empty(), "som constante");
    assert_eq!(le_wav(b"RIFFxxxxWAVEdata\x04\0\0\0\0\x40\0\xc0").unwrap(), [0.5, -0.5]);
}

/* ---------- reconhecer a abertura em outros episodios ---------- */

const PASSO: usize = 1000; // 1/8 de segundo
const JANELA: usize = 2048;

fn fft(re: &mut [f32], im: &mut [f32], giro: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut b = n >> 1;
        while j & b != 0 {
            j ^= b;
            b >>= 1;
        }
        j |= b;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut l = 2;
    while l <= n {
        for i in (0..n).step_by(l) {
            for k in 0..l / 2 {
                let (s, c) = giro[k * (n / l)];
                let (p, q) = (i + k, i + k + l / 2);
                let (x, y) = (re[q] * c - im[q] * s, re[q] * s + im[q] * c);
                (re[q], im[q]) = (re[p] - x, im[p] - y);
                re[p] += x;
                im[p] += y;
            }
        }
        l <<= 1;
    }
}

/// Um numero de 32 bits por oitavo de segundo: se cada faixa de som subiu ou desceu em relacao a vizinha.
/// Nao liga para o volume nem para a compressao do arquivo.
pub fn marcas(s: &[f32]) -> Vec<u32> {
    // 33 faixas de 150 a 3500 Hz
    let borda: Vec<usize> = (0..=33).map(|i| (150.0 * (3500.0f32 / 150.0).powf(i as f32 / 33.0) * JANELA as f32 / 8000.0) as usize).collect();
    let han: Vec<f32> = (0..JANELA).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / JANELA as f32).cos()).collect();
    let giro: Vec<(f32, f32)> = (0..JANELA / 2).map(|k| (-2.0 * std::f32::consts::PI * k as f32 / JANELA as f32).sin_cos()).collect();
    let (mut out, mut antes) = (vec![], vec![0.0f32; 33]);
    let mut i = 0;
    while i + JANELA <= s.len() {
        let mut re: Vec<f32> = s[i..i + JANELA].iter().zip(&han).map(|(a, b)| a * b).collect();
        let mut im = vec![0.0; JANELA];
        fft(&mut re, &mut im, &giro);
        let e: Vec<f32> = borda.windows(2).map(|b| (b[0]..b[1].max(b[0] + 1)).map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f32>()).collect();
        let mut m = 0u32;
        for b in 0..32 {
            if (e[b] - e[b + 1]) - (antes[b] - antes[b + 1]) > 0.0 {
                m |= 1 << b;
            }
        }
        out.push(m);
        antes = e;
        i += PASSO;
    }
    out
}

/// Quantos segundos de som dao esta quantidade de marcas.
pub fn dura(n: usize) -> f64 {
    (n.saturating_sub(1) * PASSO + JANELA) as f64 / 8000.0
}

/// Onde o pedaco aparece: (segundo, quanto erra de 0 a 1). Sons diferentes erram perto de 0,5.
pub fn acha(todo: &[u32], pedaco: &[u32]) -> Option<(f64, f64)> {
    if pedaco.len() < 40 || todo.len() < pedaco.len() {
        return None;
    }
    let limite = pedaco.len() * 32;
    let (mut melhor, mut onde) = (limite, 0);
    for i in 0..=todo.len() - pedaco.len() {
        let mut e = 0;
        for (a, b) in todo[i..].iter().zip(pedaco) {
            e += (a ^ b).count_ones() as usize;
            if e >= melhor {
                break;
            }
        }
        if e < melhor {
            (melhor, onde) = (e, i);
        }
    }
    let r = melhor as f64 / limite as f64;
    (r < 0.36).then_some((onde as f64 * PASSO as f64 / 8000.0, r))
}

#[cfg(test)]
#[test]
fn acha_a_abertura() {
    // "musica" que muda de nota, dentro de um episodio com outro som, mais baixa e com chiado
    let mut z = 7u32;
    let mut sorte = move || { z ^= z << 13; z ^= z >> 17; z ^= z << 5; z as f32 / u32::MAX as f32 };
    let mut faz = |seg: usize| -> Vec<f32> {
        let mut v = vec![];
        for _ in 0..seg * 4 {
            let f: Vec<f32> = (0..4).map(|_| 200.0 + sorte() * 2800.0).collect();
            v.extend((0..2000).map(|i| f.iter().map(|x| (i as f32 * x * 2.0 * std::f32::consts::PI / 8000.0).sin()).sum::<f32>() * 0.15));
        }
        v
    };
    let ab = faz(30);
    // comeca fora do passo, como na vida real
    let ep: Vec<f32> = [faz(47)[437..].to_vec(), ab.iter().map(|x| x * 0.4).collect(), faz(60)].concat();
    let chiado: Vec<f32> = ep.iter().enumerate().map(|(i, x)| x + ((i * 7919) % 200) as f32 / 200.0 * 0.03).collect();
    let m = marcas(&ab);
    let (t, e) = acha(&marcas(&chiado), &m).unwrap();
    assert!((t - 47.0).abs() < 0.3 && e < 0.3, "{t} {e}");
    assert!(acha(&marcas(&faz(120)), &m).is_none(), "nao inventa");
}
