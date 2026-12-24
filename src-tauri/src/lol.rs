//! Jogadas do League of Legends, pelo endereco que o proprio jogo abre no PC (Live Client Data, oficial da Riot).
use crate::grava::SEG;
use serde_json::Value;

/// O que vale clipe. Cada um liga e desliga em Ajustes.
#[derive(Clone, Debug, PartialEq)]
pub struct Regras {
    pub multi: u64,
    pub ace: bool,
    pub roubo: bool,
    pub primeiro: bool,
    pub objetivo: bool,
}
impl Default for Regras {
    fn default() -> Self {
        Regras { multi: 2, ace: true, roubo: true, primeiro: false, objetivo: false }
    }
}
impl Regras {
    pub fn le(s: Option<String>) -> Regras {
        let v: Value = s.and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default();
        let d = Regras::default();
        let b = |k: &str, p: bool| v[k].as_bool().unwrap_or(p);
        Regras { multi: v["multi"].as_u64().unwrap_or(d.multi), ace: b("ace", d.ace), roubo: b("roubo", d.roubo), primeiro: b("primeiro", d.primeiro), objetivo: b("objetivo", d.objetivo) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lance {
    pub de: i64,
    pub ate: i64,
    pub nome: String,
}

struct Aberto {
    ini: i64,
    ult: i64,
    multi: u64,
    mais: Vec<(u8, &'static str)>,
}

#[derive(Default)]
pub struct Lol {
    visto: i64,
    abates: Vec<i64>,
    acoes: Vec<i64>,
    aberto: Option<Aberto>,
    pub eu: String,
    pub campeao: String,
    pub time: Vec<String>,
}

const ANTES: i64 = 10 * SEG;
const DEPOIS: i64 = 5 * SEG;

/// "Krul#BR1" e "krul" sao a mesma pessoa.
pub fn so_nome(n: &str) -> String {
    n.split('#').next().unwrap_or("").trim().to_lowercase()
}

impl Lol {
    /// Quem sou eu e quem e do meu time.
    pub fn jogadores(&mut self, eu: &str, lista: &Value) {
        self.eu = so_nome(eu);
        let l: Vec<&Value> = lista.as_array().into_iter().flatten().collect();
        let n = |p: &Value| so_nome(p["riotIdGameName"].as_str().filter(|x| !x.is_empty()).or(p["riotId"].as_str()).or(p["summonerName"].as_str()).unwrap_or(""));
        let m = l.iter().find(|p| n(p) == self.eu);
        self.campeao = m.and_then(|p| p["championName"].as_str()).unwrap_or("").into();
        self.time = l.iter().filter(|p| m.is_some_and(|m| m["team"] == p["team"])).map(|p| n(p)).collect();
    }

    /// `agora` no relogio do gravador; `jogo` = segundo da partida nesse instante.
    pub fn passo(&mut self, agora: i64, jogo: f64, evs: &Value, r: &Regras) -> Option<Lance> {
        let l = evs["Events"].as_array().or(evs.as_array()).cloned().unwrap_or_default();
        // partida nova: a contagem recomecou
        let max = l.iter().filter_map(|e| e["EventID"].as_i64()).max().unwrap_or(-1) + 1;
        if max < self.visto {
            *self = Lol { eu: std::mem::take(&mut self.eu), campeao: std::mem::take(&mut self.campeao), time: std::mem::take(&mut self.time), ..Default::default() };
        }
        let mut sai = None;
        let (visto, eu) = (self.visto, self.eu.clone());
        for e in l.iter().filter(|e| e["EventID"].as_i64().is_some_and(|x| x >= visto)) {
            let t = agora - ((jogo - e["EventTime"].as_f64().unwrap_or(jogo)).max(0.0) * SEG as f64) as i64;
            let sou = |k: &str| !eu.is_empty() && so_nome(e[k].as_str().unwrap_or("")) == eu;
            let ajudei = e["Assisters"].as_array().into_iter().flatten().any(|x| so_nome(x.as_str().unwrap_or("")) == eu);
            let nome = e["EventName"].as_str().unwrap_or("");
            // passou muito tempo desde a ultima acao: a jogada anterior ja acabou
            if self.aberto.as_ref().is_some_and(|a| t - a.ult > espera(a)) {
                sai = sai.or(self.fecha());
            }
            match nome {
                "ChampionKill" => {
                    if sou("KillerName") {
                        self.abates.push(t);
                    }
                    if sou("KillerName") || ajudei {
                        self.acoes.push(t);
                        if let Some(a) = &mut self.aberto {
                            a.ult = a.ult.max(t);
                        }
                    }
                }
                "Multikill" if sou("KillerName") => {
                    let n = e["KillStreak"].as_u64().unwrap_or(2);
                    if n >= r.multi && r.multi > 0 {
                        // comeca no primeiro abate da sequencia
                        let i = self.abates.len().saturating_sub(n as usize);
                        let ini = self.abates.get(i).copied().filter(|x| t - x < 60 * SEG).unwrap_or(t);
                        self.poe(ini, t, n, None);
                    }
                }
                "Ace" => {
                    let nosso = self.time.contains(&so_nome(e["Acer"].as_str().unwrap_or("")));
                    if r.ace && nosso {
                        // so se eu participei da luta
                        let l: Vec<i64> = self.acoes.iter().copied().filter(|x| t - x < 25 * SEG).collect();
                        if let Some(i) = l.first() {
                            self.poe(*i, t, 0, Some((3, "Ace")));
                        }
                    }
                }
                "DragonKill" | "BaronKill" | "HeraldKill" | "HordeKill" | "AtakhanKill" if sou("KillerName") => {
                    let roubo = e["Stolen"].as_str().is_some_and(|x| x.eq_ignore_ascii_case("true")) || e["Stolen"] == true;
                    let grande = matches!(nome, "BaronKill" | "DragonKill");
                    if roubo && r.roubo || r.objetivo && grande {
                        let (p, x) = match (nome, roubo) {
                            ("BaronKill", true) => (5, "Barão roubado"),
                            ("BaronKill", _) => (1, "Barão"),
                            ("DragonKill", true) => (4, if e["DragonType"] == "Elder" { "Ancião roubado" } else { "Dragão roubado" }),
                            ("DragonKill", _) => (1, if e["DragonType"] == "Elder" { "Dragão Ancião" } else { "Dragão" }),
                            ("HeraldKill", _) => (2, "Arauto roubado"),
                            ("AtakhanKill", _) => (4, "Atakhan roubado"),
                            _ => (2, "Larvas roubadas"),
                        };
                        self.poe(t, t, 0, Some((p, x)));
                    }
                }
                "FirstBlood" if r.primeiro && sou("Recipient") => self.poe(t, t, 0, Some((1, "First blood"))),
                _ => {}
            }
        }
        self.visto = max;
        self.acoes.retain(|x| agora - x < 60 * SEG);
        self.abates.retain(|x| agora - x < 90 * SEG);
        if sai.is_none() && self.aberto.as_ref().is_some_and(|a| agora - a.ult > espera(a)) {
            sai = self.fecha();
        }
        sai
    }

    fn poe(&mut self, ini: i64, t: i64, multi: u64, mais: Option<(u8, &'static str)>) {
        let a = self.aberto.get_or_insert(Aberto { ini, ult: t, multi: 0, mais: vec![] });
        a.ini = a.ini.min(ini);
        a.ult = a.ult.max(t);
        a.multi = a.multi.max(multi);
        a.mais.extend(mais.filter(|m| !a.mais.contains(m)));
    }

    /// A partida acabou ou a jogada terminou.
    pub fn fecha(&mut self) -> Option<Lance> {
        let mut a = self.aberto.take()?;
        let m = match a.multi { 0 | 1 => None, 2 => Some("Double kill"), 3 => Some("Triple kill"), 4 => Some("Quadra kill"), _ => Some("Penta kill") };
        a.mais.sort_by_key(|x| std::cmp::Reverse(x.0));
        let l: Vec<&str> = m.into_iter().chain(a.mais.iter().map(|x| x.1)).collect();
        let mut nome = l[0].to_string();
        for (i, x) in l.iter().enumerate().skip(1) {
            nome += if i + 1 == l.len() { " e " } else { ", " };
            nome += &x.to_lowercase();
        }
        if !self.campeao.is_empty() {
            nome += &format!(" de {}", self.campeao);
        }
        Some(Lance { de: a.ini - ANTES, ate: a.ult + DEPOIS, nome })
    }
    pub fn tem_aberto(&self) -> bool {
        self.aberto.is_some()
    }
}

/// Depois de quanto tempo sem nada novo a jogada acabou. A penta aceita mais tempo que as outras.
fn espera(a: &Aberto) -> i64 {
    SEG * if a.multi == 4 { 31 } else { 11 }
}

/// Fala com o jogo. O certificado e feito pela Riot para o proprio PC, por isso so vale neste endereco.
pub fn pede(caminho: &str) -> Option<Value> {
    static A: std::sync::LazyLock<Option<ureq::Agent>> = std::sync::LazyLock::new(|| {
        let t = native_tls::TlsConnector::builder().danger_accept_invalid_certs(true).danger_accept_invalid_hostnames(true).build().ok()?;
        Some(ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(t)).timeout(std::time::Duration::from_millis(1500)).redirects(0).try_proxy_from_env(false).build())
    });
    let r = A.as_ref()?.get(&format!("https://127.0.0.1:2999/liveclientdata/{caminho}")).call().ok()?;
    let mut s = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(r.into_reader(), 4_000_000), &mut s).ok()?;
    serde_json::from_str(&s).ok()
}

/// "Talvez": o jogo ficou barulhento e a pessoa gritou, quase juntos. Para jogos que nao contam o que aconteceu.
#[derive(Default)]
pub struct Talvez {
    ult: i64,
    ate: Option<i64>,
}
impl Talvez {
    /// `jogo` e `mic`: volume de cada quarto de segundo, com a hora.
    pub fn passo(&mut self, agora: i64, jogo: &[(i64, f32)], mic: &[(i64, f32)]) -> Option<Lance> {
        if let Some(t) = self.ate {
            if agora < t + 7 * SEG {
                return None;
            }
            self.ate = None;
            return Some(Lance { de: t - 18 * SEG, ate: t + 6 * SEG, nome: "Talvez".into() });
        }
        // no maximo um a cada minuto e meio
        if agora - self.ult < 90 * SEG || jogo.len() < 80 || mic.len() < 80 {
            return None;
        }
        let alto = |l: &[(i64, f32)], vezes: f32, min: f32| -> Option<i64> {
            let mut v: Vec<f32> = l.iter().map(|x| x.1).collect();
            v.sort_by(f32::total_cmp);
            let normal = v[v.len() * 7 / 10];
            l.iter().rev().take_while(|x| agora - x.0 < 5 * SEG).find(|x| x.1 > min && x.1 > normal * vezes).map(|x| x.0)
        };
        let (a, b) = (alto(jogo, 1.7, 0.03)?, alto(mic, 3.5, 0.05)?);
        if (a - b).abs() > 3 * SEG {
            return None;
        }
        self.ult = agora;
        self.ate = Some(a.max(b));
        None
    }
    /// Um clipe certo acabou de sair: nao precisa de outro do mesmo momento.
    pub fn descansa(&mut self, agora: i64) {
        self.ult = agora;
        self.ate = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn novo() -> Lol {
        let mut l = Lol::default();
        l.jogadores("Krul#BR1", &json!([{"riotIdGameName": "Krul", "team": "ORDER", "championName": "Ahri"}, {"summonerName": "Amigo#1", "team": "ORDER"}, {"riotId": "Rival#2", "team": "CHAOS"}]));
        l
    }
    fn k(id: i64, t: f64, q: &str, aj: &[&str]) -> Value {
        json!({"EventID": id, "EventName": "ChampionKill", "EventTime": t, "KillerName": q, "Assisters": aj, "VictimName": "x"})
    }
    /// Passa segundo a segundo, mostrando so os eventos que ja aconteceram.
    fn roda(l: &mut Lol, evs: &[Value], ate: i64, r: &Regras) -> Vec<Lance> {
        (0..ate).filter_map(|s| {
            let v: Vec<&Value> = evs.iter().filter(|e| e["EventTime"].as_f64().unwrap() <= s as f64).collect();
            l.passo((1000 + s) * SEG, s as f64, &json!({"Events": v}), r)
        }).collect()
    }
    #[test]
    fn sequencia_vira_um_clipe_so() {
        let e = [k(1, 100.0, "Krul", &[]), k(2, 106.0, "KRUL", &[]), json!({"EventID": 3, "EventName": "Multikill", "EventTime": 106.0, "KillerName": "Krul", "KillStreak": 2}),
            k(4, 113.0, "Krul", &[]), json!({"EventID": 5, "EventName": "Multikill", "EventTime": 113.0, "KillerName": "Krul", "KillStreak": 3}),
            json!({"EventID": 6, "EventName": "Ace", "EventTime": 113.0, "Acer": "Krul", "AcingTeam": "ORDER"})];
        let v = roda(&mut novo(), &e, 200, &Regras::default());
        assert_eq!(v, vec![Lance { de: 1090 * SEG, ate: 1118 * SEG, nome: "Triple kill e ace de Ahri".into() }]);
    }
    #[test]
    fn so_o_que_e_meu() {
        let e = [k(1, 10.0, "Amigo", &[]), k(2, 12.0, "Amigo", &[]), json!({"EventID": 3, "EventName": "Multikill", "EventTime": 12.0, "KillerName": "Amigo", "KillStreak": 2}),
            json!({"EventID": 4, "EventName": "Ace", "EventTime": 12.0, "Acer": "Amigo", "AcingTeam": "ORDER"}),
            json!({"EventID": 5, "EventName": "BaronKill", "EventTime": 50.0, "KillerName": "Rival", "Stolen": "True"}),
            json!({"EventID": 6, "EventName": "BaronKill", "EventTime": 60.0, "KillerName": "Krul", "Stolen": "False"}),
            k(7, 80.0, "Rival", &["Krul"]), json!({"EventID": 8, "EventName": "Ace", "EventTime": 81.0, "Acer": "Rival", "AcingTeam": "CHAOS"})];
        assert_eq!(roda(&mut novo(), &e, 150, &Regras::default()), vec![]);
        // com a ajuda no ace do meu time, conta
        let e = [k(1, 10.0, "Amigo", &["Krul"]), json!({"EventID": 2, "EventName": "Ace", "EventTime": 15.0, "Acer": "Amigo", "AcingTeam": "ORDER"})];
        assert_eq!(roda(&mut novo(), &e, 50, &Regras::default())[0].nome, "Ace de Ahri");
    }
    #[test]
    fn roubo_e_escolhas() {
        let e = [json!({"EventID": 1, "EventName": "BaronKill", "EventTime": 60.0, "KillerName": "Krul", "Stolen": "True"}), json!({"EventID": 2, "EventName": "DragonKill", "DragonType": "Elder", "EventTime": 100.0, "KillerName": "Krul", "Stolen": "False"})];
        let n = |r: &Regras| roda(&mut novo(), &e, 150, r).into_iter().map(|x| x.nome).collect::<Vec<_>>();
        assert_eq!(n(&Regras::default()), ["Barão roubado de Ahri"]);
        assert_eq!(n(&Regras { objetivo: true, ..Default::default() }), ["Barão roubado de Ahri", "Dragão Ancião de Ahri"]);
        assert_eq!(n(&Regras { roubo: false, ..Default::default() }).len(), 0);
        assert_eq!(Regras::le(Some(r#"{"multi":4,"ace":false}"#.into())), Regras { multi: 4, ace: false, ..Default::default() });
    }
    #[test]
    fn penta_demorada_e_partida_nova() {
        let mut e = vec![];
        for (n, t) in [100.0, 108.0, 116.0, 124.0, 150.0].iter().enumerate() {
            e.push(k(n as i64 * 2 + 1, *t, "Krul", &[]));
            if n > 0 {
                e.push(json!({"EventID": n * 2 + 2, "EventName": "Multikill", "EventTime": t, "KillerName": "Krul", "KillStreak": n + 1}));
            }
        }
        let mut l = novo();
        let v = roda(&mut l, &e, 200, &Regras::default());
        assert_eq!(v, vec![Lance { de: 1090 * SEG, ate: 1155 * SEG, nome: "Penta kill de Ahri".into() }]);
        // a mesma pessoa entra em outra partida: os numeros comecam de novo
        let e = [k(1, 5.0, "Krul", &[]), k(2, 7.0, "Krul", &[]), json!({"EventID": 3, "EventName": "Multikill", "EventTime": 7.0, "KillerName": "Krul", "KillStreak": 2})];
        assert_eq!(roda(&mut l, &e, 40, &Regras::default())[0].nome, "Double kill de Ahri");
    }
    #[test]
    fn talvez_precisa_dos_dois() {
        let f = |grito: bool, tiro: bool| {
            let mut t = Talvez::default();
            let mut v = vec![];
            for s in 100..300i64 {
                let l = |alto: bool, n: f32| -> Vec<(i64, f32)> { (0..240).map(|i| { let q = s * SEG - (240 - i) * SEG / 4; (q, if alto && (200 * SEG..201 * SEG).contains(&q) { 0.4 } else { n }) }).collect() };
                v.extend(t.passo(s * SEG, &l(tiro, 0.1), &l(grito, 0.01)));
            }
            v
        };
        assert_eq!(f(false, true).len() + f(true, false).len(), 0);
        let v = f(true, true);
        assert!(v.len() == 1 && v[0].de >= 181 * SEG && v[0].ate <= 208 * SEG, "{v:?}");
    }
}
