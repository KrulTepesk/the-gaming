//! O estado do app e as tarefas de fundo: ler as suas partidas e juntar as do elo.

use crate::lp::agg::{save_packed, Agg};
use crate::lp::draft::ByRole;
use crate::lp::evolve::{note_lp, Goal, Lp};
use crate::lp::live::{self, Live};
use crate::lp::local::{self, LocalPlayer, Select};
use crate::lp::model::{guess_model, train, Model, MIN_DRAFTS};
use crate::lp::os;
use crate::lp::report::{build_report, Report, REPORT_VERSION};
use crate::lp::riot::*;
use crate::lp::server;
use crate::lp::statics::{self, Static};
use crate::lp::util::*;
use crate::lp::vision::Vision;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub riot_id: String,
    pub platform: String,
    #[serde(rename = "key")]
    pub key_enc: String,
    #[serde(deserialize_with = "nz")]
    pub tiers: Vec<String>,
    pub collect: bool,
    #[serde(deserialize_with = "nz")]
    pub styles: ByRole, // por rota: letra de traço ou "champ:nome"
    #[serde(deserialize_with = "nz")]
    pub notes: BTreeMap<String, String>,
    pub auto_id: bool, // conta descoberta pelo app, que acompanha o cliente
    pub goal: Goal,    // o erro que a pessoa está tentando eliminar
    pub no_tray: bool, // fechar a janela fecha o app
    pub no_notify: bool,
    pub no_live: bool, // não reconhecer a partida pela API local do jogo
    pub client: bool,  // ler a seleção de campeões do cliente
    #[serde(deserialize_with = "nz")]
    pub ui: BTreeMap<String, String>, // rota escolhida e outras lembranças da janela
}
impl Default for Config {
    fn default() -> Self {
        let sty = [("T", "champ:gangplank"), ("J", ""), ("M", ""), ("B", "h"), ("S", "p")];
        Config {
            riot_id: String::new(),
            platform: "br1".into(),
            key_enc: String::new(),
            tiers: vec!["EMERALD".into(), "DIAMOND".into()],
            collect: true,
            styles: sty.map(|(a, b)| (a.to_string(), b.to_string())).into(),
            notes: BTreeMap::new(),
            auto_id: false,
            goal: Goal::default(),
            no_tray: false,
            no_notify: false,
            no_live: false,
            client: false,
            ui: BTreeMap::new(),
        }
    }
}

#[derive(Default)]
pub struct State {
    pub cfg: Config,
    pub key: String,
    pub st: Option<Arc<Static>>,
    pub ag: Agg,
    pub reports: BTreeMap<String, Report>,
    skip: BTreeSet<String>, // partidas suas que não servem (remake, outro mapa)
    pub me: Account,
    pub leagues: Vec<LeagueEntry>,
    pub st_err: String,
    pub err: String,
    pub key_bad: bool,
    pub sync: (usize, usize), // lidas, total
    dirty: bool,
    pub can_read: bool, // a leitura de print está pronta para usar
    pub live: Option<Live>,
    pub live_msg: String,
    pub live_at: i64, // última resposta sobre a partida atual
    pub live_log: Vec<String>,
    pub asked_others: i64,
    pub local: Option<Vec<LocalPlayer>>, // o que a API local do jogo informou
    pub sel: Option<Select>,             // seleção de campeões em andamento
    pub last_pick: String,               // o campeão travado na última seleção
    pub client_st: &'static str,
    pub model: Model,
    fitted: usize,           // partidas usadas no último ajuste
    pub viewed: Vec<String>, // últimos campeões abertos em Runas e build
    pub ctx: Option<Arc<Ctx>>,
    pub lps: Vec<Lp>,
    mdir: PathBuf,                // pasta das suas partidas
    pub ended: i64,               // quando a última partida acabou
    flop: BTreeMap<String, i32>,  // vezes que a Riot falhou em cada partida; na terceira, espera meia hora
    flop_at: i64,
    older: bool,       // as partidas mais antigas já foram lidas
    synced: bool,      // a primeira leitura das suas partidas terminou
    pub fresh: String, // partida que acabou de entrar: a janela mostra o resumo
    pub nav: String,   // o que abrir quando a pessoa clica em um aviso
}

pub struct App {
    s: Mutex<State>,
    saving: Mutex<i64>,                    // quando gravou a estatística pela última vez
    vis: Mutex<Option<(Arc<Vision>, i64)>>, // só ocupa memória perto de quando é usado
    pub dir: PathBuf,
    pub hold: AtomicI64, // até quando a coleta de fundo espera
    recheck: Duration,
}

const WANT: usize = 100;

pub fn good_queue(q: i64) -> bool {
    matches!(q, 400 | 420 | 430 | 440 | 480 | 490)
}

/// mine devolve suas partidas, da mais nova para a mais velha.
pub fn mine<'a>(reports: &'a BTreeMap<String, Report>, role: &str, ranked: bool) -> Vec<&'a Report> {
    let mut v: Vec<&Report> = reports.values().filter(|r| (role.is_empty() || r.role == role) && (!ranked || r.queue == 420 || r.queue == 440)).collect();
    v.sort_by_key(|r| std::cmp::Reverse(r.when));
    v
}

impl State {
    fn tier_key(&self) -> String {
        format!("{}:{}", self.cfg.platform, self.cfg.tiers.join("+"))
    }
    /// check_goal passa a meta adiante quando ela foi cumprida.
    fn check_goal(&mut self) -> bool {
        self.cfg.goal.check(&mine(&self.reports, "", false), now_ms())
    }
    pub fn swap_goal(&mut self) {
        self.cfg.goal.swap(&mine(&self.reports, "", false), now_ms());
    }
    fn lp_file(&self) -> PathBuf {
        let mut f = self.mdir.as_os_str().to_owned();
        f.push("-pdl.json");
        f.into()
    }
    /// favorites são os campeões que merecem a linha do tempo completa.
    fn favorites(&self) -> BTreeSet<String> {
        let mut f: BTreeSet<String> = self.viewed.iter().cloned().collect();
        f.extend(self.cfg.styles.values().filter_map(|s| s.strip_prefix("champ:")).map(String::from));
        let mut n: BTreeMap<&str, i32> = BTreeMap::new();
        self.reports.values().for_each(|r| *n.entry(&r.champ).or_default() += 1);
        let mut v: Vec<(&str, i32)> = n.into_iter().filter(|(c, x)| *x >= 5 && !f.contains(*c)).collect();
        v.sort_by_key(|x| -x.1);
        f.extend(v.iter().take(3).map(|x| x.0.to_string()));
        f
    }
    fn match_title(&self, r: &Report) -> String {
        let n = self.st.as_ref().map(|s| s.name(&r.champ)).unwrap_or_else(|| r.champ.clone());
        format!("{} de {n}, {}/{}/{}", if r.win { "Vitória" } else { "Derrota" }, r.k, r.d, r.a)
    }
}

impl App {
    pub fn new(dir: &Path) -> Arc<App> {
        let mut cfg: Config = read_json(&dir.join("config.json")).unwrap_or_default();
        if region(&cfg.platform).is_none() {
            cfg.platform = "br1".into();
        }
        let key = os::unprotect(&cfg.key_enc).unwrap_or_default();
        let a = App {
            s: Mutex::new(State { cfg, key, ..Default::default() }),
            saving: Mutex::new(now_ms()),
            vis: Mutex::default(),
            dir: dir.into(),
            hold: AtomicI64::new(0),
            recheck: secs(45),
        };
        a.load_agg(&mut a.lock());
        Arc::new(a)
    }
    pub fn lock(&self) -> MutexGuard<'_, State> {
        lock(&self.s)
    }

    pub fn start(self: &Arc<App>) {
        let a = self.clone();
        std::thread::spawn(move || {
            loop {
                match statics::load(&a.dir) {
                    Ok(st) => {
                        let st = Arc::new(st);
                        {
                            let mut s = a.lock();
                            (s.st, s.st_err) = (Some(st.clone()), String::new());
                        }
                        let b = a.clone();
                        std::thread::spawn(move || server::preload(&b, &st));
                        break;
                    }
                    Err(e) => a.lock().st_err = e,
                }
                std::thread::sleep(secs(15));
            }
            a.restart();
        });
        let (a, b, c) = (self.clone(), self.clone(), self.clone());
        std::thread::spawn(move || local::run_game(&a));
        std::thread::spawn(move || local::run_select(&b));
        std::thread::spawn(move || loop {
            os::quiet_thread();
            std::thread::sleep(secs(45));
            // gravar é barato, mas o arquivo é inteiro a cada vez: poupa o SSD
            let last = *lock(&c.saving);
            if now_ms() - last > 5 * 60_000 {
                c.save();
            }
            let mut v = lock(&c.vis);
            if v.as_ref().is_some_and(|(_, at)| now_ms() - at > 5 * 60_000) {
                *v = None;
            }
            drop(v);
            if c.lock().local.is_none() && !crate::lp::ocupado() {
                c.refit(); // o ajuste usa o processador: não disputa com o jogo
            }
        });
    }

    fn agg_file(&self, tier: &str) -> PathBuf {
        self.dir.join(format!("elo-{}.json.gz", safe_name(tier)))
    }
    /// load_agg abre a estatística dos elos escolhidos. Cada escolha tem o seu arquivo,
    /// então trocar de elo e voltar não perde nada.
    fn load_agg(&self, s: &mut State) {
        let k = s.tier_key();
        (s.model, s.fitted, s.dirty) = (guess_model(0), 0, false);
        let old = self.dir.join(format!("elo-{}.gob", safe_name(&k))); // como era até a 0.6.0
        for f in [self.agg_file(&k), old, self.dir.join("elo.gob")] {
            if let Some(ag) = Agg::load(&f).filter(|a| a.tier == k) {
                s.dirty = f.extension().is_some_and(|e| e == "gob"); // grava logo no formato novo
                s.ag = ag;
                return;
            }
        }
        s.ag = Agg { tier: k, ..Default::default() };
    }

    /// refit reaprende os pesos quando há bastante partida nova. A conta é feita fora da trava.
    fn refit(&self) {
        let (n, st, tier, ds) = {
            let s = self.lock();
            let n = s.ag.patches.values().map(|p| p.drafts.len()).sum::<usize>();
            let Some(st) = s.st.clone() else { return };
            if n < MIN_DRAFTS || s.fitted > 0 && n < s.fitted + (s.fitted / 10).max(300) {
                return;
            }
            (n, st, s.ag.tier.clone(), s.ag.drafts())
        };
        let m = train(ds, &st);
        let mut s = self.lock();
        if s.ag.tier == tier {
            (s.model, s.fitted) = (m, n);
        }
    }

    pub fn save(&self) {
        let mut at = lock(&self.saving);
        *at = now_ms();
        let (f, b) = {
            let mut s = self.lock();
            if !s.dirty {
                return;
            }
            s.ag.prune();
            let Ok(b) = serde_json::to_vec(&s.ag) else { return };
            s.dirty = false;
            (self.agg_file(&s.ag.tier), b)
        };
        if save_packed(&f, &b).is_err() {
            self.lock().dirty = true;
        }
    }

    pub fn vision_file(&self) -> PathBuf {
        self.dir.join("arte").join("leitura.bin")
    }
    /// vision carrega a leitura de print na primeira vez que alguém cola um.
    pub fn vision(&self) -> Option<Arc<Vision>> {
        let (ok, tag) = {
            let s = self.lock();
            (s.can_read, s.st.as_ref()?.version.clone())
        };
        let mut v = lock(&self.vis);
        if v.is_none() && ok {
            *v = std::fs::read(self.vision_file()).ok().and_then(|b| Vision::load(&b, &tag)).map(|x| (Arc::new(x), 0));
            if v.is_none() {
                let _ = std::fs::remove_file(self.vision_file()); // estragado: refaz ao reabrir
            }
        }
        let (x, at) = v.as_mut()?;
        *at = now_ms();
        Some(x.clone())
    }

    pub fn save_config(&self, s: &State) -> std::io::Result<()> {
        write_atomic(&self.dir.join("config.json"), &serde_json::to_vec_pretty(&s.cfg)?)
    }

    /// restart recomeça a coleta com a configuração atual.
    pub fn restart(self: &Arc<App>) {
        self.save(); // antes de trocar de elo
        let mut s = self.lock();
        if let Some(c) = s.ctx.take() {
            c.cancel();
        }
        (s.key_bad, s.err, s.me, s.leagues) = (false, String::new(), Account::default(), vec![]);
        s.reports.clear();
        s.skip.clear();
        s.sync = (0, 0);
        (s.lps, s.mdir, s.synced, s.older, s.flop_at) = (vec![], PathBuf::new(), false, false, 0);
        (s.live, s.live_msg, s.live_at) = (None, String::new(), 0);
        if s.ag.tier != s.tier_key() {
            self.load_agg(&mut s);
        }
        if s.key.is_empty() || s.st.is_none() || !s.cfg.riot_id.contains('#') {
            return;
        }
        let ctx = Arc::new(Ctx::default());
        s.ctx = Some(ctx.clone());
        let r = Arc::new(Riot::new(&s.key, &s.cfg.platform));
        if s.cfg.collect {
            let (a, c, r) = (self.clone(), ctx.clone(), r.clone());
            std::thread::spawn(move || a.run_elo(&c, &r));
        }
        let a = self.clone();
        std::thread::spawn(move || a.run_mine(&ctx, &r));
    }

    /// fail anota o problema e devolve true quando não adianta insistir.
    fn fail(self: &Arc<App>, ctx: &Ctx, e: &Fail) -> bool {
        let mut s = self.lock();
        if ctx.done() {
            return true;
        }
        let Fail::Key(why) = e else {
            s.err = e.to_string();
            return false;
        };
        let first = !std::mem::replace(&mut s.key_bad, true);
        s.err = format!("A Riot recusou a chave que termina em {} ({why}). Chave recém-criada pode levar alguns minutos para valer, e o app confere de novo sozinho. Se ela for antiga, cole a atual em Ajustes.", tail(&s.key));
        if first {
            let (a, r, id, key) = (self.clone(), Riot::new(&s.key, &s.cfg.platform), s.cfg.riot_id.clone(), s.key.clone());
            std::thread::spawn(move || a.recheck_key(&r, &id, &key));
        }
        ctx.cancel();
        true
    }

    /// recheck_key testa a chave recusada a cada 45 segundos, por até 15 minutos, e retoma
    /// tudo quando ela passa a valer.
    fn recheck_key(self: &Arc<App>, r: &Riot, id: &str, key: &str) {
        let (name, tag, _) = cut(id, '#');
        for _ in 0..20 {
            std::thread::sleep(self.recheck);
            {
                let s = self.lock();
                if !s.key_bad || s.key != key {
                    return; // a pessoa já trocou
                }
            }
            match r.account(&Ctx::default(), name.trim(), tag.trim()) {
                Err(e) if !e.not_found() => {}
                _ => return self.restart(),
            }
        }
    }

    fn run_mine(self: &Arc<App>, ctx: &Arc<Ctx>, r: &Arc<Riot>) {
        let id = self.lock().cfg.riot_id.clone();
        let (name, tag, _) = cut(&id, '#');
        let me = loop {
            match r.account(ctx, name.trim(), tag.trim()) {
                Ok(me) => break me,
                Err(e) if e.not_found() => {
                    let mut s = self.lock();
                    if !ctx.done() {
                        s.err = "Riot ID não encontrado. Confira o nome e a tag em Ajustes.".into();
                    }
                    return;
                }
                Err(e) => {
                    if self.fail(ctx, &e) || !ctx.pause(secs(20)) {
                        return;
                    }
                }
            }
        };
        // pasta pelo Riot ID: o código interno do jogador muda quando a chave muda de projeto
        let base = safe_name(&format!("{}-{}", r.platform, format!("{}-{}", me.game_name, me.tag_line).to_lowercase()));
        let mdir = self.dir.join("partidas").join(&base);
        let skip_file = self.dir.join("partidas").join(format!("{base}-ignoradas.json"));
        let mut old = BTreeMap::new();
        for e in std::fs::read_dir(&mdir).into_iter().flatten().flatten() {
            if let Some(rp) = read_json::<Report>(&e.path()).filter(|r| r.v == REPORT_VERSION) {
                old.insert(rp.id.clone(), rp);
            }
        }
        {
            let mut s = self.lock();
            if ctx.done() {
                return;
            }
            (s.me, s.err, s.mdir, s.synced) = (me.clone(), String::new(), mdir.clone(), false);
            s.lps = read_json(&s.lp_file()).unwrap_or_default();
            s.skip = read_json(&skip_file).unwrap_or_default();
            s.reports = old;
        }
        let (a, c, r2, m) = (self.clone(), ctx.clone(), r.clone(), me.clone());
        std::thread::spawn(move || live::run(&a, &c, &r2, &m));
        loop {
            match self.sync_once(ctx, r, &me, &mdir, &skip_file) {
                Err(e) => {
                    if self.fail(ctx, &e) {
                        return;
                    }
                }
                Ok(()) => {
                    let mut s = self.lock();
                    if !ctx.done() {
                        s.err.clear();
                    }
                }
            }
            // logo depois de uma partida, confere mais vezes até a Riot publicar o resultado
            let just = now_ms() - self.lock().ended < 10 * 60_000;
            if !ctx.wait(secs(if just { 20 } else { 180 }), Wake::Sync) {
                return;
            }
        }
    }

    fn sync_once(self: &Arc<App>, ctx: &Ctx, r: &Riot, me: &Account, mdir: &Path, skip_file: &Path) -> Res<()> {
        let lg = match r.leagues(ctx, &me.puuid) {
            Err(e) if !e.not_found() => return Err(e),
            x => x.unwrap_or_default(),
        };
        {
            let mut s = self.lock();
            if !ctx.done() {
                if note_lp(&mut s.lps, &lg, now_ms()) {
                    let _ = write_atomic(&s.lp_file(), &serde_json::to_vec(&s.lps).unwrap_or_default());
                }
                s.leagues = lg;
            }
        }
        let ids = r.ids(ctx, false, &me.puuid, &format!("start=0&count={WANT}"))?;
        let need = |s: &State, ids: Vec<String>| -> Vec<String> { ids.into_iter().filter(|id| !s.reports.contains_key(id) && !s.skip.contains(id) && s.flop.get(id).is_none_or(|n| *n < 3)).collect() };
        // uma partida que a Riot não entrega não segura as antigas
        let stuck = |s: &State, v: &[String]| v.iter().all(|id| s.flop.contains_key(id));
        let full = ids.len() == WANT;
        let (mut todo, older) = {
            let mut s = self.lock();
            if now_ms() - s.flop_at > 30 * 60_000 {
                s.flop.clear();
                s.flop_at = now_ms();
            }
            let todo = need(&s, ids);
            let older = stuck(&s, &todo) && s.reports.len() + s.skip.len() + s.flop.len() < 2 * WANT && full && !s.older;
            (todo, older)
        };
        if older {
            // com as mais novas em dia, busca as anteriores para a evolução por semana
            let more = r.ids(ctx, false, &me.puuid, &format!("start={WANT}&count={WANT}"))?;
            let mut s = self.lock();
            todo.extend(need(&s, more));
            s.older = stuck(&s, &todo);
        }
        let st = {
            let mut s = self.lock();
            if ctx.done() {
                return Err(Fail::Cancelled);
            }
            s.sync = (0, todo.len());
            s.st.clone().ok_or(Fail::Cancelled)?
        };
        let (mut bad, mut skipped) = (0, false);
        for (i, id) in todo.iter().enumerate() {
            let m = match r.game(ctx, false, id) {
                Ok(m) => Some(m),
                Err(e) if e.not_found() => None,
                Err(e) => {
                    // uma partida com problema não pode travar as outras: fica para a próxima rodada
                    bad += 1;
                    if bad >= 3 || e.key() || ctx.done() {
                        return Err(e);
                    }
                    *self.lock().flop.entry(id.clone()).or_default() += 1;
                    continue;
                }
            };
            bad = 0;
            let mut rp = None;
            if let Some(m) = m.filter(|m| good_queue(m.info.queue) && m.valid()) {
                let tl = match r.timeline(ctx, false, id) {
                    Ok(t) => Some(t),
                    Err(e) if e.not_found() => None,
                    Err(e) if e.key() || ctx.done() => return Err(e),
                    Err(_) => {
                        *self.lock().flop.entry(id.clone()).or_default() += 1;
                        continue;
                    }
                };
                rp = build_report(&m, tl.as_ref(), &me.puuid, &st);
                let mut s = self.lock();
                if !ctx.done() {
                    s.ag.add(&m, tl.as_ref(), &st); // a sua ranqueada também conta para o elo
                    s.dirty = true;
                }
            }
            if let Some(rp) = &rp {
                let b = serde_json::to_vec(rp).unwrap_or_default();
                write_atomic(&mdir.join(format!("{}.json", safe_name(id))), &b).map_err(|e| Fail::Other(format!("não consegui salvar no disco: {e}")))?;
            }
            let mut s = self.lock();
            if ctx.done() {
                return Err(Fail::Cancelled);
            }
            if let Some(rp) = rp {
                // só a que acabou agora ganha resumo; as antigas entram caladas
                let now = s.synced && now_ms() - (rp.when + rp.dur * 1000) < 45 * 60_000;
                let title = s.match_title(&rp);
                s.reports.insert(id.clone(), rp);
                if now {
                    s.check_goal();
                    let _ = self.save_config(&s);
                    s.fresh = id.clone();
                    s.ended = now_ms() - 9 * 60_000; // mais um minuto, para os PdL chegarem
                    self.notify(&s, title, "O resumo está pronto. Clique para ver o que pesou e a sua meta.".into(), format!("resumo:{id}"));
                }
            } else {
                s.skip.insert(id.clone());
                skipped = true;
            }
            s.sync.0 = i + 1;
        }
        let mut s = self.lock();
        if !ctx.done() {
            s.sync.0 = s.sync.1;
            s.synced = true;
            if s.cfg.goal.id.is_empty() && s.check_goal() {
                let _ = self.save_config(&s);
            }
            if skipped {
                let _ = write_atomic(skip_file, &serde_json::to_vec(&s.skip).unwrap_or_default());
            }
        }
        Ok(())
    }

    /// run_elo junta estatística anônima de partidas ranqueadas do elo, sem pressa.
    fn run_elo(self: &Arc<App>, ctx: &Ctx, r: &Riot) {
        os::quiet_thread();
        let (tiers, st) = {
            let s = self.lock();
            (s.cfg.tiers.clone(), s.st.clone())
        };
        let Some(st) = st.filter(|_| !tiers.is_empty()) else { return };
        // devolve false quando é para parar; sem erro grave, espera um pouco e segue
        let go_on = |e: &Fail, wait: u64| e.not_found() || !self.fail(ctx, e) && ctx.pause(secs(wait));
        while !ctx.done() {
            let (t, d) = (&tiers[fastrand::usize(..tiers.len())], ["I", "II", "III", "IV"][fastrand::usize(..4)]);
            let mut es = match r.ladder(ctx, t, d, fastrand::u32(1..=5)) {
                Ok(v) => v,
                Err(e) => {
                    if self.fail(ctx, &e) || !ctx.pause(secs(30)) {
                        return;
                    }
                    continue;
                }
            };
            es.retain(|e| !e.puuid.is_empty() && !e.inactive);
            fastrand::shuffle(&mut es);
            for e in es.iter().take(25) {
                let since = now_s() - 10 * 24 * 3600;
                let ids = match r.ids(ctx, true, &e.puuid, &format!("queue=420&startTime={since}&start=0&count=8")) {
                    Ok(v) => v,
                    Err(e) => {
                        if !go_on(&e, 15) {
                            return;
                        }
                        continue;
                    }
                };
                for id in &ids {
                    if self.lock().ag.seen.contains_key(id) {
                        continue;
                    }
                    // com a partida rolando, ou com o Last Pick antigo aberto usando a mesma chave, espera
                    while now_s() < self.hold.load(Ordering::Relaxed) || crate::lp::ocupado() {
                        if !ctx.pause(secs(2)) {
                            return;
                        }
                    }
                    let m = match r.game(ctx, true, id) {
                        Ok(m) => m,
                        Err(e) => {
                            if !go_on(&e, 15) {
                                return;
                            }
                            continue;
                        }
                    };
                    let mut tl = None;
                    if m.info.queue == 420 && m.valid() {
                        let fav = self.lock().favorites();
                        if fastrand::u8(..6) == 0 || m.info.p.iter().any(|p| fav.contains(&p.champ.to_lowercase())) {
                            match r.timeline(ctx, true, id) {
                                Ok(t) => tl = Some(t),
                                Err(e) if e.key() => {
                                    self.fail(ctx, &e);
                                    return;
                                }
                                Err(_) => {}
                            }
                        }
                    }
                    let mut s = self.lock();
                    if !ctx.done() {
                        s.ag.add(&m, tl.as_ref(), &st);
                        s.dirty = true;
                    }
                }
            }
            if es.is_empty() && !ctx.pause(secs(10)) {
                return;
            }
        }
    }

    /// notify mostra um aviso do Windows, a não ser que a pessoa já esteja olhando o app.
    pub fn notify(&self, s: &State, title: String, text: String, nav: String) {
        if !s.cfg.no_notify {
            std::thread::spawn(move || {
                if !os::watching() {
                    os::balloon(&title, &text, &nav);
                }
            });
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::lp::riot::tests::serve;
    use std::sync::atomic::AtomicU32;

    pub fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tsuzuku-lol-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn chave_recusada_volta() {
        let n = AtomicU32::new(0);
        let u = serve(move |_| if n.fetch_add(1, Ordering::Relaxed) < 2 { (401, br#"{"status":{"message":"Unknown apikey","status_code":401}}"#.to_vec()) } else { (200, br#"{"puuid":"x"}"#.to_vec()) });
        let d = temp("chave");
        let mut a = App::new(&d);
        Arc::get_mut(&mut a).unwrap().recheck = Duration::from_millis(5);
        {
            let mut s = a.lock();
            (s.key, s.cfg.riot_id, s.key_bad) = ("RGAPI-abcd-1234".into(), "Krul#BR1".into(), true);
        }
        let r = Riot::at(&u);
        let ctx = Ctx::default();
        let e = r.account(&ctx, "Krul", "BR1").err().unwrap();
        a.fail(&ctx, &e);
        assert!(ctx.done() && a.lock().err.contains("1234 (401 Unknown apikey, em account)"), "{}", a.lock().err);
        a.recheck_key(&r, "Krul#BR1", "RGAPI-abcd-1234");
        assert!(!a.lock().key_bad, "não voltou sozinho");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn configuracao_antiga() {
        // gravada pela 0.6.0, com listas vazias como null
        let c: Config = serde_json::from_str(r#"{"riotId":"Krul#BR1","platform":"br1","key":"abc","tiers":["GOLD"],"collect":false,"styles":{"T":"champ:gangplank"},"notes":null,"goal":{"id":"gank","since":5,"done":null,"won":"","wonAt":""},"ui":{"rota":"T"}}"#).unwrap();
        assert!(c.riot_id == "Krul#BR1" && c.key_enc == "abc" && !c.collect && c.tiers == ["GOLD"] && c.goal.id == "gank" && c.goal.done.is_empty() && c.notes.is_empty() && c.ui["rota"] == "T" && !c.no_tray);
        let v = serde_json::to_value(&c).unwrap();
        for k in ["riotId", "platform", "key", "autoId", "noTray", "noNotify", "noLive", "client", "ui"] {
            assert!(v.get(k).is_some(), "{k}");
        }
        assert!(v["goal"].get("wonAt").is_some());
    }
}
