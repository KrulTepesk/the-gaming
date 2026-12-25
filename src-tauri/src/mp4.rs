//! Monta o arquivo MP4 do clipe: um video H.264 e varias faixas de som AAC.
//! O indice vai no comeco do arquivo, para o Discord e o navegador tocarem sem baixar tudo.
#![cfg_attr(not(windows), allow(dead_code))]
use std::io::{self, Write};

pub struct Quadro {
    /// Annex B, como sai do codificador.
    pub dados: std::sync::Arc<Vec<u8>>,
    /// Em 100 ns, na ordem em que aparecem.
    pub t: i64,
    pub chave: bool,
}

pub struct Som {
    pub nome: &'static str,
    /// AudioSpecificConfig.
    pub asc: Vec<u8>,
    /// Pacotes AAC sem cabecalho, 1024 amostras cada.
    pub pacotes: Vec<Vec<u8>>,
    /// Amostras do comeco que o codificador inventou.
    pub pula: u32,
}

const ESCALA: u64 = 90_000;
const HZ: u32 = 48_000;

/// Pedacos entre os marcadores 00 00 01.
pub fn nals(b: &[u8]) -> Vec<&[u8]> {
    let mut ini = vec![];
    let mut i = 0;
    while i + 2 < b.len() {
        if b[i + 2] > 1 {
            i += 3;
        } else if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 {
            ini.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut v = vec![];
    for (n, &a) in ini.iter().enumerate() {
        let mut f = ini.get(n + 1).map(|x| x - 3).unwrap_or(b.len());
        while f > a && b[f - 1] == 0 {
            f -= 1;
        }
        if f > a {
            v.push(&b[a..f]);
        }
    }
    v
}

pub fn tem_idr(b: &[u8]) -> bool {
    nals(b).iter().any(|n| n[0] & 31 == 5)
}

fn cx(t: &[u8; 4], c: Vec<u8>) -> Vec<u8> {
    let mut v = ((c.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend(t);
    v.extend(c);
    v
}
fn cheia(t: &[u8; 4], v: u8, f: u32, c: Vec<u8>) -> Vec<u8> {
    let mut x = ((v as u32) << 24 | f).to_be_bytes().to_vec();
    x.extend(c);
    cx(t, x)
}
fn junta(l: &[Vec<u8>]) -> Vec<u8> {
    l.concat()
}
fn b32(l: &[u32]) -> Vec<u8> {
    l.iter().flat_map(|x| x.to_be_bytes()).collect()
}
fn b16(l: &[u16]) -> Vec<u8> {
    l.iter().flat_map(|x| x.to_be_bytes()).collect()
}

const MATRIZ: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

fn tkhd(id: u32, ligada: bool, dur: u32, grupo: u16, som: bool, w: u32, h: u32) -> Vec<u8> {
    let mut c = b32(&[0, 0, id, 0, dur, 0, 0]);
    c.extend(b16(&[0, grupo, if som { 0x100 } else { 0 }, 0]));
    c.extend(b32(&MATRIZ));
    c.extend(b32(&[w << 16, h << 16]));
    cheia(b"tkhd", 0, if ligada { 7 } else { 6 }, c)
}

fn minf(cab: Vec<u8>, stsd: Vec<u8>, stts: Vec<(u32, u32)>, stss: Option<Vec<u32>>, tam: &[u32], blocos: &[(u32, u64)]) -> Vec<u8> {
    let tab = |t: &[u8; 4], l: Vec<u32>, por: usize| {
        let mut v = b32(&[(l.len() / por) as u32]);
        v.extend(b32(&l));
        cheia(t, 0, 0, v)
    };
    let mut stsc: Vec<u32> = vec![];
    for (i, (n, _)) in blocos.iter().enumerate() {
        if stsc.len() < 3 || stsc[stsc.len() - 2] != *n {
            stsc.extend([i as u32 + 1, *n, 1]);
        }
    }
    let mut stsz = b32(&[0, tam.len() as u32]);
    stsz.extend(b32(tam));
    let mut co = b32(&[blocos.len() as u32]);
    blocos.iter().for_each(|b| co.extend(b.1.to_be_bytes()));
    let mut l = vec![cheia(b"stsd", 0, 0, junta(&[b32(&[1]), stsd])), tab(b"stts", stts.iter().flat_map(|x| [x.0, x.1]).collect(), 2)];
    if let Some(s) = stss {
        l.push(tab(b"stss", s, 1));
    }
    l.extend([tab(b"stsc", stsc, 3), cheia(b"stsz", 0, 0, stsz), cheia(b"co64", 0, 0, co)]);
    let dinf = cx(b"dinf", cheia(b"dref", 0, 0, junta(&[b32(&[1]), cheia(b"url ", 0, 1, vec![])])));
    cx(b"minf", junta(&[cab, dinf, cx(b"stbl", junta(&l))]))
}

fn mdia(escala: u32, dur: u32, tipo: &[u8; 4], nome: &str, minf: Vec<u8>) -> Vec<u8> {
    let mut m = b32(&[0, 0, escala, dur]);
    m.extend(b16(&[0x55c4, 0]));
    let mut h = b32(&[0]);
    h.extend(tipo);
    h.extend(b32(&[0, 0, 0]));
    h.extend(nome.as_bytes());
    h.push(0);
    cx(b"mdia", junta(&[cheia(b"mdhd", 0, 0, m), cheia(b"hdlr", 0, 0, h), minf]))
}

fn edts(dur: u32, ini: u32) -> Vec<u8> {
    let mut e = b32(&[1, dur, ini]);
    e.extend(b16(&[1, 0]));
    cx(b"edts", cheia(b"elst", 0, 0, e))
}

fn desc(tag: u8, c: Vec<u8>) -> Vec<u8> {
    let n = c.len();
    let mut v = vec![tag, 0x80 | (n >> 21) as u8, 0x80 | (n >> 14 & 127) as u8, 0x80 | (n >> 7 & 127) as u8, (n & 127) as u8];
    v.extend(c);
    v
}

/// `q` comeca num quadro-chave. `sps`/`pps` avulsos valem quando o codificador nao os repete no video.
pub fn grava(out: &mut impl Write, w: u32, h: u32, q: &[Quadro], fim: i64, sons: &[Som], cab: &[u8]) -> io::Result<()> {
    let erro = |s: &str| io::Error::other(s.to_string());
    if q.is_empty() || !q[0].chave {
        return Err(erro("Sem quadro-chave no começo."));
    }
    let par = |t: u8| q.iter().take(200).map(|x| &x.dados[..]).chain([cab]).find_map(|d| nals(d).into_iter().find(|n| n[0] & 31 == t).map(|n| n.to_vec()));
    let (sps, pps) = (par(7).ok_or_else(|| erro("O vídeo veio sem SPS."))?, par(8).ok_or_else(|| erro("O vídeo veio sem PPS."))?);
    if sps.len() < 4 {
        return Err(erro("SPS estranho."));
    }
    // tempos do video
    let t = |x: i64| ((x - q[0].t).max(0) as u64 * ESCALA / 10_000_000) as u32;
    let mut durs: Vec<u32> = q.windows(2).map(|p| t(p[1].t).saturating_sub(t(p[0].t)).max(1)).collect();
    durs.push(t(fim).saturating_sub(t(q[q.len() - 1].t)).clamp(1, ESCALA as u32));
    let dv: u32 = durs.iter().sum();
    let mut stts: Vec<(u32, u32)> = vec![];
    for d in &durs {
        match stts.last_mut() {
            Some(u) if u.1 == *d => u.0 += 1,
            _ => stts.push((1, *d)),
        }
    }
    // so as partes da imagem: parametros vao no indice
    let imagem = |d: &[u8]| -> Vec<(usize, usize)> { let b = d.as_ptr() as usize; nals(d).into_iter().filter(|n| !matches!(n[0] & 31, 7 | 8 | 9)).map(|n| (n.as_ptr() as usize - b, n.len())).collect() };
    let partes: Vec<Vec<(usize, usize)>> = q.iter().map(|x| imagem(&x.dados)).collect();
    let tv: Vec<u32> = partes.iter().map(|p| p.iter().map(|x| x.1 as u32 + 4).sum()).collect();

    // intercala: um segundo de video, um segundo de cada som
    let mut ordem: Vec<(usize, usize, usize)> = vec![]; // faixa (0 = video), de, ate
    let (mut iv, mut ia, mut seg) = (0, vec![0usize; sons.len()], 1u64);
    let mut soma = 0u64;
    while iv < q.len() || ia.iter().zip(sons).any(|(i, s)| *i < s.pacotes.len()) {
        let a = iv;
        while iv < q.len() && soma < seg * ESCALA {
            soma += durs[iv] as u64;
            iv += 1;
        }
        if iv > a {
            ordem.push((0, a, iv));
        }
        for (n, s) in sons.iter().enumerate() {
            let f = ((seg * HZ as u64 / 1024) as usize).min(s.pacotes.len());
            if f > ia[n] {
                ordem.push((n + 1, ia[n], f));
                ia[n] = f;
            }
        }
        seg += 1;
    }
    let ta: Vec<Vec<u32>> = sons.iter().map(|s| s.pacotes.iter().map(|p| p.len() as u32).collect()).collect();
    let tam = |f: usize, a: usize, b: usize| -> u64 { if f == 0 { &tv[a..b] } else { &ta[f - 1][a..b] }.iter().map(|x| *x as u64).sum() };
    let total: u64 = ordem.iter().map(|o| tam(o.0, o.1, o.2)).sum();
    let ms = |d: u64, e: u64| (d * 1000 / e) as u32;
    let dm = ms(dv as u64, ESCALA);

    let ftyp = cx(b"ftyp", [&b"isom"[..], &b32(&[0x200]), b"isomiso2avc1mp41"].concat());
    let moov = |base: u64| -> Vec<u8> {
        let mut bl: Vec<Vec<(u32, u64)>> = vec![vec![]; sons.len() + 1];
        let mut p = base;
        for o in &ordem {
            bl[o.0].push(((o.2 - o.1) as u32, p));
            p += tam(o.0, o.1, o.2);
        }
        let mut mv = b32(&[0, 0, 1000, dm, 0x10000]);
        mv.extend(b16(&[0x100, 0]));
        mv.extend(b32(&[0, 0]));
        mv.extend(b32(&MATRIZ));
        mv.extend(b32(&[0, 0, 0, 0, 0, 0, sons.len() as u32 + 2]));
        let mut l = vec![cheia(b"mvhd", 0, 0, mv)];
        // video
        let mut avcc = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
        avcc.extend((sps.len() as u16).to_be_bytes());
        avcc.extend(&sps);
        avcc.push(1);
        avcc.extend((pps.len() as u16).to_be_bytes());
        avcc.extend(&pps);
        if matches!(sps[1], 100 | 110 | 122) {
            avcc.extend([0xfd, 0xf8, 0xf8, 0]);
        }
        let mut a = b16(&[0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, w as u16, h as u16]);
        a.extend(b32(&[0x480000, 0x480000, 0]));
        a.extend(b16(&[1]));
        a.extend([0u8; 32]);
        a.extend(b16(&[24, 0xffff]));
        a.extend(cx(b"avcC", avcc));
        a.extend(cx(b"colr", [&b"nclx"[..], &b16(&[1, 1, 1]), &[0]].concat()));
        let chaves = q.iter().enumerate().filter(|x| x.1.chave).map(|x| x.0 as u32 + 1).collect();
        let m = minf(cheia(b"vmhd", 0, 1, b16(&[0, 0, 0, 0])), cx(b"avc1", a), stts.clone(), Some(chaves), &tv, &bl[0]);
        l.push(cx(b"trak", junta(&[tkhd(1, true, dm, 0, false, w, h), mdia(ESCALA as u32, dv, b"vide", "Video", m)])));
        for (n, s) in sons.iter().enumerate() {
            let k = s.pacotes.len() as u32;
            let max = ta[n].iter().max().copied().unwrap_or(0);
            let med = (ta[n].iter().map(|x| *x as u64).sum::<u64>() * 8 * HZ as u64 / (k.max(1) as u64 * 1024)) as u32;
            let mut es = b16(&[n as u16 + 2]);
            es.push(0);
            let mut dc = vec![0x40, 0x15, 0, (max >> 8) as u8, max as u8];
            dc.extend(b32(&[med * 2, med]));
            dc.extend(desc(5, s.asc.clone()));
            es.extend(desc(4, dc));
            es.extend(desc(6, vec![2]));
            let mut a = b16(&[0, 0, 0, 1, 0, 0, 0, 0, 2, 16, 0, 0]);
            a.extend(b32(&[HZ << 16]));
            a.extend(cheia(b"esds", 0, 0, desc(3, es)));
            let m = minf(cheia(b"smhd", 0, 0, b16(&[0, 0])), cx(b"mp4a", a), vec![(k, 1024)], None, &ta[n], &bl[n + 1]);
            let d = ms((k as u64 * 1024).saturating_sub(s.pula as u64), HZ as u64).min(dm);
            // so a primeira faixa de som toca sozinha: as outras ficam para quem edita
            l.push(cx(b"trak", junta(&[tkhd(n as u32 + 2, n == 0, d, 1, true, 0, 0), edts(d, s.pula), mdia(HZ, k * 1024, b"soun", s.nome, m), cx(b"udta", cx(b"name", s.nome.as_bytes().to_vec()))])));
        }
        cx(b"moov", junta(&l))
    };
    let base = (ftyp.len() + moov(0).len() + 16) as u64;
    out.write_all(&ftyp)?;
    out.write_all(&moov(base))?;
    out.write_all(&b32(&[1]))?;
    out.write_all(b"mdat")?;
    out.write_all(&(total + 16).to_be_bytes())?;
    for (f, a, b) in ordem {
        for i in a..b {
            if f == 0 {
                for (o, n) in &partes[i] {
                    out.write_all(&(*n as u32).to_be_bytes())?;
                    out.write_all(&q[i].dados[*o..o + n])?;
                }
            } else {
                out.write_all(&sons[f - 1].pacotes[i])?;
            }
        }
    }
    out.flush()
}

/// O nome de cada faixa de som, na ordem. O mpv nao le esse nome no MP4, entao o app le.
#[allow(dead_code)] // a prova do gravador nao usa
pub fn nomes(p: &std::path::Path) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    fn dentro(b: &[u8]) -> Vec<(&[u8], &[u8])> {
        let (mut v, mut i) = (vec![], 0);
        while i + 8 <= b.len() {
            let n = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            if n < 8 || i + n > b.len() {
                break;
            }
            v.push((&b[i + 4..i + 8], &b[i + 8..i + n]));
            i += n;
        }
        v
    }
    fn acha<'a>(b: &'a [u8], t: &[u8]) -> Option<&'a [u8]> {
        dentro(b).into_iter().find(|x| x.0 == t).map(|x| x.1)
    }
    let le = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(p)?;
        let (fim, mut i) = (f.metadata()?.len(), 0u64);
        while i + 8 <= fim {
            let mut h = [0; 16];
            f.seek(SeekFrom::Start(i))?;
            f.read_exact(&mut h[..8])?;
            let mut n = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
            if &h[4..8] == b"moov" && n < 64 << 20 {
                let mut v = vec![0; n.saturating_sub(8) as usize];
                f.read_exact(&mut v)?;
                return Ok(v);
            }
            if n == 1 {
                f.read_exact(&mut h[8..])?;
                n = u64::from_be_bytes(h[8..].try_into().unwrap());
            }
            if n < 8 {
                break;
            }
            i = i.saturating_add(n);
        }
        Ok(vec![])
    };
    let m = le().unwrap_or_default();
    dentro(&m).into_iter().filter(|x| x.0 == b"trak").filter_map(|x| {
        let h = acha(acha(x.1, b"mdia")?, b"hdlr")?;
        (h.get(8..12)? == b"soun").then(|| acha(x.1, b"udta").and_then(|u| acha(u, b"name")).map(|n| String::from_utf8_lossy(n).trim_matches('\0').to_string()).unwrap_or_default())
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Precisa do ffmpeg: so roda aqui no desenvolvimento.
    #[test]
    #[ignore]
    fn ffmpeg_le() {
        let d = std::env::temp_dir().join("tsu-mp4");
        std::fs::create_dir_all(&d).unwrap();
        let ff = |a: &str| assert!(std::process::Command::new("ffmpeg").args(["-y", "-v", "error"]).args(a.split(' ')).current_dir(&d).status().unwrap().success());
        ff("-f lavfi -i testsrc2=s=1280x720:r=60:d=5 -c:v libx264 -bf 0 -g 60 -pix_fmt yuv420p v.h264");
        ff("-f lavfi -i sine=440:r=48000:d=5 -ac 2 -c:a aac a.aac");
        ff("-f lavfi -i sine=880:r=48000:d=5 -ac 2 -c:a aac b.aac");
        let v = std::fs::read(d.join("v.h264")).unwrap();
        let mut q: Vec<Quadro> = vec![];
        let mut at: Vec<u8> = vec![];
        for n in nals(&v) {
            at.extend([0, 0, 0, 1]);
            at.extend(n);
            if matches!(n[0] & 31, 1 | 5) {
                let c = tem_idr(&at);
                q.push(Quadro { t: q.len() as i64 * 10_000_000 / 60 + 777, dados: std::sync::Arc::new(std::mem::take(&mut at)), chave: c });
            }
        }
        assert_eq!(q.len(), 300);
        let som = |f: &str, nome| {
            let b = std::fs::read(d.join(f)).unwrap();
            let (mut p, mut i) = (vec![], 0);
            while i + 7 < b.len() {
                let n = ((b[i + 3] as usize & 3) << 11) | (b[i + 4] as usize) << 3 | b[i + 5] as usize >> 5;
                p.push(b[i + 7..i + n].to_vec());
                i += n;
            }
            Som { nome, asc: vec![0x11, 0x90], pacotes: p, pula: 1024 }
        };
        let mut f = std::io::BufWriter::new(std::fs::File::create(d.join("o.mp4")).unwrap());
        grava(&mut f, 1280, 720, &q, q[299].t + 166_666, &[som("a.aac", "Tudo"), som("b.aac", "Jogo")], &[]).unwrap();
        drop(f);
        let o = std::process::Command::new("ffprobe").args(["-v", "warning", "-count_frames", "-show_entries", "stream=codec_name,nb_read_frames,duration,r_frame_rate,start_time:stream_tags=handler_name,name:stream_disposition=default", "-of", "compact"]).arg(d.join("o.mp4")).output().unwrap();
        println!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        ff("-xerror -i o.mp4 -map 0 -f null -");
        assert_eq!(nomes(&d.join("o.mp4")), ["Tudo", "Jogo"]);
        assert!(nomes(&d.join("v.h264")).is_empty() && nomes(&d.join("nada.mp4")).is_empty());
    }
}
