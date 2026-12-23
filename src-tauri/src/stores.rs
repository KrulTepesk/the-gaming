//! Jogos instalados no PC pela Steam, Epic Games e Battle.net. So le arquivos e registro; nao mexe em nada.
use crate::sys;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn game(loja: &str, id: &str, title: &str, exe: &str, link: String) -> Value {
    json!({"kind": "jogo", "loja": loja, "source": match loja { "Epic Games" => "epic", "Battle.net" => "bnet", _ => "steam" },
        "source_id": id, "title": title, "exe": Some(exe).filter(|e| !e.is_empty()), "link": link})
}

fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext))).collect()).unwrap_or_default()
}

fn base_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or("")
}

pub fn unb64(s: &str) -> Vec<u8> {
    let (mut o, mut acc, mut n) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((acc >> n) as u8);
        }
    }
    o
}

/// `data` = ProgramData\Epic\EpicGamesLauncher\Data
pub fn epic(data: &Path) -> Vec<Value> {
    // o launcher guarda aqui as capas dos jogos da conta
    let mut covers: HashMap<String, String> = HashMap::new();
    if let Ok(t) = std::fs::read_to_string(data.join("Catalog").join("catcache.bin")) {
        for i in serde_json::from_slice::<Value>(&unb64(&t)).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default() {
            let img = |ty: &str| i["keyImages"].as_array().and_then(|k| k.iter().find(|k| k["type"] == ty)).and_then(|k| k["url"].as_str()).filter(|u| u.starts_with("https://")).map(String::from);
            if let (Some(id), Some(u)) = (i["id"].as_str(), img("DieselGameBoxTall").or_else(|| img("OfferImageTall"))) {
                covers.insert(id.into(), u);
            }
        }
    }
    let mut v = vec![];
    for f in files(&data.join("Manifests"), "item") {
        let Some(m) = std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
        let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
        let jogo = m["AppCategories"].as_array().is_none_or(|c| c.is_empty() || c.iter().any(|x| x == "games"));
        // complementos apontam para o jogo principal
        let extra = !s("MainGameAppName").is_empty() && s("MainGameAppName") != s("AppName");
        if s("DisplayName").is_empty() || s("AppName").is_empty() || !jogo || extra {
            continue;
        }
        let alvo = if s("CatalogNamespace").is_empty() { s("AppName") } else { format!("{}%3A{}%3A{}", s("CatalogNamespace"), s("CatalogItemId"), s("AppName")) };
        let mut g = game("Epic Games", &s("AppName"), &s("DisplayName"), base_name(&s("LaunchExecutable")), format!("com.epicgames.launcher://apps/{alvo}?action=launch&silent=true"));
        g["cover"] = json!(covers.get(&s("CatalogItemId")));
        v.push(g);
    }
    v
}

/// (codigo interno, codigo para abrir, programa do jogo)
const BNET: [(&str, &str, &str); 16] = [
    ("wow_classic", "WoW", "WowClassic.exe"), ("wow", "WoW", "Wow.exe"), ("hs_beta", "WTCG", "Hearthstone.exe"),
    ("prometheus", "Pro", "Overwatch.exe"), ("fenris", "Fen", "Diablo IV.exe"), ("diablo3", "D3", "Diablo III64.exe"),
    ("osi", "OSI", "D2R.exe"), ("anbs", "ANBS", "DiabloImmortal.exe"), ("s2", "S2", "SC2_x64.exe"), ("s1", "S1", "StarCraft.exe"),
    ("heroes", "Hero", "HeroesOfTheStorm_x64.exe"), ("w3", "W3", "Warcraft III.exe"), ("auks", "AUKS", "cod.exe"),
    ("gryphon", "GRY", "WarcraftRumble.exe"), ("odin", "ODIN", "ModernWarfare.exe"), ("rtro", "RTRO", "blizzard-arcade-collection.exe"),
];

/// `apps` = (nome, comando de desinstalar) da lista de Aplicativos do Windows.
pub fn bnet(apps: &[(String, String)]) -> Vec<Value> {
    let mut v: Vec<Value> = vec![];
    for (nome, cmd) in apps {
        // os jogos da Battle.net saem pelo "Blizzard Uninstaller.exe --lang=.. --uid=fenris --displayname=.."
        if !cmd.contains("Blizzard Uninstaller") {
            continue;
        }
        let Some(uid) = cmd.split("--uid=").nth(1).map(|x| x.trim_start_matches('"').split([' ', '"']).next().unwrap_or("").to_lowercase()) else { continue };
        if uid.is_empty() || uid.starts_with("battle.net") || uid == "agent" || v.iter().any(|x| x["source_id"] == uid.as_str()) {
            continue;
        }
        let k = BNET.iter().find(|b| uid == b.0 || uid.starts_with(&format!("{}_", b.0)));
        v.push(game("Battle.net", &uid, nome, k.map(|k| k.2).unwrap_or(""), format!("battlenet://{}", k.map(|k| k.1).unwrap_or(""))));
    }
    v
}

/// Valor de uma chave nos arquivos da Steam: "name"  "Hades II"
fn vdf<'a>(t: &'a str, key: &str) -> Vec<&'a str> {
    let k = format!("\"{key}\"");
    t.lines().filter_map(|l| {
        let l = l.trim();
        if l.len() < k.len() || !l.get(..k.len())?.eq_ignore_ascii_case(&k) {
            return None;
        }
        l[k.len()..].trim().strip_prefix('"')?.strip_suffix('"')
    }).collect()
}

pub fn steam(dir: &Path) -> Vec<Value> {
    let mut libs = vec![dir.to_path_buf()];
    if let Ok(t) = std::fs::read_to_string(dir.join("steamapps").join("libraryfolders.vdf")) {
        libs.extend(vdf(&t, "path").iter().map(|p| PathBuf::from(p.replace("\\\\", "\\"))));
    }
    let mut v: Vec<Value> = vec![];
    for l in libs {
        for f in files(&l.join("steamapps"), "acf") {
            let Ok(t) = std::fs::read_to_string(f) else { continue };
            if let (Some(id), Some(n)) = (vdf(&t, "appid").first(), vdf(&t, "name").first()) {
                let fora = *id == "228980" || ["Proton", "Steam Linux Runtime"].iter().any(|x| n.starts_with(x));
                if !fora && !v.iter().any(|x| x["source_id"] == *id) {
                    v.push(game("Steam", id, n, "", format!("steam://rungameid/{id}")));
                }
            }
        }
    }
    v
}

pub fn scan() -> Vec<Value> {
    let mut v = vec![];
    if let Some(p) = crate::sys::steam_dir() {
        v.extend(steam(&p));
    }
    let pd = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
    v.extend(epic(&Path::new(&pd).join("Epic").join("EpicGamesLauncher").join("Data")));
    v.extend(bnet(&crate::sys::installed_apps()));
    v.sort_by_key(|g| g["title"].as_str().unwrap_or("").to_lowercase());
    v
}

/// O programa que fica aberto durante o jogo, para contar as horas. Quando o atalho abre so a loja, nao da para saber.
fn exe_do_jogo(alvo: &str, args: &str) -> Option<String> {
    let n = base_name(alvo);
    let (l, a) = (n.to_lowercase(), args.to_lowercase());
    if l.starts_with("riotclient") {
        return [("league_of_legends", "League of Legends.exe"), ("valorant", "VALORANT-Win64-Shipping.exe"), ("bacon", "LoR.exe"), ("lion", "Lion-Win64-Shipping.exe")].iter().find(|(p, _)| a.contains(&format!("launch-product={p}"))).map(|x| x.1.into());
    }
    let loja = l.contains("launcher") || ["steam.exe", "battle.net.exe", "update.exe", "upc.exe", "ubisoftconnect.exe", "eadesktop.exe", "galaxyclient.exe", "explorer.exe", "cmd.exe"].contains(&l.as_str());
    (l.ends_with(".exe") && !loja).then(|| n.to_string())
}

fn titulo_atalho(n: &str) -> String {
    let mut t = n.trim();
    for f in [" - Atalho", " - Shortcut", ".exe"] {
        t = t.strip_suffix(f).unwrap_or(t);
    }
    t.trim_start_matches("Atalho para ").replace(['™', '®'], "").trim().to_string()
}

/// Programas na Area de Trabalho. Pastas, documentos e links de site ficam de fora.
pub fn area(dirs: &[PathBuf]) -> Vec<Value> {
    let mut v: Vec<Value> = vec![];
    for p in dirs.iter().flat_map(|d| ["lnk", "url", "exe"].iter().flat_map(|e| files(d, e))) {
        let (s, stem) = (p.display().to_string(), p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default());
        let mut g = json!({"kind": "jogo", "loja": "Área de Trabalho", "title": titulo_atalho(&stem), "path": s, "exe": null});
        match p.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
            "url" => {
                let t = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string();
                let Some(u) = t.lines().find_map(|l| l.trim().strip_prefix("URL=")).map(|u| u.trim().to_string()) else { continue };
                if let Some(id) = u.strip_prefix("steam://rungameid/").filter(|x| x.parse::<u32>().is_ok()) {
                    g["source"] = json!("steam");
                    g["source_id"] = json!(id);
                } else if !["steam://", "com.epicgames.launcher://", "battlenet://"].iter().any(|x| u.starts_with(x)) {
                    continue;
                }
                g["link"] = json!(u);
            }
            "lnk" => {
                let Some((alvo, args)) = sys::atalho(&s) else { continue };
                // jogo da Microsoft Store nao diz o programa, mas abre
                if !alvo.is_empty() && !alvo.to_lowercase().ends_with(".exe") {
                    continue;
                }
                g["exe"] = json!(exe_do_jogo(&alvo, &args));
            }
            _ => g["exe"] = json!(exe_do_jogo(&s, "")),
        }
        if !v.iter().any(|x| x["title"] == g["title"]) {
            g["icon"] = json!(sys::file_icon(&s, 256));
            v.push(g);
        }
    }
    v.sort_by_key(|x| x["title"].as_str().unwrap_or("").to_lowercase());
    v
}

/// O programa de um atalho comum. O do Discord aponta para o atualizador: "Update.exe --processStart Discord.exe".
fn exe_do_programa(alvo: &str, args: &str) -> Option<String> {
    let mut a = args.split([' ', '"', '=']).filter(|x| !x.is_empty());
    if a.any(|x| x.eq_ignore_ascii_case("--processStart")) {
        return a.next().map(String::from);
    }
    let n = base_name(alvo);
    n.to_lowercase().ends_with(".exe").then(|| n.to_string())
}

/// Programas que podem abrir junto com o jogo: os da Area de Trabalho e os do menu Iniciar.
pub fn programas(area: &[PathBuf], menu: &[PathBuf]) -> Vec<Value> {
    fn anda(d: &Path, n: usize, v: &mut Vec<PathBuf>) {
        v.extend(files(d, "lnk"));
        for e in std::fs::read_dir(d).into_iter().flatten().flatten().filter(|_| n > 0) {
            if e.path().is_dir() {
                anda(&e.path(), n - 1, v);
            }
        }
    }
    let mut l = vec![];
    area.iter().for_each(|d| anda(d, 0, &mut l));
    menu.iter().for_each(|d| anda(d, 3, &mut l));
    let mut v: Vec<Value> = vec![];
    for p in l {
        let (s, t) = (p.display().to_string(), titulo_atalho(&p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
        let b = t.to_lowercase();
        if ["uninstall", "desinstalar", "readme", "leia-me", "website", "manual"].iter().any(|x| b.contains(x)) || v.iter().any(|x| x["nome"].as_str().is_some_and(|y| y.eq_ignore_ascii_case(&t))) {
            continue;
        }
        let Some((alvo, args)) = sys::atalho(&s) else { continue };
        if !alvo.is_empty() && !alvo.to_lowercase().ends_with(".exe") {
            continue;
        }
        v.push(json!({"nome": t, "path": s, "exe": exe_do_programa(&alvo, &args)}));
    }
    // o Spotify da Microsoft Store nao tem atalho comum
    if !v.iter().any(|x| x["nome"] == "Spotify") && sys::protocolo("spotify") {
        v.push(json!({"nome": "Spotify", "path": "spotify:", "exe": "Spotify.exe"}));
    }
    v.sort_by_key(|x| x["nome"].as_str().unwrap_or("").to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn le_epic() {
        let d = std::env::temp_dir().join(format!("tg-epic-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Manifests")).unwrap();
        std::fs::create_dir_all(d.join("Catalog")).unwrap();
        let w = |n: &str, v: Value| std::fs::write(d.join("Manifests").join(n), v.to_string()).unwrap();
        w("a.item", json!({"DisplayName":"Jogo A","AppName":"Aapp","CatalogNamespace":"ns","CatalogItemId":"id1","LaunchExecutable":"Bin/Win64/JogoA.exe","AppCategories":["public","games","applications"],"MainGameAppName":"Aapp"}));
        w("b.item", json!({"DisplayName":"DLC","AppName":"Dlc","MainGameAppName":"Aapp","AppCategories":["games"]}));
        w("c.item", json!({"DisplayName":"Unreal","AppName":"UE_5","AppCategories":["engines"]}));
        std::fs::write(d.join("Manifests/d.item"), "quebrado").unwrap();
        // [{"id":"id1","keyImages":[{"type":"DieselGameBoxTall","url":"https://x/y.jpg"}]}]
        std::fs::write(d.join("Catalog/catcache.bin"), "W3siaWQiOiJpZDEiLCJrZXlJbWFnZXMiOlt7InR5cGUiOiJEaWVzZWxHYW1lQm94VGFsbCIsInVybCI6Imh0dHBzOi8veC95LmpwZyJ9XX1d").unwrap();
        let v = epic(&d);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0]["exe"].as_str(), v[0]["cover"].as_str()), (Some("JogoA.exe"), Some("https://x/y.jpg")));
        assert_eq!(v[0]["link"], "com.epicgames.launcher://apps/ns%3Aid1%3AAapp?action=launch&silent=true");
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn le_bnet() {
        let u = |uid: &str| format!("\"C:\\ProgramData\\Battle.net\\Agent\\Blizzard Uninstaller.exe\" --lang=ptBR --uid={uid} --displayname=\"X\"");
        let v = bnet(&[("Diablo IV".into(), u("fenris")), ("StarCraft II".into(), u("s2_ptbr")), ("Battle.net".into(), u("battle.net")), ("Novo".into(), u("xyz")), ("Outro".into(), "C:\\x.exe".into())]);
        let g = |i: usize| (v[i]["link"].as_str().unwrap(), v[i]["exe"].as_str());
        assert_eq!((v.len(), g(0), g(1), g(2)), (3, ("battlenet://Fen", Some("Diablo IV.exe")), ("battlenet://S2", Some("SC2_x64.exe")), ("battlenet://", None)));
    }
    #[test]
    fn le_steam() {
        let d = std::env::temp_dir().join(format!("tg-steam-{}", std::process::id()));
        std::fs::create_dir_all(d.join("steamapps")).unwrap();
        let w = |id: &str, n: &str| std::fs::write(d.join(format!("steamapps/appmanifest_{id}.acf")), format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{n}\"\n}}")).unwrap();
        w("3393110", "AION 2");
        w("228980", "Steamworks Common Redistributables");
        std::fs::write(d.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\t\"path\"\t\t\"{}\"\n}}\n}}", d.display().to_string().replace('\\', "\\\\"))).unwrap();
        let v = steam(&d);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0]["title"].as_str(), v[0]["link"].as_str()), (Some("AION 2"), Some("steam://rungameid/3393110")));
        let _ = std::fs::remove_dir_all(d);
    }
    /// No Windows dos testes, com lojas de mentira montadas pelo lojas.ps1.
    #[test]
    #[ignore]
    fn lojas_no_windows() {
        let v = scan();
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
        let t: Vec<&str> = v.iter().filter_map(|g| g["title"].as_str()).collect();
        assert_eq!(t, ["AION 2", "Diablo IV", "Fortnite"]);
        assert_eq!(crate::sys::steam_running().as_deref(), Some("3393110"));
    }
    #[test]
    fn programa_do_atalho() {
        let e = |a: &str, b: &str| exe_do_jogo(a, b);
        assert_eq!(e(r"C:\Riot Games\Riot Client\RiotClientServices.exe", "--launch-product=league_of_legends --launch-patchline=live").as_deref(), Some("League of Legends.exe"));
        assert_eq!(e(r"C:\Riot Games\Riot Client\RiotClientServices.exe", ""), None);
        assert_eq!(e(r"D:\Jogos\Hades\Hades.exe", "").as_deref(), Some("Hades.exe"));
        assert_eq!(e(r"C:\Battle.net\Battle.net Launcher.exe", ""), None);
        assert_eq!(titulo_atalho("Hades - Atalho"), "Hades");
        assert_eq!(exe_do_programa(r"C:\x\Discord\Update.exe", "--processStart Discord.exe").as_deref(), Some("Discord.exe"));
        assert_eq!(exe_do_programa(r"C:\x\obs64.exe", "").as_deref(), Some("obs64.exe"));
    }
    /// No Windows: atalhos de verdade, criados em lojas.ps1 na pasta TG_AREA.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn area_de_verdade() {
        sys::init();
        let v = area(&[PathBuf::from(std::env::var("TG_AREA").unwrap())]);
        for x in &v {
            println!("area {} | {} | {} | icone {}", x["title"], x["exe"], x["link"], x["icon"].as_str().map(|i| i.len()).unwrap_or(0));
        }
        let a = |t: &str| v.iter().find(|x| x["title"] == t).unwrap_or_else(|| panic!("falta {t}"));
        assert_eq!(a("League of Legends")["exe"], "League of Legends.exe");
        assert_eq!(a("Bloco ção")["exe"], "notepad.exe");
        assert!(a("Bloco ção")["icon"].as_str().unwrap().len() > 300);
        assert_eq!(a("Hades")["source_id"], "1145360");
        let p = programas(&[], &[PathBuf::from(std::env::var("TG_AREA").unwrap())]);
        assert!(p.iter().any(|x| x["nome"] == "Discord" && x["exe"] == "Discord.exe") && !p.iter().any(|x| x["nome"] == "Uninstall Discord"), "{p:?}");
        println!("area programas do menu Iniciar: {}", programas(&[], &[PathBuf::from(std::env::var("ProgramData").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs")]).len());
        assert_eq!(v.len(), 4, "site, pasta e documento ficam de fora");
        assert!(sys::open_file(a("Bloco ção")["path"].as_str().unwrap(), false));
    }
}
