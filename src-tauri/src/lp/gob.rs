//! Lê o formato "gob" do Go. Até a 0.6.0 o app era em Go e guardava assim a estatística
//! do elo. Sem isto, quem atualiza perderia dias de partidas juntadas.
//!
//! O formato descreve os próprios tipos, então o leitor devolve JSON com os nomes dos
//! campos e o resto do app não precisa saber de onde veio.

use serde_json::{json, Map, Value};
use std::collections::HashMap;

enum Type {
    Bool,
    Int,
    Uint,
    Float,
    Bytes,
    Text,
    List(i64),
    Map(i64, i64),
    Struct(Vec<(String, i64)>),
}

struct In<'a> {
    b: &'a [u8],
}
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.b.len() {
            return None;
        }
        let (a, r) = self.b.split_at(n);
        self.b = r;
        Some(a)
    }
    fn uint(&mut self) -> Option<u64> {
        let c = self.take(1)?[0];
        if c < 0x80 {
            return Some(c as u64);
        }
        let n = 256 - c as usize;
        if n > 8 {
            return None;
        }
        Some(self.take(n)?.iter().fold(0, |a, &x| a << 8 | x as u64))
    }
    fn int(&mut self) -> Option<i64> {
        let u = self.uint()?;
        Some(if u & 1 == 1 { !(u >> 1) as i64 } else { (u >> 1) as i64 })
    }
    fn text(&mut self) -> Option<String> {
        let n = self.uint()? as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
}

type Types = HashMap<i64, Type>;

fn value(r: &mut In, ts: &Types, id: i64, depth: u32) -> Option<Value> {
    if depth > 40 {
        return None;
    }
    Some(match ts.get(&id)? {
        Type::Bool => Value::Bool(r.uint()? != 0),
        Type::Int => json!(r.int()?),
        Type::Uint => json!(r.uint()?),
        Type::Float => json!(f64::from_bits(r.uint()?.swap_bytes())),
        Type::Bytes | Type::Text => Value::String(r.text()?),
        Type::List(e) => {
            let n = r.uint()?;
            let mut v = Vec::with_capacity(n.min(1 << 16) as usize);
            for _ in 0..n {
                v.push(value(r, ts, *e, depth + 1)?);
            }
            Value::Array(v)
        }
        Type::Map(k, e) => {
            let mut m = Map::new();
            for _ in 0..r.uint()? {
                let k = match value(r, ts, *k, depth + 1)? {
                    Value::String(s) => s,
                    v => v.to_string(),
                };
                m.insert(k, value(r, ts, *e, depth + 1)?);
            }
            Value::Object(m)
        }
        Type::Struct(fs) => {
            let mut m = Map::new();
            let mut i = usize::MAX; // os campos vêm numerados pelo salto desde o anterior
            loop {
                let d = r.uint()?;
                if d == 0 {
                    break;
                }
                i = i.wrapping_add(d as usize);
                let (n, t) = fs.get(i)?;
                m.insert(n.clone(), value(r, ts, *t, depth + 1)?);
            }
            Value::Object(m)
        }
    })
}

/// Os tipos que o Go já conhece, inclusive os que ele usa para descrever os outros.
fn builtin() -> Types {
    let f = |v: &[(&str, i64)]| Type::Struct(v.iter().map(|(n, t)| (n.to_string(), *t)).collect());
    HashMap::from([
        (1, Type::Bool),
        (2, Type::Int),
        (3, Type::Uint),
        (4, Type::Float),
        (5, Type::Bytes),
        (6, Type::Text),
        (16, f(&[("array", 17), ("slice", 19), ("struct", 20), ("map", 23)])),
        (17, f(&[("common", 18), ("elem", 2), ("len", 2)])),
        (18, f(&[("name", 6), ("id", 2)])),
        (19, f(&[("common", 18), ("elem", 2)])),
        (20, f(&[("common", 18), ("fields", 22)])),
        (21, f(&[("name", 6), ("id", 2)])),
        (22, Type::List(21)),
        (23, f(&[("common", 18), ("key", 2), ("elem", 2)])),
    ])
}

pub fn decode(b: &[u8]) -> Option<Value> {
    let mut ts = builtin();
    let mut r = In { b };
    loop {
        let n = r.uint()? as usize;
        let mut m = In { b: r.take(n)? };
        let id = m.int()?;
        if id > 0 {
            if !matches!(ts.get(&id)?, Type::Struct(_)) {
                m.uint()?;
            }
            return value(&mut m, &ts, id, 0);
        }
        let d = value(&mut m, &ts, 16, 0)?;
        let num = |v: &Value| v.as_i64().unwrap_or(0);
        let t = if let Some(a) = d.get("array").or(d.get("slice")) {
            Type::List(num(&a["elem"]))
        } else if let Some(a) = d.get("map") {
            Type::Map(num(&a["key"]), num(&a["elem"]))
        } else {
            let fs = d.get("struct")?.get("fields").and_then(|f| f.as_array()).cloned().unwrap_or_default();
            Type::Struct(fs.iter().map(|f| (f["name"].as_str().unwrap_or("").to_string(), num(&f["id"]))).collect())
        };
        ts.insert(-id, t);
    }
}

#[cfg(test)]
mod tests {
    use crate::lp::agg::Agg;
    use std::path::Path;

    /// testes/elo.gob foi gravado pela 0.6.0; testes/elo.json é o mesmo conteúdo em texto.
    #[test]
    fn le_a_estatistica_da_versao_em_go() {
        let a = Agg::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lp/testes/elo.gob"))).expect("não leu o arquivo antigo");
        let b: Agg = serde_json::from_str(include_str!("testes/elo.json")).unwrap();
        assert!(a.games() > 0 && a.patches.values().any(|p| p.cr.values().any(|c| c.order.is_some())));
        assert!(a == b, "o conteúdo mudou na leitura");
    }

    #[test]
    fn arquivo_estragado_nao_derruba() {
        use std::io::Read;
        let mut b = Vec::new();
        flate2::read::GzDecoder::new(std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lp/testes/elo.gob")).unwrap()).read_to_end(&mut b).unwrap();
        for n in (0..b.len()).step_by(97) {
            super::decode(&b[..n]);
            let mut c = b.clone();
            c[n] = c[n].wrapping_add(113);
            super::decode(&c);
        }
    }
}
