# The Gaming

Sua central de animes, mangás, manhuas, séries, filmes, jogos e música, para Windows. Feito em Rust (Tauri 2).

**[Baixar o instalador](https://github.com/KrulTepesk/the-gaming/releases/latest/download/TheGaming-Instalador.exe)**

Depois de instalado, as versões novas chegam pelo próprio app.

## Para quem mexe no código

- `src-tauri/src`: `db.rs` (banco e estatísticas), `tracker.rs` (contagem de música e jogo), `sync.rs` (agenda, avisos e imagens), `api.rs` (AniList, MyAnimeList, TVmaze, Steam, MangaDex, Deezer, Wikipédia), `extras.rs` (filmes, ofertas, sugestões e horas da Steam), `watch.rs` (percebe o que você vê ou lê), `reader.rs` (leitor), `phone.rs` (estante no celular), `mal.rs` (envio para o MyAnimeList), `sys.rs` (Windows), `update.rs` (atualização)
- `ui`: a tela, em HTML, CSS e JS puros
- `instalador/instalador.nsi`: o instalador

Compilar: `cd src-tauri`, `cargo test`, `cargo build --release`.

Publicar: aumente a versão no `src-tauri/Cargo.toml`, escreva as novidades no topo do `changelog.json` e rode **Publicar versão** na aba Actions.

Os dados ficam em `%LOCALAPPDATA%\com.krul.thegaming`.
