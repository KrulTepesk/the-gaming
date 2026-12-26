//! Reconhecimento automático, sempre só leitura e só neste computador:
//!
//!   - Partida em andamento: Live Client Data API, a API local oficial do jogo
//!     (developer.riotgames.com/docs/lol). Lê uma vez os campeões, times, rotas e
//!     feitiços, tudo o que a tela de carregamento já mostra. Placar, itens, ouro,
//!     tempos e eventos não são lidos.
//!   - Seleção de campeões: API do cliente (LCU). A Riot não dá suporte oficial a ela e
//!     pede que o app registrado diga quais endereços usa, então vem desligada. Só lê
//!     GET /lol-champ-select/v1/session, ignorando nomes de jogadores, e, para saber qual
//!     é a sua conta, /lol-summoner/v1/current-summoner e /riotclient/region-locale.
//!
//! Nada é enviado ao cliente ou ao jogo: não escolhe, não bane e não aceita fila.

use crate::lp::agg::{pos_letter, spell_key, Agg};
use crate::lp::app::{App, State};
use crate::lp::draft::ByRole;
use crate::lp::live::{assign_roles, fix_roles, my_recent, Live, LivePlayer};
use crate::lp::riot::Fail;
use crate::lp::statics::Static;
use crate::lp::util::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// local_get fala só com este computador. Os dois servidores locais usam certificado
/// próprio, sem autoridade reconhecida; por isso o endereço é fixo e não há redirecionamento.
fn local_get<T: DeserializeOwned>(port: &str, path: &str, pass: &str) -> Result<T, Fail> {
    static A: OnceLock<ureq3::Agent> = OnceLock::new();
    let a = A.get_or_init(|| {
        use ureq3::tls::{TlsConfig, TlsProvider};
        ureq3::Agent::config_builder()
            .timeout_global(Some(secs(2)))
            .timeout_connect(Some(secs(1)))
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).disable_verification(true).build())
            .build()
            .new_agent()
    });
    let no = |_| Fail::Other("sem resposta".into());
    let port: u16 = port.parse().map_err(|_| Fail::NotFound)?;
    let mut q = a.get(format!("https://127.0.0.1:{port}{path}"));
    if !pass.is_empty() {
        use base64::Engine;
        q = q.header("Authorization", format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("riot:{pass}"))));
    }
    let mut res = q.call().map_err(no)?;
    if res.status().as_u16() != 200 {
        return Err(Fail::NotFound);
    }
    let mut b = Vec::new();
    res.body_mut().as_reader().take(8 << 20).read_to_end(&mut b).map_err(|_| Fail::Other("resposta cortada".into()))?;
    serde_json::from_slice(&b).map_err(|e| Fail::Other(e.to_string()))
}

/* ---------- partida em andamento ---------- */

fn game_get<T: DeserializeOwned>(what: &str) -> Result<T, Fail> {
    local_get("2999", &format!("/liveclientdata/{what}"), "")
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct LocalPlayer {
    pub champ: String,
    team: String,
    role: String,
    name: String, // Nome#TAG, só de quem o próprio jogo mostra
    spells: (i64, i64),
    me: bool,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Raw {
    #[serde(rename = "rawChampionName", deserialize_with = "txt")]
    champ: String,
    #[serde(rename = "championName", deserialize_with = "txt")]
    shown: String,
    #[serde(rename = "riotIdGameName", deserialize_with = "txt")]
    game: String,
    #[serde(rename = "riotIdTagLine", deserialize_with = "txt")]
    tag: String,
    #[serde(rename = "isBot", deserialize_with = "yes")]
    bot: bool,
    #[serde(deserialize_with = "txt")]
    team: String,
    #[serde(rename = "position", deserialize_with = "txt")]
    pos: String,
    #[serde(rename = "riotId", deserialize_with = "txt")]
    riot_id: String,
    #[serde(rename = "summonerName", deserialize_with = "txt")]
    old_name: String,
    #[serde(rename = "summonerSpells", deserialize_with = "nz")]
    spells: Spells,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Spells {
    #[serde(rename = "summonerSpellOne", deserialize_with = "nz")]
    one: Spell,
    #[serde(rename = "summonerSpellTwo", deserialize_with = "nz")]
    two: Spell,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Spell {
    #[serde(rename = "rawDisplayName", deserialize_with = "txt")]
    raw: String,
}

fn same(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Raw {
    /// visible devolve o Riot ID que o jogo mostra, ou "" quando o jogador está oculto.
    fn visible(&self, champ: &str) -> String {
        let (mut n, mut t) = (self.game.trim(), self.tag.trim());
        if n.is_empty() || t.is_empty() {
            let (a, b, _) = cut(&self.riot_id, '#');
            (n, t) = (a.trim(), b.trim());
        }
        if n.is_empty() || t.is_empty() || self.bot || same(n, &self.shown) || same(n, champ) {
            return String::new();
        }
        format!("{n}#{t}")
    }
}

fn spell_id(raw: &str) -> i64 {
    let s = raw.to_lowercase();
    let ids = [("boost", 1), ("exhaust", 3), ("flash", 4), ("haste", 6), ("heal", 7), ("smite", 11), ("teleport", 12), ("dot", 14), ("barrier", 21)];
    ids.iter().find(|(k, _)| s.contains(&format!("summoner{k}"))).map_or(0, |x| x.1)
}

/// local_players traduz a lista do jogo. names são os jeitos de reconhecer o próprio
/// jogador. Quem usa o modo streamer aparece no jogo com o nome do campeão, e fica oculto
/// aqui também: nenhum dado dessa pessoa é buscado.
fn local_players(raw: &[Raw], names: &[&str], my_champ: &str, known: impl Fn(&str) -> bool) -> Option<Vec<LocalPlayer>> {
    if raw.len() != 10 {
        return None;
    }
    let mut out = Vec::new();
    for p in raw {
        let k = p.champ.rsplit('_').next().unwrap_or("").to_lowercase();
        if !known(&k) {
            return None;
        }
        out.push(LocalPlayer { name: p.visible(&k), champ: k, team: p.team.clone(), role: pos_letter(&p.pos.to_uppercase()).into(), spells: (spell_id(&p.spells.one.raw), spell_id(&p.spells.two.raw)), me: false });
    }
    let me = raw.iter().position(|p| names.iter().any(|n| same(&p.riot_id, n) || same(&p.old_name, n)));
    // nome escondido: vale o campeão travado na seleção
    if let Some(i) = me.or_else(|| out.iter().position(|p| !my_champ.is_empty() && p.champ == my_champ)) {
        out[i].me = true;
    }
    Some(out)
}

pub fn run_game(a: &Arc<App>) {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Stats {
        #[serde(rename = "mapNumber", deserialize_with = "int")]
        map: i64,
    }
    let mut wait = 4;
    loop {
        std::thread::sleep(secs(wait));
        let (off, have, st, id, mine) = {
            let s = a.lock();
            let picked = s.sel.as_ref().filter(|x| x.locked && !x.mine.is_empty()).map(|x| x.mine.clone());
            (s.cfg.no_live, s.local.is_some(), s.st.clone(), s.cfg.riot_id.clone(), picked.unwrap_or_else(|| s.last_pick.clone()))
        };
        wait = if have { 8 } else { 4 }; // com o jogo aberto, só confere se ele continua
        let Some(st) = st else { continue };
        let name = if off { Err(Fail::NotFound) } else { game_get::<String>("activeplayername") };
        // lê a lista uma vez só; depois confere apenas se a partida continua
        let ps = name.as_ref().ok().filter(|_| !have).and_then(|n| {
            let g: Stats = game_get("gamestats").ok()?;
            let raw: Vec<Raw> = if g.map == 11 { game_get("playerlist").ok()? } else { return None };
            local_players(&raw, &[n, &id], &mine, |k| st.champs.contains_key(k))
        });
        let wake = ps.is_some();
        if let (true, true, Ok(n)) = (wake, id.is_empty(), &name) {
            if n.contains('#') {
                use_account(a, n, "", false); // o próprio jogo já diz quem é você
            }
        }
        let mut s = a.lock();
        if name.is_err() && have {
            (s.local, s.ended) = (None, now_ms());
            s.last_pick.clear();
            if let Some(c) = &s.ctx {
                c.poke(Wake::Sync);
            }
            if s.live.as_ref().is_some_and(|l| l.gid == 0) {
                s.live = None;
            }
        } else if wake {
            s.local = ps;
        }
        if s.local.is_some() && s.live.is_none() {
            s.live = local_live(&s);
        }
        if wake {
            if let Some(l) = &s.live {
                a.notify(&s, "Partida reconhecida".into(), live_title(&st, l), "live".into());
            }
            if let Some(c) = &s.ctx {
                c.poke(Wake::Live);
            }
        }
    }
}

/// local_live monta a partida só com o que o jogo informou.
pub fn local_live(s: &State) -> Option<Live> {
    let (ps, st) = (s.local.as_ref()?, s.st.as_ref()?);
    let mut l = Live::new(now_ms());
    l.partial = true;
    let mine = ps.iter().find(|p| p.me).map(|p| p.team.clone());
    l.unknown = mine.is_none();
    let mine = mine.unwrap_or_else(|| "ORDER".into());
    for p in ps {
        let mut q = LivePlayer {
            champ: p.champ.clone(),
            role: p.role.clone(),
            ally: p.team == mine,
            me: p.me,
            spells: spell_key(p.spells.0, p.spells.1),
            hidden: !p.me && p.name.is_empty(),
            name: p.name.clone(),
            champ_id: st.champs.get(&p.champ).map_or(0, |c| c.id),
            ..Default::default()
        };
        q.loaded = q.hidden || p.me || s.key.is_empty();
        if p.me {
            q.name = s.cfg.riot_id.clone();
            q.recent = my_recent(s);
            if let Some(e) = s.leagues.iter().find(|e| e.queue == "RANKED_SOLO_5x5") {
                (q.tier, q.rank, q.lp, q.w, q.l) = (e.tier.clone(), e.rank.clone(), e.lp, e.wins, e.losses);
            }
        }
        l.players.push(q);
    }
    fix_roles(st, &s.ag, &mut l);
    Some(l)
}

/// use_local passa para a partida da API as rotas certas e o próprio jogador, que o jogo
/// sabe mesmo com o modo streamer ligado.
pub fn use_local(st: &Static, ag: &Agg, ps: &[LocalPlayer], l: &mut Live) {
    // time e campeão: em alguns modos o mesmo campeão aparece dos dois lados
    let of = |p: &LivePlayer| ps.iter().find(|q| q.champ == p.champ && (q.team == "CHAOS") == (p.team == 200));
    let Some(found) = l.players.iter().map(of).collect::<Option<Vec<&LocalPlayer>>>() else { return }; // é outra partida
    let mine = ps.iter().find(|p| p.me).map(|p| &p.team);
    for (p, q) in l.players.iter_mut().zip(found) {
        p.role = q.role.clone();
        if let Some(t) = mine {
            (p.ally, p.me) = (q.team == *t, q.me);
        }
    }
    if mine.is_some() {
        l.unknown = false;
    }
    fix_roles(st, ag, l);
}

/// live_title resume a partida em uma frase.
fn live_title(st: &Static, l: &Live) -> String {
    let Some(p) = l.me() else { return "Clique para ver os campeões e as rotas.".into() };
    let role = match p.role.as_str() {
        "T" => "topo",
        "J" => "selva",
        "M" => "meio",
        "B" => "atirador",
        _ => "suporte",
    };
    let foe = l.players.iter().find(|q| !q.ally && q.role == p.role).map(|q| format!(", contra {}", st.name(&q.champ))).unwrap_or_default();
    format!("Você está de {}, {role}{foe}. Clique para ver runas e os dados de cada um.", st.name(&p.champ))
}

/* ---------- seleção de campeões ---------- */

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
pub struct Select {
    id: i64,
    rev: i64,
    role: String,
    pub mine: String, // o seu campeão, marcado ou travado
    pub locked: bool,
    allies: ByRole,
    foes: ByRole,
    bans: Vec<String>,
}

// só os campos usados: nomes e códigos de jogadores ficam de fora
#[derive(Deserialize, Default)]
#[serde(default)]
struct SelRaw {
    #[serde(rename = "localPlayerCellId", deserialize_with = "int")]
    me: i64,
    #[serde(rename = "myTeam", deserialize_with = "nz")]
    mine: Vec<Cell>,
    #[serde(rename = "theirTeam", deserialize_with = "nz")]
    their: Vec<Cell>,
    #[serde(rename = "actions", deserialize_with = "nz")]
    acts: Vec<Vec<Act>>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Cell {
    #[serde(rename = "cellId", deserialize_with = "int")]
    cell: i64,
    #[serde(rename = "championId", deserialize_with = "int")]
    champ: i64,
    #[serde(rename = "championPickIntent", deserialize_with = "int")]
    intent: i64,
    #[serde(rename = "assignedPosition", deserialize_with = "txt")]
    pos: String,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Act {
    #[serde(rename = "actorCellId", deserialize_with = "int")]
    cell: i64,
    #[serde(rename = "championId", deserialize_with = "int")]
    champ: i64,
    #[serde(rename = "type", deserialize_with = "txt")]
    kind: String,
    #[serde(rename = "completed", deserialize_with = "yes")]
    done: bool,
}

/// read_select traduz a seleção do cliente para o draft do app.
fn read_select(st: &Static, ag: &Agg, s: &SelRaw) -> Select {
    let key = |id: i64| st.by_id.get(&id).cloned().unwrap_or_default();
    let mut out = Select::default();
    let mut locked = HashSet::new();
    for x in s.acts.iter().flatten().filter(|x| x.done) {
        let k = key(x.champ);
        if k.is_empty() {
            continue;
        }
        if x.kind == "ban" && out.bans.len() < 10 {
            out.bans.push(k);
        } else if x.kind == "pick" {
            locked.insert(x.cell);
        }
    }
    for (cells, ally) in [(&s.mine, true), (&s.their, false)] {
        let (mut ch, mut known) = (Vec::new(), Vec::new());
        for c in cells {
            let mut k = key(c.champ);
            if k.is_empty() {
                k = key(c.intent); // o que o aliado mostrou que quer, também visível no cliente
            }
            let r = pos_letter(&c.pos.to_uppercase()).to_string();
            if c.cell == s.me {
                (out.role, out.mine, out.locked) = (r.clone(), k.clone(), locked.contains(&c.cell));
            }
            ch.push(k);
            known.push(r);
        }
        if ch.len() > 5 {
            continue;
        }
        for ((r, k), c) in assign_roles(st, ag, &ch, &known).into_iter().zip(ch).zip(cells) {
            if k.is_empty() {
                continue;
            }
            if c.cell == s.me && out.role.is_empty() {
                out.role = r.clone();
            }
            if ally {
                out.allies.insert(r, k);
            } else {
                out.foes.insert(r, k);
            }
        }
    }
    if !out.mine.is_empty() && !out.locked {
        out.allies.retain(|_, k| *k != out.mine); // enquanto só está marcado, continua valendo comparar opções
    }
    out
}

fn lol_dirs() -> Vec<PathBuf> {
    if let Some(d) = std::env::var_os("TG_LOL_CLIENTE") {
        return vec![d.into()];
    }
    let mut out = Vec::new();
    if let Some(pd) = std::env::var_os("ProgramData") {
        let f = PathBuf::from(pd).join("Riot Games/Metadata/league_of_legends.live/league_of_legends.live.product_settings.yaml");
        for l in std::fs::read_to_string(f).unwrap_or_default().lines() {
            if let Some(("product_install_full_path", v)) = l.split_once(':').map(|(k, v)| (k.trim(), v)) {
                out.push(v.trim().trim_matches(['"', '\'']).into());
            }
        }
    }
    out.extend(["C", "D", "E", "F"].map(|d| PathBuf::from(format!("{d}:\\Riot Games\\League of Legends"))));
    out
}

pub struct Lockfile {
    port: String,
    pass: String,
}
pub fn lockfile() -> Option<Lockfile> {
    lol_dirs().iter().find_map(|d| {
        // LeagueClient:processo:porta:senha:https
        let t = std::fs::read_to_string(d.join("lockfile")).ok()?;
        let p: Vec<&str> = t.trim().split(':').collect();
        (p.len() == 5 && p[4] == "https").then(|| Lockfile { port: p[2].into(), pass: p[3].into() })
    })
}
pub fn client_get<T: DeserializeOwned>(l: &Lockfile, path: &str) -> Result<T, Fail> {
    local_get(&l.port, path, &l.pass)
}

fn platform(region: &str) -> &'static str {
    match region {
        "BR" => "br1",
        "LA1" | "LAN" => "la1",
        "LA2" | "LAS" => "la2",
        "NA" => "na1",
        "EUW" => "euw1",
        "EUNE" | "EUN" => "eun1",
        "TR" => "tr1",
        "RU" => "ru",
        "ME" | "ME1" => "me1",
        "KR" => "kr",
        "JP" => "jp1",
        "OC1" | "OCE" => "oc1",
        "SG" | "SG2" => "sg2",
        "TW" | "TW2" => "tw2",
        "VN" | "VN2" => "vn2",
        _ => "",
    }
}

/// client_account pergunta ao cliente qual conta está logada.
fn client_account(l: &Lockfile) -> Option<(String, &'static str)> {
    let v: serde_json::Value = client_get(l, "/lol-summoner/v1/current-summoner").ok()?;
    let (n, t) = (v["gameName"].as_str().unwrap_or(""), v["tagLine"].as_str().unwrap_or(""));
    if n.is_empty() || t.is_empty() {
        return None;
    }
    let rg: serde_json::Value = client_get(l, "/riotclient/region-locale").unwrap_or_default();
    Some((format!("{n}#{t}"), platform(&rg["region"].as_str().unwrap_or("").to_uppercase())))
}

/// use_account passa a usar a conta encontrada. Uma conta que a pessoa digitou só é
/// trocada quando ela pede (force).
fn use_account(a: &Arc<App>, id: &str, platform: &str, force: bool) {
    let mut s = a.lock();
    let is_same = s.cfg.riot_id.to_lowercase() == id.to_lowercase() && (platform.is_empty() || platform == s.cfg.platform);
    if !s.cfg.riot_id.is_empty() && !s.cfg.auto_id && !force && !is_same {
        return;
    }
    let changed = !is_same || !s.cfg.auto_id;
    s.cfg.auto_id = true;
    if !is_same {
        s.cfg.riot_id = id.into();
        if !platform.is_empty() {
            s.cfg.platform = platform.into();
        }
    }
    if changed {
        let _ = a.save_config(&s);
    }
    drop(s);
    if !is_same {
        a.restart();
    }
}

/// detect procura a conta no cliente aberto, a pedido da pessoa.
pub fn detect(a: &Arc<App>) -> Result<String, &'static str> {
    let l = lockfile().ok_or("Não encontrei o cliente do LoL. Abra o LoL, entre na sua conta e tente de novo.")?;
    let (id, pf) = client_account(&l).ok_or("O cliente do LoL está aberto, mas ainda não informou a conta. Espere ele terminar de carregar e tente de novo.")?;
    use_account(a, &id, pf, true);
    Ok(id)
}

pub fn run_select(a: &Arc<App>) {
    let (mut wait, mut asked, mut asked_port) = (1, 0, String::new());
    loop {
        std::thread::sleep(Duration::from_secs(wait));
        wait = 3;
        let on = {
            let s = a.lock();
            s.cfg.client && s.st.is_some()
        };
        let mut state = "";
        let mut raw: Option<SelRaw> = None;
        if on {
            state = "off";
            if let Some(l) = lockfile() {
                match client_get(&l, "/lol-champ-select/v1/session") {
                    Ok(r) => (state, raw) = ("on", Some(r)),
                    Err(Fail::NotFound) => {
                        state = "on";
                        if l.port != asked_port || now_ms() - asked > 60_000 {
                            if let Some((id, pf)) = client_account(&l) {
                                (asked_port, asked) = (l.port.clone(), now_ms());
                                use_account(a, &id, pf, false);
                            }
                        }
                    }
                    Err(_) => {}
                }
            }
        }
        let mut s = a.lock();
        s.client_st = state;
        let (Some(raw), Some(st)) = (raw, s.st.clone()) else {
            s.sel = None;
            continue;
        };
        wait = 1;
        let mut n = read_select(&st, &s.ag, &raw);
        (n.id, n.rev) = s.sel.as_ref().map_or((now_ms(), 0), |o| (o.id, o.rev));
        if n.locked {
            s.last_pick = n.mine.clone();
        }
        if s.sel.as_ref() != Some(&n) {
            n.rev += 1;
        }
        s.sel = Some(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lp::statics::tests::numbered;
    use serde_json::json;

    #[test]
    fn selecao_do_cliente() {
        let st = numbered();
        let id = |k: &str| st.champs[k].id;
        let mut j = json!({"localPlayerCellId": 2,
            "myTeam": [
                {"cellId": 0, "championId": id("leesin"), "assignedPosition": "jungle", "gameName": "Fulano"},
                {"cellId": 1, "championId": 0, "championPickIntent": id("ahri"), "assignedPosition": "middle"},
                {"cellId": 2, "championId": id("gangplank"), "assignedPosition": "top"}],
            "theirTeam": [{"cellId": 5, "championId": id("aatrox"), "assignedPosition": ""}],
            "actions": [[{"actorCellId": 0, "championId": id("zed"), "type": "ban", "completed": true}],
                [{"actorCellId": 2, "championId": id("gangplank"), "type": "pick", "completed": false}]]});
        let read = |j: &serde_json::Value| read_select(&st, &Agg::default(), &serde_json::from_value(j.clone()).unwrap());
        let x = read(&j);
        assert!(x.role == "T" && x.mine == "gangplank" && !x.locked && x.allies["J"] == "leesin" && x.allies["M"] == "ahri" && !x.allies.contains_key("T") && x.foes.len() == 1 && x.bans == ["zed"], "{x:?}");
        j["actions"][1][0]["completed"] = true.into();
        let x = read(&j);
        assert!(x.locked && x.allies["T"] == "gangplank", "{x:?}");
    }

    #[test]
    fn jogadores_do_jogo() {
        let ch = ["Gangplank", "LeeSin", "Ahri", "Jinx", "Lulu", "Aatrox", "Viego", "Zed", "Kaisa", "Nautilus"];
        let pos = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
        let mut raw: Vec<Raw> = (0..10)
            .map(|i| {
                serde_json::from_value(json!({"rawChampionName": format!("game_character_displayname_{}", ch[i]), "team": (["ORDER", "CHAOS"][i / 5]), "position": (pos[i % 5]), "riotId": format!("Outro#{}", ch[i]),
                    "summonerSpells": {"summonerSpellOne": {"rawDisplayName": "GeneratedTip_SummonerSpell_SummonerFlash_DisplayName"}}}))
                .unwrap()
            })
            .collect();
        raw[0].riot_id = "Krul#BR1".into();
        let ps = local_players(&raw, &["krul#br1"], "", |_| true).unwrap();
        assert!(ps.len() == 10 && ps[0].me && ps[1].role == "J" && ps[0].spells.0 == 4 && ps[5].team == "CHAOS", "{ps:?}");
        raw[0].riot_id = "Gangplank".into(); // modo streamer: só o campeão travado diz quem é você
        assert!(local_players(&raw, &["krul#br1"], "gangplank", |_| true).unwrap()[0].me);
        assert!(local_players(&raw, &[""], "", |_| true).unwrap().iter().all(|p| !p.me));
    }

    #[test]
    fn nome_visivel() {
        for (j, want) in [
            (json!({"riotIdGameName": "Fulano", "riotIdTagLine": "BR1", "championName": "Kayle"}), "Fulano#BR1"),
            (json!({"riotId": "Fulano#BR1", "championName": "Kayle"}), "Fulano#BR1"),
            (json!({"riotId": "Kayle", "championName": "Kayle"}), ""),
            (json!({"riotIdGameName": "Kayle", "riotIdTagLine": "BR1", "championName": "Kayle"}), ""),
            (json!({"riotIdGameName": "Fulano", "riotIdTagLine": "BR1", "isBot": true}), ""),
            (json!({}), ""),
        ] {
            assert_eq!(serde_json::from_value::<Raw>(j.clone()).unwrap().visible("kayle"), want, "{j}");
        }
    }
}
