<img src="src-tauri/icons/icon.png" width="96" alt="">

# Tsuzuku

Sua central de animes, mangás, manhuas, séries, filmes, jogos e música, para Windows. Feito em Rust (Tauri 2).

**[Baixar o instalador](https://github.com/KrulTepesk/tsuzuku/releases/latest/download/Tsuzuku-Instalador.exe)**

Depois de instalado, as versões novas chegam pelo próprio app.

## Para quem mexe no código

- `src-tauri/src`: `db.rs` (banco e estatísticas), `tracker.rs` (contagem de música e jogo), `sync.rs` (agenda, avisos e imagens), `api.rs` (AniList, MyAnimeList, TVmaze, Steam, MangaDex, Deezer, Wikipédia), `extras.rs` (filmes, ofertas, sugestões e horas da Steam), `watch.rs` (percebe o que você vê ou lê), `reader.rs` (leitor), `phone.rs` (estante no celular), `local.rs` (clipes e arquivos do PC), `grava.rs` e `grava_win.rs` (gravação do jogo), `mp4.rs` (arquivo do clipe), `lol.rs` (jogadas do LoL), `lp/` (aba LoL: veio do Last Pick), `clipador.rs` (quando vira clipe), `fps.rs` (teste de quadros), `imagens.rs` (imagens da tela), `player.rs` (player de vídeo, com o mpv por baixo), `mal.rs` (envio para o MyAnimeList), `sys.rs` (Windows), `update.rs` (atualização)
- `ui`: a tela, em HTML, CSS e JS puros
- `instalador/instalador.nsi`: o instalador

Compilar: `cd src-tauri`, `cargo test`, `cargo build --release`.

Publicar: aumente a versão no `src-tauri/Cargo.toml`, escreva as novidades no topo do `changelog.json` e rode **Publicar versão** na aba Actions.

Os dados ficam em `%LOCALAPPDATA%\com.krul.thegaming` (até a 0.4.1 o app se chamava The Gaming, e a pasta continuou a mesma).

## League of Legends

A aba LoL usa a API oficial da Riot, com a chave de quem usa, e só lê as APIs locais do jogo. Ícones: Data Dragon, da Riot, e CommunityDragon. Leitura de print: Tesseract.js (Apache 2.0), em `ui/ocr`.

Tsuzuku não é endossado pela Riot Games e não reflete as visões ou opiniões da Riot Games nem de ninguém oficialmente envolvido na produção ou gestão de suas propriedades. Riot Games e todas as propriedades associadas são marcas comerciais ou registradas da Riot Games, Inc.
