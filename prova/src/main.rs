//! `prova jogo [segundos]` abre um jogo de mentira: a cada segundo a tela pisca branca junto com um apito.
//! `prova grava EXE SEG SAIDA MODO` grava esse jogo e salva o fim.
//! MODO: `direto` (na qualidade escolhida, sem freio) ou `freio` (como no app).
#![allow(dead_code)]
#[path = "../../src-tauri/src/mp4.rs"]
mod mp4;
#[path = "../../src-tauri/src/grava.rs"]
mod grava;
#[cfg(windows)]
#[path = "../../src-tauri/src/nvenc.rs"]
mod nvenc;
#[cfg(windows)]
#[path = "../../src-tauri/src/nvenc_sys.rs"]
mod nvenc_sys;

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|x| x.as_str()) {
        Some("mics") => println!("{:?}", grava::microfones()),
        // um programa que toca um tom sem parar; "pai" abre outro igual, como o Discord faz
        Some("tom") => unsafe { tom(a[2].parse().unwrap(), a[3].parse().unwrap()) },
        Some("pai") => {
            let mut f = std::process::Command::new(std::env::current_exe().unwrap()).args(["tom", &a[2], &a[3]]).spawn().unwrap();
            let _ = f.wait();
        }
        Some("aac") => {
            // silencio, e um tom que comeca exatamente em 1 s: mostra quantas amostras o codificador poe na frente
            let s: Vec<i16> = (0..96_000i32).flat_map(|i| { let v = if i < 48_000 { 0 } else { (((i - 48_000) as f32 * 0.13).cos() * 12_000.0) as i16 }; [v, v] }).collect();
            let (asc, p, pula) = grava::aac(&s).unwrap();
            println!("asc {asc:02x?} pacotes {} pula {pula}", p.len());
            let mut b = vec![];
            for x in p {
                let n = x.len() + 7;
                b.extend([0xff, 0xf1, 0x4c, 0x80 | (n >> 11) as u8, (n >> 3) as u8, ((n << 5) as u8 & 0xe0) | 0x1f, 0xfc]);
                b.extend(x);
            }
            std::fs::write(&a[2], b).unwrap();
        }
        Some("grava") => gravar(&a[2], a[3].parse().unwrap(), &a[4], a.get(5).is_some_and(|x| x == "direto")),
        x => unsafe { jogo(x.and_then(|_| a.get(2)).and_then(|x| x.parse().ok()).unwrap_or(60)).unwrap() },
    }
}

#[cfg(windows)]
fn gravar(exe: &str, seg: u64, out: &str, direto: bool) {
    use std::sync::atomic::Ordering::SeqCst;
    let e = exe.to_lowercase();
    let alvo = (0..50).find_map(|_| { std::thread::sleep(std::time::Duration::from_millis(200)); grava::janela(&[e.clone()]) }).expect("sem janela");
    println!("alvo {alvo:?}");
    let cfg = grava::Cfg { altura: 1080, fps: 60, mbps: 16, mic: std::env::var("TG_SEM_MIC").is_err(), mic_id: std::env::var("TG_MIC").unwrap_or_default(), voz: true, pc: std::env::var("TG_PC").is_err(), so_som: false, guarda: 20, so_leve: false, direto };
    let t = std::time::Instant::now();
    let mut g = grava::Gravador::liga(alvo, cfg);
    for _ in 0..seg {
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!("{:>2}s quadros {} novos {} perdidos {} {} KB sons {:?} erro {:?}", t.elapsed().as_secs(), g.st.quadros.load(SeqCst), g.st.novos.load(SeqCst), g.st.perdidos.load(SeqCst), g.st.bytes.load(SeqCst) / 1024, g.st.desligados.load(SeqCst), g.st.erro.lock().unwrap());
        for l in std::mem::take(&mut *g.st.linhas.lock().unwrap()) {
            println!("    | {l}");
        }
    }
    println!("com: {} placa {} tamanho {:?}", g.st.quem.lock().unwrap(), g.st.placa.load(SeqCst), g.st.tam.lock().unwrap());
    println!("nivel {} freio {:?}", g.st.nivel.load(SeqCst), g.st.freio.lock().unwrap());
    for t in g.st.sons.lock().unwrap().iter() {
        let t = t.lock().unwrap();
        println!("  {} de {:?} aviso {:?} picos {:?}", t.nome, t.de, t.aviso, t.picos.iter().rev().take(8).map(|x| (x.1 * 1000.0) as i32).collect::<Vec<_>>());
    }
    let ate = grava::agora();
    let t = std::time::Instant::now();
    println!("salva: {:?} em {} ms", grava::salva(&g.st, ate - 8 * grava::SEG, ate, std::path::Path::new(out)), t.elapsed().as_millis());
    g.para();
}

#[cfg(windows)]
unsafe fn tom(hz: u32, seg: u64) {
    use windows::Win32::Media::Audio::*;
    let mut w = b"RIFF".to_vec();
    w.extend(96_036u32.to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    w.extend(48_000u32.to_le_bytes());
    w.extend(96_000u32.to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend(96_000u32.to_le_bytes());
    for i in 0..48_000 {
        w.extend((((i as f64 / 48_000.0 * hz as f64 * std::f64::consts::TAU).sin() * 1500.0) as i16).to_le_bytes());
    }
    let _ = PlaySoundW(windows::core::PCWSTR(w.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_LOOP);
    std::thread::sleep(std::time::Duration::from_secs(seg));
}

#[cfg(windows)]
unsafe fn jogo(seg: u64) -> windows::core::Result<()> {
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn wp(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { if m == WM_DESTROY { PostQuitMessage(0) } DefWindowProcW(h, m, w, l) }
    let c = WNDCLASSW { lpfnWndProc: Some(wp), lpszClassName: w!("jogo"), ..Default::default() };
    RegisterClassW(&c);
    let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("jogo"), w!("Jogo de mentira"), WS_POPUP | WS_VISIBLE, 0, 0, 1280, 720, None, None, None, None)?;
    let _ = SetForegroundWindow(h);
    let d = DXGI_SWAP_CHAIN_DESC { BufferDesc: DXGI_MODE_DESC { Width: 1280, Height: 720, Format: DXGI_FORMAT_B8G8R8A8_UNORM, ..Default::default() }, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, OutputWindow: h, Windowed: true.into(), SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, Flags: 0 };
    let (mut sc, mut dev, mut ctx) = (None, None, None);
    for t in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        if D3D11CreateDeviceAndSwapChain(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&d), Some(&mut sc), Some(&mut dev), None, Some(&mut ctx)).is_ok() { break }
    }
    let (sc, dev, ctx): (IDXGISwapChain, ID3D11Device, ID3D11DeviceContext1) = (sc.unwrap(), dev.unwrap(), ctx.unwrap().cast()?);
    let _ = dev.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1);
    // apito continuo com buracos, tocado de uma vez so para nao depender do relogio da tela
    let ini = std::time::Instant::now();
    let ap = std::thread::spawn(move || {
        let mut n = 1;
        loop {
            let alvo = std::time::Duration::from_secs(n);
            if let Some(f) = alvo.checked_sub(ini.elapsed()) { std::thread::sleep(f) }
            grava::toca(true);
            n += 1;
        }
    });
    let mut m = MSG::default();
    while ini.elapsed().as_secs() < seg {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT { return Ok(()) }
            DispatchMessageW(&m);
        }
        let t: ID3D11Texture2D = sc.GetBuffer(0)?;
        let mut v = None;
        dev.CreateRenderTargetView(&t, None, Some(&mut v))?;
        let v = v.unwrap();
        let ms = ini.elapsed().as_millis() as i64;
        let pisca = ms > 900 && ms % 1000 < 100;
        ctx.ClearRenderTargetView(&v, &if pisca { [1.0, 1.0, 1.0, 1.0] } else { [0.1, 0.3, 0.1, 1.0] });
        let x = (ms / 4 % 1200) as i32;
        ctx.ClearView(&v, &[0.9, 0.2, 0.1, 1.0], Some(&[RECT { left: x, top: 300, right: x + 80, bottom: 380 }]));
        sc.Present(1, DXGI_PRESENT(0)).ok()?;
    }
    drop(ap);
    Ok(())
}
