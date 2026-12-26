//! Só fala com a API pública oficial (developer.riotgames.com). A leitura local da
//! seleção e da partida fica em local.rs.

use crate::lp::statics::{agent, shop_item, test_base};
use crate::lp::util::*;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    Key(String), // chave recusada, com o motivo
    NotFound,
    Hidden, // 404 com "filtered": a Riot esconde a partida de quem usa o modo streamer
    Cancelled,
    Other(String),
}
impl Fail {
    pub fn not_found(&self) -> bool {
        matches!(self, Fail::NotFound | Fail::Hidden)
    }
    pub fn key(&self) -> bool {
        matches!(self, Fail::Key(_))
    }
}
impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fail::Key(w) => write!(f, "chave recusada pela Riot: {w}"),
            Fail::NotFound => f.write_str("não encontrado"),
            Fail::Hidden => f.write_str("não encontrado: escondido pela Riot"),
            Fail::Cancelled => f.write_str("cancelado"),
            Fail::Other(s) => f.write_str(s),
        }
    }
}
pub type Res<T> = Result<T, Fail>;

pub fn region(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "br1" | "la1" | "la2" | "na1" => "americas",
        "euw1" | "eun1" | "tr1" | "ru" | "me1" => "europe",
        "kr" | "jp1" => "asia",
        "oc1" | "sg2" | "tw2" | "vn2" => "sea",
        _ => return None,
    })
}

/* ---------- limites ---------- */

/// Limiter respeita os limites que a própria Riot informa em cada resposta.
struct Limits {
    limits: Vec<(usize, Duration)>,
    sent: VecDeque<Instant>,
    until: Option<Instant>,
}
pub struct Limiter(Mutex<Limits>);

impl Limiter {
    pub fn new(limits: Vec<(usize, Duration)>) -> Self {
        Limiter(Mutex::new(Limits { limits, sent: VecDeque::new(), until: None }))
    }
    fn learn(&self, h: &str) {
        let v: Vec<(usize, Duration)> = h
            .split(',')
            .filter_map(|p| {
                let (a, b) = p.trim().split_once(':')?;
                let (n, s) = (a.parse::<usize>().ok()?, b.parse::<u64>().ok()?);
                (n > 0 && s > 0).then_some((n, secs(s)))
            })
            .collect();
        if !v.is_empty() {
            lock(&self.0).limits = v;
        }
    }
    fn block(&self, d: Duration) {
        let mut l = lock(&self.0);
        let t = Instant::now() + d;
        if l.until.is_none_or(|u| t > u) {
            l.until = Some(t);
        }
    }
    /// wait segura a chamada até caber no limite. Chamadas de fundo deixam 40% livre.
    pub fn wait(&self, ctx: &Ctx, background: bool) -> bool {
        loop {
            let d = {
                let mut l = lock(&self.0);
                let now = Instant::now();
                let mut d = l.until.map(|u| u.saturating_duration_since(now)).unwrap_or_default();
                let mut longest = Duration::ZERO;
                for &(n, per) in &l.limits {
                    longest = longest.max(per);
                    let max = if background { n * 3 / 5 } else { (n - 1).saturating_sub(n / 20) }.max(1);
                    // a chamada de número "max", contando da mais nova, precisa sair da janela
                    if let Some(i) = l.sent.len().checked_sub(max) {
                        let nth = l.sent[i];
                        if now.duration_since(nth) < per + Duration::from_millis(100) {
                            d = d.max((nth + per + Duration::from_millis(150)).saturating_duration_since(now));
                        }
                    }
                }
                if d.is_zero() {
                    l.sent.push_back(now);
                    while l.sent.front().is_some_and(|&t| now.duration_since(t) > longest + secs(1)) {
                        l.sent.pop_front();
                    }
                    return !ctx.done();
                }
                d
            };
            if !ctx.pause(d.min(secs(2))) {
                return false;
            }
        }
    }
}

/* ---------- consultas ---------- */

pub struct Riot {
    key: String,
    pub platform: String,
    base: Option<String>,
    regional: Limiter,
    plat: Limiter,
    hc: ureq3::Agent,
    said: Mutex<String>, // a resposta da Riot à última consulta de partida, para o diagnóstico
}

/// esc protege um pedaço do endereço: nomes de jogadores têm espaço, acento e barra.
pub fn esc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~$&+=:@".contains(&b) {
            o.push(b as char)
        } else {
            o += &format!("%{b:02X}")
        }
    }
    o
}

impl Riot {
    pub fn new(key: &str, platform: &str) -> Self {
        let l = || Limiter::new(if test_base().is_some() { vec![(400, secs(1))] } else { vec![(20, secs(1)), (100, secs(120))] });
        Riot { key: key.into(), platform: platform.into(), base: test_base().map(String::from), regional: l(), plat: l(), hc: agent(25), said: Mutex::default() }
    }
    #[cfg(test)]
    pub fn at(base: &str) -> Self {
        Riot { base: Some(base.into()), ..Riot::new("k", "br1") }
    }
    pub fn said(&self) -> String {
        lock(&self.said).clone()
    }

    fn get<T: DeserializeOwned>(&self, ctx: &Ctx, regional: bool, bg: bool, path: &str) -> Res<T> {
        let (mut host, lim) = if regional { (region(&self.platform).unwrap_or("americas"), &self.regional) } else { (self.platform.as_str(), &self.plat) };
        if host == "sea" && path.starts_with("/riot/account") {
            host = "asia";
        }
        let url = match &self.base {
            Some(b) => format!("{b}/{host}{path}"),
            None => format!("https://{host}.api.riotgames.com{path}"),
        };
        let mut last = Fail::Cancelled;
        for t in 1..=4u64 {
            if !lim.wait(ctx, bg) {
                return Err(Fail::Cancelled);
            }
            let mut res = match self.hc.get(&url).header("X-Riot-Token", &self.key).call() {
                Ok(r) => r,
                Err(_) => {
                    last = Fail::Other("sem conexão com a Riot".into());
                    if !ctx.pause(secs(t)) {
                        return Err(Fail::Cancelled);
                    }
                    continue;
                }
            };
            let code = res.status().as_u16();
            let head = |r: &ureq3::http::Response<ureq3::Body>, k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            lim.learn(&head(&res, "X-App-Rate-Limit"));
            let retry = head(&res, "Retry-After");
            let mut body = Vec::new();
            let whole = res.body_mut().as_reader().take(40 << 20).read_to_end(&mut body).is_ok();
            if ctx.done() {
                return Err(Fail::Cancelled);
            }
            if path.contains("/spectator/") {
                let mut s = code.to_string();
                if code != 200 {
                    let t = String::from_utf8_lossy(&body);
                    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
                    s = format!("{s} {}", t.chars().take(160).collect::<String>());
                }
                *lock(&self.said) = s;
            }
            match code {
                200 if whole => return serde_json::from_slice(&body).map_err(|e| Fail::Other(format!("a Riot mandou uma resposta que não entendi ({e})"))),
                200 => last = Fail::Other("a resposta da Riot veio cortada".into()),
                401 | 403 => {
                    let m = serde_json::from_slice::<serde_json::Value>(&body).ok().and_then(|v| v["status"]["message"].as_str().map(|s| s.chars().take(60).collect::<String>())).unwrap_or_default();
                    let part: Vec<&str> = path.trim_matches('/').split('/').collect();
                    return Err(Fail::Key(format!("{}, em {}", format!("{code} {m}").trim(), part[1.min(part.len() - 1)])));
                }
                404 => return Err(if String::from_utf8_lossy(&body).to_lowercase().contains("filtered") { Fail::Hidden } else { Fail::NotFound }),
                429 => {
                    let s = retry.parse::<u64>().ok().filter(|&s| s > 0).unwrap_or(5);
                    lim.block(secs(s + 1));
                    last = Fail::Other("limite de consultas atingido".into());
                }
                500.. => {
                    last = Fail::Other(format!("a Riot respondeu com erro {code}"));
                    if !ctx.pause(secs(t * 2)) {
                        return Err(Fail::Cancelled);
                    }
                }
                _ => return Err(Fail::Other(format!("a Riot respondeu com erro {code}"))),
            }
        }
        Err(last)
    }

    pub fn account(&self, c: &Ctx, name: &str, tag: &str) -> Res<Account> {
        self.get(c, true, false, &format!("/riot/account/v1/accounts/by-riot-id/{}/{}", esc(name), esc(tag)))
    }
    pub fn leagues(&self, c: &Ctx, puuid: &str) -> Res<Vec<LeagueEntry>> {
        self.get(c, false, false, &format!("/lol/league/v4/entries/by-puuid/{}", esc(puuid)))
    }
    pub fn ladder(&self, c: &Ctx, tier: &str, div: &str, page: u32) -> Res<Vec<LeagueEntry>> {
        self.get(c, false, true, &format!("/lol/league/v4/entries/RANKED_SOLO_5x5/{tier}/{div}?page={page}"))
    }
    pub fn ids(&self, c: &Ctx, bg: bool, puuid: &str, q: &str) -> Res<Vec<String>> {
        self.get(c, true, bg, &format!("/lol/match/v5/matches/by-puuid/{}/ids?{q}", esc(puuid)))
    }
    pub fn game(&self, c: &Ctx, bg: bool, id: &str) -> Res<Match> {
        self.get(c, true, bg, &format!("/lol/match/v5/matches/{}", esc(id)))
    }
    pub fn timeline(&self, c: &Ctx, bg: bool, id: &str) -> Res<Timeline> {
        self.get(c, true, bg, &format!("/lol/match/v5/matches/{}/timeline", esc(id)))
    }
    pub fn mastery(&self, c: &Ctx, puuid: &str, champ: i64) -> Res<Mastery> {
        self.get(c, false, false, &format!("/lol/champion-mastery/v4/champion-masteries/by-puuid/{}/by-champion/{champ}", esc(puuid)))
    }
    pub fn active(&self, c: &Ctx, puuid: &str) -> Res<ActiveGame> {
        self.get(c, false, false, &format!("/lol/spectator/v5/active-games/by-summoner/{}", esc(puuid)))
    }
}

/* ---------- respostas ---------- */

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Account {
    #[serde(deserialize_with = "txt")]
    pub puuid: String,
    #[serde(deserialize_with = "txt")]
    pub game_name: String,
    #[serde(deserialize_with = "txt")]
    pub tag_line: String,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct LeagueEntry {
    #[serde(rename = "queueType", deserialize_with = "txt")]
    pub queue: String,
    #[serde(deserialize_with = "txt")]
    pub tier: String,
    #[serde(deserialize_with = "txt")]
    pub rank: String,
    #[serde(rename = "leaguePoints", deserialize_with = "int")]
    pub lp: i64,
    #[serde(deserialize_with = "int")]
    pub wins: i64,
    #[serde(deserialize_with = "int")]
    pub losses: i64,
    #[serde(deserialize_with = "txt")]
    pub puuid: String,
    #[serde(deserialize_with = "yes")]
    pub inactive: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Mastery {
    #[serde(rename = "championPoints", deserialize_with = "int")]
    pub points: i64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct ActiveGame {
    #[serde(rename = "gameId", deserialize_with = "int")]
    pub id: i64,
    #[serde(rename = "mapId", deserialize_with = "int")]
    pub map: i64,
    #[serde(rename = "gameQueueConfigId", deserialize_with = "int")]
    pub queue: i64,
    #[serde(rename = "participants", deserialize_with = "nz")]
    pub p: Vec<ActivePlayer>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct ActivePlayer {
    #[serde(deserialize_with = "txt")]
    pub puuid: String, // vazio quando o jogador está oculto
    #[serde(rename = "teamId", deserialize_with = "int")]
    pub team: i64,
    #[serde(rename = "championId", deserialize_with = "int")]
    pub champ: i64,
    #[serde(rename = "spell1Id", deserialize_with = "int")]
    pub s1: i64,
    #[serde(rename = "spell2Id", deserialize_with = "int")]
    pub s2: i64,
    #[serde(rename = "riotId", deserialize_with = "txt")]
    pub riot_id: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Match {
    #[serde(deserialize_with = "nz")]
    pub metadata: Meta,
    #[serde(deserialize_with = "nz")]
    pub info: MatchInfo,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Meta {
    #[serde(rename = "matchId", deserialize_with = "txt")]
    pub id: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MatchInfo {
    #[serde(rename = "gameCreation", deserialize_with = "int")]
    pub creation: i64,
    #[serde(rename = "gameDuration", deserialize_with = "int")]
    pub duration: i64,
    #[serde(rename = "gameVersion", deserialize_with = "txt")]
    pub version: String,
    #[serde(rename = "queueId", deserialize_with = "int")]
    pub queue: i64,
    #[serde(rename = "mapId", deserialize_with = "int")]
    pub map: i64,
    #[serde(deserialize_with = "nz")]
    pub teams: Vec<Team>,
    #[serde(rename = "participants", deserialize_with = "nz")]
    pub p: Vec<Participant>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Team {
    #[serde(deserialize_with = "nz")]
    pub bans: Vec<Ban>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Ban {
    #[serde(rename = "championId", deserialize_with = "int")]
    pub champ: i64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Participant {
    #[serde(deserialize_with = "txt")]
    pub puuid: String,
    #[serde(rename = "participantId", deserialize_with = "int")]
    pub id: i64,
    #[serde(rename = "teamId", deserialize_with = "int")]
    pub team: i64,
    #[serde(rename = "championName", deserialize_with = "txt")]
    pub champ: String,
    #[serde(rename = "teamPosition", deserialize_with = "txt")]
    pub pos: String,
    #[serde(deserialize_with = "yes")]
    pub win: bool,
    #[serde(rename = "kills", deserialize_with = "int")]
    pub k: i64,
    #[serde(rename = "deaths", deserialize_with = "int")]
    pub d: i64,
    #[serde(rename = "assists", deserialize_with = "int")]
    pub a: i64,
    #[serde(rename = "totalMinionsKilled", deserialize_with = "int")]
    pub minions: i64,
    #[serde(rename = "neutralMinionsKilled", deserialize_with = "int")]
    pub neutral: i64,
    #[serde(rename = "visionScore", deserialize_with = "int")]
    pub vision: i64,
    #[serde(rename = "totalDamageDealtToChampions", deserialize_with = "int")]
    pub dmg: i64,
    #[serde(rename = "visionWardsBoughtInGame", deserialize_with = "int")]
    pub pinks: i64,
    #[serde(rename = "summoner1Id", deserialize_with = "int")]
    pub s1: i64,
    #[serde(rename = "summoner2Id", deserialize_with = "int")]
    pub s2: i64,
    #[serde(rename = "gameEndedInEarlySurrender", deserialize_with = "yes")]
    pub remake: bool,
    #[serde(deserialize_with = "int")]
    pub item0: i64,
    #[serde(deserialize_with = "int")]
    pub item1: i64,
    #[serde(deserialize_with = "int")]
    pub item2: i64,
    #[serde(deserialize_with = "int")]
    pub item3: i64,
    #[serde(deserialize_with = "int")]
    pub item4: i64,
    #[serde(deserialize_with = "int")]
    pub item5: i64,
    #[serde(rename = "roleBoundItem", deserialize_with = "int")]
    pub quest: i64, // vaga da missão de rota; no atirador, a bota
    #[serde(rename = "challenges", deserialize_with = "nz")]
    pub ch: Challenges,
    #[serde(deserialize_with = "nz")]
    pub perks: Perks,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Challenges {
    #[serde(rename = "laneMinionsFirst10Minutes", deserialize_with = "flt")]
    pub lane10: f64,
    #[serde(rename = "jungleCsBefore10Minutes", deserialize_with = "flt")]
    pub jg10: f64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Perks {
    #[serde(rename = "statPerks", deserialize_with = "nz")]
    stat: StatPerks,
    #[serde(deserialize_with = "nz")]
    styles: Vec<PerkStyle>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct StatPerks {
    #[serde(deserialize_with = "int")]
    defense: i64,
    #[serde(deserialize_with = "int")]
    flex: i64,
    #[serde(deserialize_with = "int")]
    offense: i64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct PerkStyle {
    #[serde(deserialize_with = "int")]
    style: i64,
    #[serde(rename = "selections", deserialize_with = "nz")]
    sel: Vec<PerkSel>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct PerkSel {
    #[serde(deserialize_with = "int")]
    perk: i64,
}

impl Participant {
    pub fn items(&self) -> [i64; 7] {
        [self.item0, self.item1, self.item2, self.item3, self.item4, self.item5, self.quest].map(shop_item)
    }
    pub fn cs(&self) -> i64 {
        self.minions + self.neutral
    }
    /// runes devolve "estilo,4 runas,estilo2,2 runas,3 fragmentos" ou "".
    pub fn runes(&self) -> String {
        let s = &self.perks.styles;
        if s.len() != 2 || s[0].sel.len() != 4 || s[1].sel.len() != 2 {
            return String::new();
        }
        let mut v = vec![s[0].style];
        v.extend(s[0].sel.iter().map(|x| x.perk));
        let (a, b) = (s[1].sel[0].perk, s[1].sel[1].perk);
        let t = &self.perks.stat;
        v.extend([s[1].style, a.min(b), a.max(b), t.offense, t.flex, t.defense]);
        if v.contains(&0) {
            return String::new();
        }
        v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
    }
}

#[derive(Deserialize, Default, Clone, Copy, Debug)]
#[serde(default)]
pub struct Pt {
    #[serde(deserialize_with = "int")]
    pub x: i64,
    #[serde(deserialize_with = "int")]
    pub y: i64,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Timeline {
    #[serde(deserialize_with = "nz")]
    pub info: TimelineInfo,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TimelineInfo {
    #[serde(deserialize_with = "nz")]
    pub frames: Vec<Frame>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Frame {
    #[serde(rename = "participantFrames", deserialize_with = "nz")]
    pub pf: BTreeMap<String, PFrame>,
    #[serde(deserialize_with = "nz")]
    pub events: Vec<Event>,
}
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(default)]
pub struct PFrame {
    #[serde(rename = "totalGold", deserialize_with = "int")]
    pub gold: i64,
    #[serde(rename = "minionsKilled", deserialize_with = "int")]
    pub minions: i64,
    #[serde(rename = "jungleMinionsKilled", deserialize_with = "int")]
    pub jungle: i64,
    #[serde(rename = "position", deserialize_with = "nz")]
    pub pos: Pt,
}
impl Frame {
    pub fn of(&self, id: i64) -> PFrame {
        self.pf.get(&id.to_string()).copied().unwrap_or_default()
    }
}
#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Event {
    #[serde(rename = "type", deserialize_with = "txt")]
    pub kind: String,
    #[serde(rename = "timestamp", deserialize_with = "int")]
    pub t: i64,
    #[serde(rename = "killerId", deserialize_with = "int")]
    pub killer: i64,
    #[serde(rename = "victimId", deserialize_with = "int")]
    pub victim: i64,
    #[serde(rename = "participantId", deserialize_with = "int")]
    pub part: i64,
    #[serde(rename = "assistingParticipantIds", deserialize_with = "nz")]
    pub assists: Vec<i64>,
    #[serde(rename = "position", deserialize_with = "nz")]
    pub pos: Pt,
    #[serde(rename = "itemId", deserialize_with = "int")]
    pub item: i64,
    #[serde(rename = "beforeId", deserialize_with = "int")]
    pub before: i64,
    #[serde(rename = "killerTeamId", deserialize_with = "int")]
    pub team: i64,
    #[serde(rename = "monsterType", deserialize_with = "txt")]
    pub monster: String,
    #[serde(rename = "shutdownBounty", deserialize_with = "int")]
    pub shutdown: i64,
    #[serde(rename = "skillSlot", deserialize_with = "int")]
    pub skill: i64,
    #[serde(rename = "levelUpType", deserialize_with = "txt")]
    pub level: String,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// Um servidor de mentira que responde o que "f" mandar a cada pedido.
    pub fn serve(f: impl Fn(&str) -> (u16, Vec<u8>) + Send + 'static) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut b = Vec::new();
                let mut c = [0u8; 1024];
                while !b.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut c) {
                        Ok(n) if n > 0 => b.extend_from_slice(&c[..n]),
                        _ => break,
                    }
                }
                let t = String::from_utf8_lossy(&b).to_string();
                let (code, body) = f(t.split(' ').nth(1).unwrap_or(""));
                let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        url
    }

    #[test]
    fn limite_nunca_passa() {
        let per = Duration::from_millis(300);
        let l = Limiter::new(vec![(10, per)]);
        let ctx = Ctx::default();
        let at: Vec<Instant> = (0..40)
            .map(|i| {
                l.wait(&ctx, i % 2 == 0);
                Instant::now()
            })
            .collect();
        for (i, a) in at.iter().enumerate() {
            assert!(at[i..].iter().take_while(|t| t.duration_since(*a) < per).count() <= 10);
        }
    }

    #[test]
    fn partida_escondida() {
        let ctx = Ctx::default();
        let u = serve(|p| (404, if p.contains("oculto") { r#"{"message":"Not Found","implementationDetails":"filtered"}"# } else { r#"{"message":"Data not found - spectator game info isn't found"}"# }.into()));
        let r = Riot::at(&u);
        assert_eq!(r.active(&ctx, "oculto").err(), Some(Fail::Hidden));
        assert_eq!(r.active(&ctx, "x").err(), Some(Fail::NotFound));
        assert!(r.said().starts_with("404 {"));
    }

    #[test]
    fn bota_da_missao_e_item_evoluido() {
        let p: Participant = serde_json::from_str(r#"{"item0":3031,"item1":3042,"roleBoundItem":3172,"kills":2.0}"#).unwrap();
        assert!(p.items()[1] == 3004 && p.items()[6] == 3006 && p.k == 2);
    }

    #[test]
    fn nomes_no_endereco() {
        assert_eq!(esc("João/2 #"), "Jo%C3%A3o%2F2%20%23");
    }
}
