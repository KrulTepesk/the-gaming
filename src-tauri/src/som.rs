//! O som dos videos em numeros: acha os momentos mais barulhentos e, na 0.10.0, a abertura dos episodios.
use crate::player;
use std::path::Path;
use std::process::{Command, Stdio};

/// Som em mono, 8000 amostras por segundo, de -1 a 1.
pub fn pcm(mpv: &Path, tmp: &Path, path: &str, ate: Option<f64>) -> Option<Vec<f32>> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::fs::create_dir_all(tmp).ok()?;
    let t = tmp.join(format!("som-{}-{}.wav", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let mut c = Command::new(mpv);
    c.args(["--no-config", "--no-terminal", "--load-scripts=no", "--ytdl=no", "--no-video", "--no-sub", "--of=wav", "--oac=pcm_s16le", "--audio-samplerate=8000", "--audio-channels=mono"]);
    if let Some(a) = ate {
        c.arg(format!("--length={a:.1}"));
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
