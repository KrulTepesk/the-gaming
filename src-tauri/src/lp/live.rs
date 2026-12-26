//! Partida atual pela API oficial (SPECTATOR-V5). Só dados públicos que já existiam antes
//! da partida: elo, maestria e jogos recentes. Quem joga oculto segue oculto e nada do que
//! acontece dentro da partida é acompanhado.

use crate::lp::agg::{spell_key, Agg, ROLES};
use crate::lp::app::{good_queue, mine, App, State};
use crate::lp::draft::{foe_notes, games, pct, personal, vals, ByRole};
use crate::lp::local;
use crate::lp::riot::*;
use crate::lp::statics::Static;
use crate::lp::stats::{conf_level, margin};
use crate::lp::util::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Serialize, Clone, Default)]
pub struct Recent {
    champ: String,
    win: bool,
    k: i64,
    d: i64,
    a: i64,
}
#[derive(Serialize, Clone, Default)]
pub struct LivePlayer {
    pub champ: String,
    pub role: String,
    pub ally: bool,
    pub me: bool,
    pub hidden: bool,
    pub name: String,
    pub spells: String,
    pub tier: String,
    pub rank: String,
    pub lp: i64,
    pub w: i64,
    pub l: i64,
    pub mastery: i64,
    pub recent: Vec<Recent>,
    pub loaded: bool,
    #[serde(skip)]
    pub puuid: String,
    #[serde(skip)]
    pub team: i64,
    #[serde(skip)]
    pub champ_id: i64,
}
#[derive(Serialize, Clone, Default)]
pub struct Live {
    pub id: i64,
    pub queue: i64,
    pub players: Vec<LivePlayer>,
    pub loading: bool,
    pub partial: bool, // só o que o jogo informa: a API pública não liberou o resto
    pub unknown: bool, // não deu para saber qual time é o seu
    #[serde(skip)]
    filled: bool, // a busca dos dados pelos nomes já começou
    #[serde(skip)]
    pub gid: i64, // código da partida na API pública
    #[serde(skip)]
    serial: u64, // para a busca saber se ainda é a mesma partida na tela
}
impl Live {
    pub fn new(id: i64) -> Self {
        static N: AtomicU64 = AtomicU64::new(1);
        Live { id, serial: N.fetch_add(1, Ordering::Relaxed), ..Default::default() }
    }
    pub fn me(&self) -> Option<&LivePlayer> {
        self.players.iter().find(|p| p.me)
    }
}

pub fn my_recent(s: &State) -> Vec<Recent> {
    mine(&s.reports, "", true).iter().take(5).map(|x| Recent { champ: x.champ.clone(), win: x.win, k: x.k, d: x.d, a: x.a }).collect()
}

pub fn run(a: &Arc<App>, ctx: &Arc<Ctx>, r: &Arc<Riot>, me: &Account) {
    while !ctx.done() {
        let mut g = r.active(ctx, &me.puuid);
        log(a, &format!("sua conta: {}", r.said()));
        if g.as_ref().is_err_and(|e| e.not_found()) {
            if let Some(o) = active_by_others(a, ctx, r, me) {
                g = Ok(o);
            }
        }
        let mut wait = 20;
        {
            let mut s = a.lock();
            if ctx.done() {
                return;
            }
            s.live_at = now_ms();
            if s.local.is_some() && s.live.as_ref().is_none_or(|l| l.gid == 0) {
                wait = 10; // a partida começou e a Riot ainda não respondeu
            }
            match g {
                Ok(g) => {
                    if s.live.as_ref().is_none_or(|l| l.gid != g.id) {
                        s.live_msg.clear();
                        found(a, &mut s, ctx, r, me, g);
                    }
                }
                Err(e) => {
                    keep_local(a, &mut s, ctx, r, me);
                    let on = s.live.is_some(); // com a partida já na tela, uma falha não apaga nada
                    match e {
                        Fail::Hidden if on => s.live_msg.clear(),
                        Fail::Hidden => s.live_msg = "A Riot está escondendo a sua partida dos apps. Isso acontece com o Modo Streamer ligado. Para ver os dados aqui, desligue no cliente do LoL, em Configurações, Geral, e entre na próxima partida.".into(),
                        Fail::NotFound => s.live_msg.clear(),
                        Fail::Key(_) => {
                            s.live_msg = "Sua chave da Riot não tem acesso à partida atual.".into();
                            wait = 300;
                        }
                        e if !on => s.live_msg = format!("Não consegui consultar a partida agora: {e}. Tento de novo sozinho."),
                        _ => {}
                    }
                }
            }
        }
        if !ctx.wait(secs(wait), Wake::Live) {
            return;
        }
    }
}

/// found troca a tela para a partida que a API pública informou.
fn found(a: &Arc<App>, s: &mut State, ctx: &Arc<Ctx>, r: &Arc<Riot>, me: &Account, g: ActiveGame) {
    if g.map != 11 || !good_queue(g.queue) || g.p.len() != 10 {
        keep_local(a, s, ctx, r, me);
        if s.live.is_none() {
            s.live_msg = "Este modo de jogo não é coberto pelo app.".into();
        }
        return;
    }
    let shown = g.p.iter().filter(|p| !p.puuid.is_empty()).count();
    let mut same = None;
    if let Some(o) = s.live.as_mut().filter(|o| o.gid == 0) {
        if o.filled && o.players.iter().filter(|p| !p.hidden).count() >= shown {
            (o.gid, o.queue) = (g.id, g.queue); // os dados já vieram pelos nomes que o jogo mostra
            return;
        }
        same = Some(o.id); // é a mesma partida que o jogo já tinha informado
    }
    let Some(mut l) = new_live(s, g, me) else { return };
    l.id = same.unwrap_or(l.id);
    fill(a, ctx, r, &l);
    s.live = Some(l);
}

/// keep_local mantém na tela o que o jogo informou quando a API pública não tem a partida,
/// e busca os dados públicos de quem aparece com nome no jogo.
fn keep_local(a: &Arc<App>, s: &mut State, ctx: &Arc<Ctx>, r: &Arc<Riot>, me: &Account) {
    if s.local.is_none() {
        s.live = None;
        return;
    }
    if s.live.is_none() {
        s.live = local::local_live(s);
    }
    let Some(l) = s.live.as_mut().filter(|l| l.gid == 0 && !l.filled) else { return };
    if let Some(p) = l.players.iter_mut().find(|p| p.me) {
        p.puuid = me.puuid.clone();
        p.recent.clear();
        p.loaded = false;
    }
    (l.filled, l.loading) = (true, true);
    fill(a, ctx, r, l);
}

/// log guarda as últimas respostas para o botão "Copiar diagnóstico". Sem nomes nem chave.
fn log(a: &App, t: &str) {
    let mut s = a.lock();
    if s.live_log.last().is_some_and(|x| x.ends_with(t)) {
        s.live_log.pop();
    }
    s.live_log.push(format!("{} {t}", chrono::Local::now().format("%H:%M:%S")));
    if s.live_log.len() > 14 {
        s.live_log.remove(0);
    }
}

/// active_by_others procura a mesma partida pelos outros jogadores dela, quando a consulta
/// pela própria conta volta vazia. Os códigos vêm do cliente e servem só para perguntar à
/// Riot. Quem ela esconde continua escondido: os dados mostrados são os da resposta dela.
fn active_by_others(a: &App, ctx: &Ctx, r: &Riot, me: &Account) -> Option<ActiveGame> {
    {
        let mut s = a.lock();
        if !s.cfg.client || s.local.is_none() || s.live.as_ref().is_some_and(|l| l.gid != 0) || now_ms() - s.asked_others <= 60_000 {
            return None;
        }
        s.asked_others = now_ms();
    }
    let lf = local::lockfile()?;
    let Ok(v) = local::client_get::<Value>(&lf, "/lol-gameflow/v1/session") else {
        log(a, "cliente: não informou a partida");
        return None;
    };
    let ids: Vec<&str> = ["teamOne", "teamTwo"].iter().filter_map(|t| v["gameData"][t].as_array()).flatten().filter_map(|p| p["puuid"].as_str()).collect();
    let mut asked = 0;
    for id in ids {
        if id.len() < 30 || id == me.puuid || id.starts_with("00000000-") {
            continue;
        }
        asked += 1;
        match r.active(ctx, id) {
            Ok(g) if same_game(&a.lock(), &g) => {
                log(a, &format!("outro jogador: 200, na tentativa {asked}"));
                return Some(g);
            }
            x => {
                log(a, &format!("outro jogador: {}", r.said()));
                if x.is_err_and(|e| !e.not_found()) {
                    return None;
                }
            }
        }
    }
    if asked == 0 {
        log(a, "cliente: não informou outros jogadores");
    }
    None
}

/// same_game confere se é a partida que o jogo informou.
fn same_game(s: &State, g: &ActiveGame) -> bool {
    let (Some(l), Some(st)) = (&s.local, &s.st) else { return false };
    g.p.len() == l.len() && g.p.iter().all(|p| st.by_id.get(&p.champ).is_some_and(|k| l.iter().any(|x| x.champ == *k)))
}

fn new_live(s: &State, mut g: ActiveGame, me: &Account) -> Option<Live> {
    let st = s.st.as_ref()?;
    let mut l = Live { queue: g.queue, gid: g.id, loading: true, ..Live::new(g.id) };
    let my_id = format!("{}#{}", me.game_name, me.tag_line).to_lowercase();
    // com o modo streamer ligado, a Riot esconde até você: tenta pelo Riot ID
    let i = g.p.iter().position(|p| p.puuid == me.puuid).or_else(|| g.p.iter().position(|p| p.riot_id.to_lowercase() == my_id));
    let my_team = match i {
        Some(i) => {
            g.p[i].puuid = me.puuid.clone();
            g.p[i].team
        }
        None => {
            l.unknown = true;
            100
        }
    };
    for p in g.p {
        let hidden = p.puuid.is_empty();
        l.players.push(LivePlayer {
            champ: st.by_id.get(&p.champ).cloned().unwrap_or_default(),
            role: if p.s1 == 11 || p.s2 == 11 { "J".into() } else { String::new() }, // Golpear é do caçador
            ally: p.team == my_team,
            me: p.puuid == me.puuid && !hidden,
            hidden,
            loaded: hidden,
            name: if hidden { String::new() } else { p.riot_id },
            spells: spell_key(p.s1, p.s2),
            puuid: p.puuid,
            team: p.team,
            champ_id: p.champ,
            ..Default::default()
        });
    }
    for ally in [true, false] {
        // com dois Golpear no mesmo time, o feitiço não diz mais nada
        if l.players.iter().filter(|p| p.ally == ally && p.role == "J").count() > 1 {
            l.players.iter_mut().filter(|p| p.ally == ally).for_each(|p| p.role.clear());
        }
    }
    fix_roles(st, &s.ag, &mut l);
    if let Some(ps) = &s.local {
        local::use_local(st, &s.ag, ps, &mut l);
    }
    Some(l)
}

/// fix_roles completa as rotas que faltam, um time de cada vez.
pub fn fix_roles(st: &Static, ag: &Agg, l: &mut Live) {
    for ally in [true, false] {
        let ps: Vec<&mut LivePlayer> = l.players.iter_mut().filter(|p| p.ally == ally).collect();
        let (ch, known): (Vec<String>, Vec<String>) = ps.iter().map(|p| (p.champ.clone(), p.role.clone())).unzip();
        for (p, r) in ps.into_iter().zip(assign_roles(st, ag, &ch, &known)) {
            p.role = r;
        }
    }
}

/// fill busca elo, maestria e jogos recentes, começando pelo seu oponente de rota.
fn fill(a: &Arc<App>, ctx: &Arc<Ctx>, r: &Arc<Riot>, l: &Live) {
    let my_role = l.me().map(|p| p.role.clone()).unwrap_or_default();
    let mut order: Vec<(usize, LivePlayer)> = l.players.iter().cloned().enumerate().filter(|(_, p)| !p.hidden).collect();
    order.sort_by_key(|(_, p)| if p.ally { 2 } else { (p.role != my_role) as i32 });
    let (a, ctx, r, serial, flex) = (a.clone(), ctx.clone(), r.clone(), l.serial, l.queue == 440);
    std::thread::spawn(move || {
        a.hold.store(now_s() + 180, Ordering::Relaxed);
        fetch_all(&a, &ctx, &r, serial, flex, order);
        a.hold.store(0, Ordering::Relaxed);
    });
}

fn fetch_all(a: &App, ctx: &Ctx, r: &Riot, serial: u64, flex: bool, mut order: Vec<(usize, LivePlayer)>) {
    // devolve false quando a partida já não é a da tela, e aí não há por que continuar
    let set = |i: usize, f: &dyn Fn(&mut LivePlayer)| match a.lock().live.as_mut().filter(|l| l.serial == serial && !ctx.done()) {
        Some(l) => {
            f(&mut l.players[i]);
            true
        }
        None => false,
    };
    for (i, p) in &mut order {
        if p.puuid.is_empty() {
            // veio do jogo: o Riot ID leva ao código do jogador
            let (name, tag, _) = cut(&p.name, '#');
            p.puuid = r.account(ctx, name, tag).map(|x| x.puuid).unwrap_or_default();
            if p.puuid.is_empty() {
                if !set(*i, &|p| p.loaded = true) {
                    return;
                }
                continue;
            }
        }
        if let Ok(lg) = r.leagues(ctx, &p.puuid) {
            let q = |n: &str| lg.iter().find(|e| e.queue == n);
            if let Some(e) = q("RANKED_SOLO_5x5").or_else(|| q("RANKED_FLEX_SR").filter(|_| flex)) {
                set(*i, &|p| (p.tier, p.rank, p.lp, p.w, p.l) = (e.tier.clone(), e.rank.clone(), e.lp, e.wins, e.losses));
            }
        }
        let m = r.mastery(ctx, &p.puuid, p.champ_id).map(|m| m.points).unwrap_or(0);
        if !set(*i, &|p| p.mastery = m) {
            return;
        }
    }
    let mut seen: BTreeMap<String, Match> = BTreeMap::new();
    for (i, p) in &order {
        if p.me {
            let v = my_recent(&a.lock());
            set(*i, &|p| (p.recent, p.loaded) = (v.clone(), true));
            continue;
        }
        if p.puuid.is_empty() {
            continue;
        }
        for id in r.ids(ctx, false, &p.puuid, "queue=420&start=0&count=5").unwrap_or_default() {
            if !seen.contains_key(&id) {
                let Ok(m) = r.game(ctx, false, &id) else { continue };
                seen.insert(id.clone(), m);
            }
            if let Some(q) = seen[&id].info.p.iter().find(|q| q.puuid == p.puuid && !q.remake) {
                let x = Recent { champ: q.champ.to_lowercase(), win: q.win, k: q.k, d: q.d, a: q.a };
                set(*i, &|p| p.recent.push(x.clone()));
            }
        }
        if !set(*i, &|p| p.loaded = true) {
            return;
        }
    }
    if let Some(l) = a.lock().live.as_mut().filter(|l| l.serial == serial) {
        l.loading = false;
    }
}

/// view é a resposta para a aba Partida.
pub fn view(s: &State) -> Value {
    let (Some(l), Some(st)) = (&s.live, &s.st) else {
        return json!({"live": null, "msg": s.live_msg, "log": s.live_log, "at": s.live_at});
    };
    let at = |ally: bool, r: &str| l.players.iter().rev().find(|p| p.ally == ally && p.role == r);
    let mut lanes = Vec::new();
    for r in ROLES {
        if let (Some(x), Some(y)) = (at(true, r), at(false, r)) {
            let w = s.ag.matchup(r, &x.champ, &y.champ);
            lanes.push(if w.n > 0 { json!({"role": r, "wr": w.rate(), "n": w.n, "margin": margin(w), "conf": conf_level(w)}) } else { json!({"role": r, "wr": 0, "n": 0, "margin": 0, "conf": 0}) });
        }
    }
    let mut tips = Vec::new();
    let mut tip = |text: String, conf: i32| tips.push(json!({"text": text, "conf": conf}));
    if let Some((me, op)) = l.me().and_then(|m| Some((m, &at(false, &m.role)?.champ))) {
        let rs = mine(&s.reports, "", false);
        let (mn, on) = (st.name(&me.champ), st.name(op));
        let w = s.ag.matchup(&me.role, &me.champ, op);
        if w.n >= 8 {
            let (p, m) = (w.rate(), margin(w));
            let t = if p - m > 0.5 {
                format!("{mn} leva vantagem contra {on} no seu elo")
            } else if p + m < 0.5 {
                format!("{mn} sofre contra {on} no seu elo")
            } else {
                format!("{mn} contra {on} está equilibrado no seu elo")
            };
            tip(format!("{t}: {} de vitória em {}, com margem de {}.", pct(p), games(w.n), pct(m)), conf_level(w));
        }
        let w = personal(&rs, &me.role, &me.champ, "");
        if w.n >= 3 {
            tip(format!("Você venceu {} de {} com {mn} nesta rota.", w.w, w.n), conf_level(w));
        }
        let w = personal(&rs, &me.role, "", op);
        if w.n >= 2 {
            tip(format!("Contra {on}, você venceu {} de {}.", w.w, w.n), conf_level(w));
        }
    }
    let foes: ByRole = l.players.iter().filter(|p| !p.ally).map(|p| (p.role.clone(), p.champ.clone())).collect();
    foe_notes(&vals(&foes, st)).into_iter().for_each(|n| tip(n, -1));
    json!({"live": l, "log": s.live_log, "lanes": lanes, "tips": tips, "msg": s.live_msg})
}

/// assign_roles distribui os campeões pelas rotas pela frequência de cada um no elo.
pub fn assign_roles(st: &Static, ag: &Agg, champs: &[String], known: &[String]) -> Vec<String> {
    let n = champs.len();
    let mut out = vec![String::new(); n];
    if n > 5 {
        return out;
    }
    let w: Vec<[f64; 5]> = champs
        .iter()
        .zip(known)
        .map(|(c, k)| {
            let pos = st.champs.get(c).map(|x| x.pos.as_str()).unwrap_or("");
            let cnt: [f64; 5] = std::array::from_fn(|r| 0.02 + ag.champ(ROLES[r], c).n as f64 + pos.find(ROLES[r]).map_or(0.0, |j| 6.0 / (1 + 2 * j) as f64));
            let tot: f64 = cnt.iter().sum();
            std::array::from_fn(|r| (if c.is_empty() { 0.0 } else { (cnt[r] / tot).ln() }) - if !k.is_empty() && k != ROLES[r] { 50.0 } else { 0.0 })
        })
        .collect();
    fn rec(w: &[[f64; 5]], cur: &mut Vec<usize>, s: f64, best: &mut (f64, Vec<usize>)) {
        if cur.len() == w.len() {
            if s > best.0 {
                *best = (s, cur.clone());
            }
            return;
        }
        for r in 0..5 {
            if !cur.contains(&r) {
                let i = cur.len();
                cur.push(r);
                rec(w, cur, s + w[i][r], best);
                cur.pop();
            }
        }
    }
    let mut best = (f64::NEG_INFINITY, vec![]);
    rec(&w, &mut vec![], 0.0, &mut best);
    for (o, r) in out.iter_mut().zip(best.1) {
        *o = ROLES[r].into();
    }
    out
}

/* ---------- textos lidos no print ---------- */

pub fn plain(s: &str) -> String {
    let f = |c: char| match c {
        'Á' | 'Â' | 'Ã' | 'À' => 'A',
        'É' | 'Ê' => 'E',
        'Í' => 'I',
        'Ó' | 'Ô' | 'Õ' => 'O',
        'Ú' | 'Ü' => 'U',
        'Ç' => 'C',
        c => c,
    };
    s.to_uppercase().chars().map(f).filter(|c| c.is_alphanumeric()).collect()
}

fn edit_dist(a: &str, b: &str) -> usize {
    let y: Vec<char> = b.chars().collect();
    let mut p: Vec<usize> = (0..=y.len()).collect();
    for x in a.chars() {
        let mut d = p[0];
        p[0] += 1;
        for (j, c) in y.iter().enumerate() {
            let k = d + (x != *c) as usize;
            d = p[j + 1];
            p[j + 1] = k.min(p[j + 1] + 1).min(p[j] + 1);
        }
    }
    p[y.len()]
}
fn near(a: &str, b: &str) -> bool {
    !a.is_empty() && edit_dist(a, b) <= b.chars().count() / 5
}

const WORDS: [(&str, &str); 14] = [
    ("TOPO", "T"),
    ("TOP", "T"),
    ("SELVA", "J"),
    ("JUNGLE", "J"),
    ("CACADOR", "J"),
    ("MEIO", "M"),
    ("MID", "M"),
    ("MIDDLE", "M"),
    ("INFERIOR", "B"),
    ("ATIRADOR", "B"),
    ("BOT", "B"),
    ("BOTTOM", "B"),
    ("SUPORTE", "S"),
    ("SUPPORT", "S"),
];

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Rows {
    #[serde(deserialize_with = "nz")]
    pub allies: Vec<String>,
    #[serde(deserialize_with = "nz")]
    pub foes: Vec<String>,
    #[serde(deserialize_with = "nz")]
    ally_text: Vec<Option<Vec<String>>>, // linhas lidas ao lado de cada retrato
    #[serde(deserialize_with = "nz")]
    foe_text: Vec<Option<Vec<String>>>,
    sure: bool,
    whole: bool,
}

/// rows junta o que a imagem mostrou com os textos lidos ao lado de cada retrato. Devolve
/// None quando o print não parece uma seleção de campeões.
pub fn rows(st: &Static, ag: &Agg, riot_id: &str, mut q: Rows) -> Option<Value> {
    let names: Vec<(&String, String)> = st.champs.iter().map(|(k, c)| (k, plain(&c.name))).collect();
    let champ_of = |lines: &[String]| {
        lines.iter().find_map(|l| {
            let t = plain(l);
            names.iter().filter(|(_, n)| t.chars().count() >= 2 && near(&t, n)).min_by_key(|(_, n)| edit_dist(&t, n)).map(|(k, _)| k.to_string())
        })
    };
    // retratos e textos que combinam com uma seleção de campeões
    let mut proof = if q.whole { 0 } else { q.allies.iter().chain(&q.foes).filter(|k| !k.is_empty()).count() };
    for (side, text) in [(&mut q.allies, &q.ally_text), (&mut q.foes, &q.foe_text)] {
        for (s, t) in side.iter_mut().zip(text) {
            if let Some(c) = t.as_ref().and_then(|t| champ_of(t)) {
                proof += 1;
                *s = c; // o nome escrito vale mais: a imagem pode estar com skin
            }
        }
    }
    let (mut me, mut known) = (-1, vec![String::new(); 5]);
    let my_name = plain(cut(riot_id, '#').0);
    for (i, t) in q.ally_text.iter().take(5).enumerate() {
        for t in t.iter().flatten().map(|l| plain(l)) {
            if let Some((_, r)) = WORDS.iter().find(|(w, _)| t == *w || w.len() > 4 && near(&t, w)) {
                known[i] = r.to_string();
                proof += 1;
            }
            if my_name.chars().count() >= 3 && near(&t, &my_name) {
                me = i as i32;
                proof += 1;
            }
        }
    }
    // na tela inteira as imagens enganam: se o texto foi lido e não combina, é outro lugar
    if !q.sure && (proof < 3 || q.whole && proof < 5) || q.whole && proof < 3 && !q.ally_text.is_empty() {
        return None;
    }
    let ar = assign_roles(st, ag, &q.allies, &known);
    let fr = assign_roles(st, ag, &q.foes, &vec![String::new(); 5]);
    let map = |r: &[String], c: &[String]| -> ByRole { r.iter().cloned().zip(c.iter().cloned()).filter(|x| !x.1.is_empty()).collect() };
    Some(json!({"proof": proof, "sure": q.sure, "me": me, "allyRows": q.allies, "allies": map(&ar, &q.allies), "foes": map(&fr, &q.foes), "rowRoles": ar, "rolesRead": known}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lp::statics::tests::{numbered, st0};
    fn v(s: &str) -> Vec<String> {
        s.split(',').map(String::from).collect()
    }

    #[test]
    fn rotas_e_nomes() {
        let s = st0();
        let a = Agg::default();
        assert_eq!(assign_roles(&s, &a, &v("jinx,leesin,gangplank,lulu,ahri"), &v(",,,,")), v("B,J,T,S,M"));
        let got = assign_roles(&s, &a, &v(",leesin,,,"), &v("S,,,T,"));
        assert!(got[0] == "S" && got[3] == "T" && got[1] == "J", "{got:?}");
        assert!(near(&plain("SUPORIE"), "SUPORTE") && !near(&plain("Zed"), "ZOE") && !near("VI", "VEX"));
        assert_eq!(plain("Kai'Sa Caçador"), "KAISACACADOR");
    }

    #[test]
    fn proprio_jogador_escondido() {
        let st = numbered();
        let champs = v("gangplank,leesin,ahri,jinx,lulu,aatrox,viego,zed,kaisa,nautilus");
        let p = champs.iter().enumerate().map(|(i, n)| ActivePlayer { team: 100 + 100 * (i as i64 / 5), champ: st.champs[n].id, s1: 4, s2: 14, riot_id: "x".into(), ..Default::default() }).collect();
        let mut g = ActiveGame { id: 1, map: 11, queue: 420, p };
        let me = Account { puuid: "eu".into(), game_name: "Krul".into(), tag_line: "BR1".into() };
        let mut s = State::default();
        s.st = Some(Arc::new(st));
        let l = new_live(&s, g.clone(), &me).unwrap();
        assert!(l.unknown && l.players[0].role == "T" && l.players[9].role == "S" && l.players[0].ally && !l.players[5].ally && l.players[0].hidden);
        g.p[6].riot_id = "krul#br1".into();
        let l = new_live(&s, g, &me).unwrap();
        assert!(!l.unknown && l.players[6].me && l.players[6].ally, "não reconheceu o próprio jogador");
    }

    #[test]
    fn print_com_texto() {
        let st = st0();
        let q = || Rows { allies: v("jinx,,,,"), foes: v(",,,,"), ally_text: vec![Some(v("Jinx,ATIRADOR,Krul")), Some(v("Lee Sin,SELVA")), None, None, None], ..Default::default() };
        let r = rows(&st, &Agg::default(), "Krul#BR1", q()).unwrap();
        assert!(r["me"] == 0 && r["allies"]["B"] == "jinx" && r["allies"]["J"] == "leesin", "{r}");
        assert!(rows(&st, &Agg::default(), "", Rows { ally_text: vec![], ..q() }).is_none(), "um retrato só não prova nada");
    }
}
