//! Imagens guardadas no banco (icones, capas de musica) vao para a tela por um endereco curto em vez de
//! irem inteiras dentro de cada lista. A tela fica leve e o WebView guarda a imagem ja aberta.
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex};

static M: LazyLock<Mutex<HashMap<u64, Arc<str>>>> = LazyLock::new(Default::default);
const BASE: &str = if cfg!(windows) { "http://img.localhost/" } else { "img://localhost/" };

/// Troca as imagens grandes por enderecos.
pub fn leve(v: &mut Value) {
    match v {
        Value::Array(l) => l.iter_mut().for_each(leve),
        Value::Object(o) => o.values_mut().for_each(leve),
        Value::String(s) if s.len() > 1500 && s.starts_with("data:image/") => {
            let mut h = DefaultHasher::new();
            s.hash(&mut h);
            let h = h.finish();
            M.lock().unwrap().entry(h).or_insert_with(|| s.as_str().into());
            *s = format!("{BASE}{h:016x}");
        }
        _ => {}
    }
}

/// O contrario: o que a tela manda de volta para gravar.
pub fn inteira(v: &mut Value) {
    match v {
        Value::Object(o) => o.values_mut().for_each(inteira),
        Value::String(s) => if let Some(x) = s.strip_prefix(BASE).and_then(acha) { *s = x.to_string() },
        _ => {}
    }
}

fn acha(h: &str) -> Option<Arc<str>> {
    M.lock().unwrap().get(&u64::from_str_radix(h, 16).ok()?).cloned()
}

/// Os bytes e o tipo, para o endereco pedido pela tela.
pub fn pega(path: &str) -> Option<(Vec<u8>, String)> {
    let s = acha(path.trim_matches('/'))?;
    let (tipo, b) = s.strip_prefix("data:")?.split_once(";base64,")?;
    Some((crate::stores::unb64(b), tipo.to_string()))
}

/// Sem janela aberta, ninguem usa: devolve a memoria.
pub fn solta() {
    *M.lock().unwrap() = HashMap::new();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vai_e_volta() {
        let d = format!("data:image/png;base64,{}", crate::sys::b64(&vec![7u8; 3000]));
        let mut v = serde_json::json!([{"icon": d, "cover": "https://x/y.jpg", "t": "data:image/png;base64,AA"}]);
        leve(&mut v);
        let u = v[0]["icon"].as_str().unwrap().to_string();
        assert!(u.len() < 60 && v[0]["cover"] == "https://x/y.jpg" && v[0]["t"] == "data:image/png;base64,AA");
        let (b, t) = pega(u.strip_prefix(BASE).unwrap()).unwrap();
        assert!(b == vec![7u8; 3000] && t == "image/png");
        let mut o = v[0].clone();
        inteira(&mut o);
        assert_eq!(o["icon"], d);
        assert!(pega("zz").is_none() && pega("0").is_none());
    }
}
