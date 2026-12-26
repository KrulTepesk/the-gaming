//! Peças pequenas usadas em todo o app: leitura tolerante de JSON, arquivos, tempo e
//! cancelamento.

use serde::de::{DeserializeOwned, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/* ---------- JSON tolerante ---------- */

// A Riot às vezes troca o tipo de um campo (inteiro vira decimal, texto vira nulo). Um
// campo estranho vale o padrão, e o resto da resposta segue válido.

struct Loose;
enum Any {
    I(i64),
    F(f64),
    B(bool),
    S(String),
    None,
}
impl<'de> Visitor<'de> for Loose {
    type Value = Any;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("um valor simples")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Any, E> {
        Ok(Any::B(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Any, E> {
        Ok(Any::I(v))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Any, E> {
        Ok(i64::try_from(v).map(Any::I).unwrap_or(Any::F(v as f64)))
    }
    fn visit_f64<E>(self, v: f64) -> Result<Any, E> {
        Ok(Any::F(v))
    }
    fn visit_str<E>(self, v: &str) -> Result<Any, E> {
        Ok(Any::S(v.to_string()))
    }
    fn visit_string<E>(self, v: String) -> Result<Any, E> {
        Ok(Any::S(v))
    }
    fn visit_unit<E>(self) -> Result<Any, E> {
        Ok(Any::None)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Any, A::Error> {
        while a.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Any::None)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Any, A::Error> {
        while a.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Any::None)
    }
}

pub fn int<'de, D: Deserializer<'de>, T: TryFrom<i64> + Default>(d: D) -> Result<T, D::Error> {
    Ok(match d.deserialize_any(Loose)? {
        Any::I(v) => T::try_from(v).unwrap_or_default(),
        Any::F(v) => T::try_from(v as i64).unwrap_or_default(),
        _ => T::default(),
    })
}
pub fn flt<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(match d.deserialize_any(Loose)? {
        Any::I(v) => v as f64,
        Any::F(v) => v,
        _ => 0.0,
    })
}
pub fn txt<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match d.deserialize_any(Loose)? {
        Any::S(v) => v,
        _ => String::new(),
    })
}
pub fn yes<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(matches!(d.deserialize_any(Loose)?, Any::B(true)))
}
/// null vale o padrão do tipo: lista vazia, mapa vazio.
pub fn nz<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/* ---------- trava ---------- */

/// lock ignora o aviso de que outra thread falhou com a trava na mão: melhor seguir com
/// os dados que estão lá do que derrubar o app inteiro.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/* ---------- cancelamento e espera ---------- */

#[derive(Default)]
struct Flags {
    done: bool,
    sync: bool,
    live: bool,
}
/// Ctx vale por uma configuração: trocar conta ou chave cancela tudo o que usava a antiga.
#[derive(Default)]
pub struct Ctx {
    f: Mutex<Flags>,
    cv: Condvar,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Wake {
    Never,
    Sync,
    Live,
}
impl Ctx {
    pub fn done(&self) -> bool {
        lock(&self.f).done
    }
    pub fn cancel(&self) {
        lock(&self.f).done = true;
        self.cv.notify_all();
    }
    pub fn poke(&self, w: Wake) {
        let mut f = lock(&self.f);
        match w {
            Wake::Sync => f.sync = true,
            Wake::Live => f.live = true,
            Wake::Never => {}
        }
        drop(f);
        self.cv.notify_all();
    }
    /// wait espera o tempo, o cancelamento ou o chamado escolhido. Devolve false se cancelado.
    pub fn wait(&self, d: Duration, w: Wake) -> bool {
        let end = Instant::now() + d;
        let mut f = lock(&self.f);
        loop {
            if f.done {
                return false;
            }
            if w == Wake::Sync && f.sync {
                f.sync = false;
                return true;
            }
            if w == Wake::Live && f.live {
                f.live = false;
                return true;
            }
            let now = Instant::now();
            if now >= end {
                return true;
            }
            f = self.cv.wait_timeout(f, end - now).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
    pub fn pause(&self, d: Duration) -> bool {
        self.wait(d, Wake::Never)
    }
}

/* ---------- tempo ---------- */

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
pub fn now_s() -> i64 {
    now_ms() / 1000
}
pub fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/* ---------- arquivos ---------- */

/// write_atomic grava ao lado e troca, para um arquivo nunca ficar pela metade.
pub fn write_atomic(p: &Path, b: &[u8]) -> std::io::Result<()> {
    static N: AtomicU32 = AtomicU32::new(0);
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut t = p.as_os_str().to_owned();
    t.push(format!(".{}.tmp", N.fetch_add(1, Ordering::Relaxed)));
    let r = std::fs::write(&t, b).and_then(|_| std::fs::rename(&t, p));
    if r.is_err() {
        let _ = std::fs::remove_file(&t);
    }
    r
}

pub fn read_json<T: DeserializeOwned>(p: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

pub fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

/* ---------- textos e contas ---------- */

pub fn cut(s: &str, sep: char) -> (&str, &str, bool) {
    match s.split_once(sep) {
        Some((a, b)) => (a, b, true),
        None => (s, "", false),
    }
}

pub fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// tail devolve os últimos 4 caracteres.
pub fn tail(k: &str) -> String {
    let c: Vec<char> = k.chars().collect();
    c[c.len().saturating_sub(4)..].iter().collect()
}

/// Uma sequência fixa de números, para embaralhar sempre do mesmo jeito.
pub struct Fixed(pub u64);
impl Fixed {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// par roda f(0..n) em várias threads e devolve os resultados em ordem.
pub fn par<T: Send, F: Fn(usize) -> T + Sync>(n: usize, threads: usize, f: F) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: Mutex<Vec<Option<T>>> = Mutex::new((0..n).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..threads.clamp(1, n.max(1)) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let v = f(i);
                lock(&out)[i] = Some(v);
            });
        }
    });
    out.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().flatten().collect()
}

pub fn cpus() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Deserialize, Default, Debug)]
    #[serde(default)]
    struct T {
        #[serde(deserialize_with = "int")]
        a: i64,
        #[serde(deserialize_with = "txt")]
        b: String,
        #[serde(deserialize_with = "nz")]
        c: Vec<i64>,
        #[serde(deserialize_with = "flt")]
        d: f64,
    }
    #[test]
    fn campo_com_tipo_trocado() {
        let t: T = serde_json::from_str(r#"{"a":12.7,"b":null,"c":null,"d":3,"x":[1]}"#).unwrap();
        assert!(t.a == 12 && t.b.is_empty() && t.c.is_empty() && t.d == 3.0, "{t:?}");
        let t: T = serde_json::from_str(r#"{"a":"x","b":{"k":1},"d":[1,2]}"#).unwrap();
        assert!(t.a == 0 && t.b.is_empty() && t.d == 0.0);
    }
}
