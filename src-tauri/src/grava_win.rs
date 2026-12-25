//! A parte da gravacao que fala com o Windows.
use super::*;
use std::mem::ManuallyDrop;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, HMONITOR, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::{VARIANT, VT_BLOB};
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;

type R<T> = std::result::Result<T, String>;

pub fn agora() -> i64 {
    static F: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let f = *F.get_or_init(|| { let mut f = 0; unsafe { let _ = QueryPerformanceFrequency(&mut f); } f.max(1) });
    let mut c = 0;
    unsafe { let _ = QueryPerformanceCounter(&mut c); }
    (c as i128 * SEG as i128 / f as i128) as i64
}

fn liga_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
    }
}

/// (pid, pai, nome em minusculas)
fn processos() -> Vec<(u32, u32, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut p = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(h, &mut p).is_ok();
        while ok {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(260);
            v.push((p.th32ProcessID, p.th32ParentProcessID, String::from_utf16_lossy(&p.szExeFile[..n]).to_lowercase()));
            ok = Process32NextW(h, &mut p).is_ok();
        }
        let _ = CloseHandle(h);
    }
    v
}

/// O primeiro da familia: o Discord abre varios processos com o mesmo nome.
fn raiz(nomes: &[&str]) -> Option<u32> {
    let l = processos();
    l.iter().find(|p| nomes.contains(&&*p.2) && !l.iter().any(|x| x.0 == p.1 && x.2 == p.2)).map(|p| p.0)
}

/// A maior janela visivel dos programas do jogo.
pub fn janela(exes: &[String]) -> Option<Alvo> {
    let pids: Vec<u32> = processos().into_iter().filter(|p| exes.contains(&p.2)).map(|p| p.0).collect();
    if pids.is_empty() {
        return None;
    }
    struct B(Vec<u32>, Option<(i64, Alvo)>);
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        let b = &mut *(l.0 as *mut B);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if b.0.contains(&pid) && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let a = r.right as i64 * r.bottom as i64;
            // menor que isso e iniciador ou janelinha
            if r.right >= 640 && r.bottom >= 480 && b.1.is_none_or(|x| a > x.0) {
                b.1 = Some((a, Alvo { pid, hwnd: h.0 as isize }));
            }
        }
        true.into()
    }
    let mut b = B(pids, None);
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut b as *mut _ as isize)); }
    b.1.map(|x| x.1)
}

/// Jogo da Steam sem programa cadastrado: a janela da frente, se vier da pasta de jogos da Steam.
pub fn janela_steam() -> Option<Alvo> {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let (mut b, mut n) = ([0u16; 1024], 1024);
        QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        (r.right >= 640 && r.bottom >= 480 && String::from_utf16_lossy(&b[..n as usize]).to_lowercase().contains("\\steamapps\\common\\")).then_some(Alvo { pid, hwnd: h.0 as isize })
    }
}

/// A hora no relogio da pessoa, para o relatorio.
pub fn hora() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}/{:02} {:02}:{:02}:{:02}", t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond)
}

fn na_frente(a: Alvo) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        pid == a.pid
    }
}

/// Um toque curto para avisar que salvou. O clipe nao pega: so o som do jogo e gravado.
pub fn toca(ok: bool) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    let notas: &[(f32, usize)] = if ok { &[(880.0, 3400), (1318.5, 6200)] } else { &[(330.0, 4200), (262.0, 6800)] };
    let mut s: Vec<i16> = vec![];
    for (f, n) in notas {
        for i in 0..*n {
            let k = i as f32 / *n as f32;
            s.push(((i as f32 / 48_000.0 * f * std::f32::consts::TAU).sin() * (1.0 - k).powi(2) * (i as f32 / 120.0).min(1.0) * 6000.0) as i16);
        }
    }
    let n = s.len() as u32 * 2;
    let mut w = b"RIFF".to_vec();
    w.extend((n + 36).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    w.extend(48_000u32.to_le_bytes());
    w.extend(96_000u32.to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend(n.to_le_bytes());
    s.iter().for_each(|x| w.extend(x.to_le_bytes()));
    unsafe { let _ = PlaySoundW(PCWSTR(w.as_ptr() as _), None, SND_MEMORY | SND_NODEFAULT | SND_SYNC); }
}

pub fn fios(alvo: Alvo, cfg: &Cfg, st: &Arc<Estado>) -> Vec<std::thread::JoinHandle<()>> {
    let mut v = vec![];
    let mut faixa = |nome: &'static str, f: Fonte| {
        let t = Arc::new(Mutex::new(Trilha::nova(nome, cfg.guarda + 2)));
        st.sons.lock().unwrap().push(t.clone());
        let st = st.clone();
        v.push(std::thread::spawn(move || som(&st, &t, f)));
    };
    faixa("Jogo", Fonte::Processo(alvo.pid));
    if cfg.mic {
        faixa("Microfone", Fonte::Microfone);
    }
    if cfg.voz {
        faixa("Discord", Fonte::Programa(&["discord.exe", "discordcanary.exe", "discordptb.exe"]));
        faixa("TeamSpeak", Fonte::Programa(&["teamspeak.exe", "ts3client_win64.exe"]));
    }
    let (st, cfg) = (st.clone(), cfg.clone());
    v.push(std::thread::spawn(move || {
        liga_com();
        if let Err(e) = unsafe { video(&st, alvo, &cfg) } {
            st.linha(format!("parou: {e}"));
            *st.erro.lock().unwrap() = Some(e);
        }
        st.acabou.store(true, SeqCst);
    }));
    v
}

/* ---------- som ---------- */

#[derive(Clone, Copy)]
enum Fonte {
    Processo(u32),
    Programa(&'static [&'static str]),
    Microfone,
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Pronto(std::sync::mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Pronto_Impl {
    fn ActivateCompleted(&self, _: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// O som de um programa so (e dos processos que ele abriu).
unsafe fn do_processo(pid: u32) -> Result<IAudioClient> {
    let mut p = AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, ..Default::default() };
    p.Anonymous.ProcessLoopbackParams = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE };
    // o Windows tentaria soltar a memoria que e nossa: por isso o ManuallyDrop
    let mut v = ManuallyDrop::new(PROPVARIANT::default());
    let i = &mut *v.Anonymous.Anonymous;
    i.vt = VT_BLOB;
    i.Anonymous.blob = BLOB { cbSize: std::mem::size_of_val(&p) as u32, pBlobData: &mut p as *mut _ as *mut u8 };
    let (tx, rx) = std::sync::mpsc::channel();
    let h: IActivateAudioInterfaceCompletionHandler = Pronto(tx).into();
    let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v), &h)?;
    rx.recv_timeout(Duration::from_secs(5)).map_err(|_| Error::from(E_FAIL))?;
    let (mut hr, mut o) = (HRESULT(0), None);
    op.GetActivateResult(&mut hr, &mut o)?;
    hr.ok()?;
    o.ok_or(Error::from(E_FAIL))?.cast()
}

unsafe fn do_microfone() -> Result<IAudioClient> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    e.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)
}

/// Fica pegando o som ate mandarem parar. Se o aparelho ou o programa sumir, tenta de novo.
fn som(st: &Estado, t: &Mutex<Trilha>, f: Fonte) {
    liga_com();
    while !st.para.load(SeqCst) {
        let alvo = match f {
            Fonte::Processo(p) => Some(p),
            Fonte::Programa(n) => raiz(n),
            Fonte::Microfone => Some(0),
        };
        if let Some(p) = alvo {
            if let Err(e) = unsafe { ouve(st, t, f, p) } {
                st.desligados.fetch_add(1, SeqCst);
                if std::env::var("TG_AUTOTESTE").is_ok() {
                    eprintln!("som {}: {e}", t.lock().unwrap().nome);
                }
            }
        }
        for _ in 0..15 {
            if st.para.load(SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

unsafe fn ouve(st: &Estado, t: &Mutex<Trilha>, f: Fonte, pid: u32) -> Result<()> {
    let mic = matches!(f, Fonte::Microfone);
    let c = if mic { do_microfone()? } else { do_processo(pid)? };
    let fmt = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: 48_000, nAvgBytesPerSec: 192_000, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    let fl = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if mic { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, fl, 2_000_000, 0, &fmt, None)?;
    let ev = Owned::new(CreateEventW(None, false, false, None)?);
    c.SetEventHandle(*ev)?;
    let g: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    let mut vivo = std::time::Instant::now();
    let proc = if mic { None } else { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(|h| Owned::new(h)) };
    while !st.para.load(SeqCst) {
        WaitForSingleObject(*ev, 200);
        loop {
            let (mut p, mut n, mut fl, mut q) = (std::ptr::null_mut(), 0, 0, 0u64);
            if g.GetNextPacketSize()? == 0 {
                break;
            }
            g.GetBuffer(&mut p, &mut n, &mut fl, None, Some(&mut q))?;
            let q = if q == 0 { agora() - n as i64 * SEG / 48_000 } else { q as i64 };
            if n > 0 {
                let mut t = t.lock().unwrap();
                if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    t.poe(q, &vec![0; n as usize * 2]);
                } else {
                    t.poe(q, std::slice::from_raw_parts(p as *const i16, n as usize * 2));
                }
            }
            g.ReleaseBuffer(n)?;
        }
        // o programa fechou: volta e procura de novo
        if vivo.elapsed() > Duration::from_secs(3) {
            vivo = std::time::Instant::now();
            if proc.as_ref().is_some_and(|h| WaitForSingleObject(**h, 0) == WAIT_OBJECT_0) {
                break;
            }
        }
    }
    let _ = c.Stop();
    Ok(())
}

/// AAC 192 kbps: (configuracao, pacotes, amostras de sobra no comeco).
pub fn aac(s: &[i16]) -> R<(Vec<u8>, Vec<Vec<u8>>, u32)> {
    liga_com();
    unsafe { aac_(s) }.map_err(|e| format!("Não consegui gravar o som: {e}"))
}

unsafe fn aac_(s: &[i16]) -> Result<(Vec<u8>, Vec<Vec<u8>>, u32)> {
    let m: IMFTransform = CoCreateInstance(&AACMFTEncoder, None, CLSCTX_ALL)?;
    let tipo = |sub: &GUID| -> Result<IMFMediaType> {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, sub)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        Ok(t)
    };
    let e = tipo(&MFAudioFormat_PCM)?;
    e.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
    e.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 192_000)?;
    m.SetInputType(0, &e, 0)?;
    let o = tipo(&MFAudioFormat_AAC)?;
    o.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
    m.SetOutputType(0, &o, 0)?;
    // depois da estrutura do Windows (12 bytes) vem a configuracao do AAC
    let t = m.GetOutputCurrentType(0)?;
    let n = t.GetBlobSize(&MF_MT_USER_DATA).unwrap_or(0);
    let mut b = vec![0u8; n as usize];
    if n > 0 {
        t.GetBlob(&MF_MT_USER_DATA, &mut b, None)?;
    }
    let asc = b.get(12..14).map(|x| x.to_vec()).unwrap_or(vec![0x11, 0x90]);
    m.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
    m.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
    let tam = m.GetOutputStreamInfo(0)?.cbSize.max(4096);
    let mut out = vec![];
    let tira = |out: &mut Vec<Vec<u8>>| -> Result<()> {
        loop {
            let (x, d) = saida(&m, 0, Some(tam))?;
            let Some(x) = x else { return Ok(()) };
            if !d.is_empty() {
                out.push(d);
            }
            drop(x);
        }
    };
    let mut fim = s.to_vec();
    fim.resize(s.len().div_ceil(2048) * 2048, 0);
    for (i, c) in fim.chunks(2048 * 16).enumerate() {
        let x = amostra(std::slice::from_raw_parts(c.as_ptr() as *const u8, c.len() * 2))?;
        x.SetSampleTime(i as i64 * 1024 * 16 * SEG / 48_000)?;
        x.SetSampleDuration(c.len() as i64 / 2 * SEG / 48_000)?;
        m.ProcessInput(0, &x, 0)?;
        tira(&mut out)?;
    }
    m.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
    m.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
    tira(&mut out)?;
    // medido: o codificador do Windows ja entrega no tempo certo, sem sobra no comeco
    Ok((asc, out, 0))
}

unsafe fn amostra(d: &[u8]) -> Result<IMFSample> {
    let b = MFCreateMemoryBuffer(d.len() as u32)?;
    let mut p = std::ptr::null_mut();
    b.Lock(&mut p, None, None)?;
    std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
    b.Unlock()?;
    b.SetCurrentLength(d.len() as u32)?;
    let s = MFCreateSample()?;
    s.AddBuffer(&b)?;
    Ok(s)
}

/// Um pedaco pronto do codificador. `(None, _)` = ainda nao tem.
unsafe fn saida(m: &IMFTransform, id: u32, da: Option<u32>) -> Result<(Option<IMFSample>, Vec<u8>)> {
    let s = match da {
        Some(n) => {
            let s = MFCreateSample()?;
            s.AddBuffer(&MFCreateMemoryBuffer(n)?)?;
            Some(s)
        }
        None => None,
    };
    let mut o = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: id, pSample: ManuallyDrop::new(s), ..Default::default() }];
    let mut f = 0;
    let r = m.ProcessOutput(0, &mut o, &mut f);
    let s = ManuallyDrop::take(&mut o[0].pSample);
    drop(ManuallyDrop::take(&mut o[0].pEvents));
    match r {
        Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok((None, vec![])),
        Err(e) => return Err(e),
        Ok(()) => {}
    }
    let Some(s) = s else { return Ok((None, vec![])) };
    let b = s.ConvertToContiguousBuffer()?;
    let (mut p, mut n) = (std::ptr::null_mut(), 0);
    b.Lock(&mut p, None, Some(&mut n))?;
    let v = std::slice::from_raw_parts(p, n as usize).to_vec();
    b.Unlock()?;
    Ok((Some(s), v))
}

/* ---------- video ---------- */

fn texto(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// A placa com mais memoria propria: a dedicada, nunca o video integrado do processador.
/// Junto vem o nome da placa em que o monitor do jogo esta ligado, para o relatorio.
unsafe fn placa(mon: HMONITOR) -> (Option<IDXGIAdapter1>, String) {
    let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return (None, String::new()) };
    let l: Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)> = (0..).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok().map(|d| (a, d))).collect();
    let m = l.iter().find(|a| (0..).map_while(|i| a.0.EnumOutputs(i).ok()).any(|o| o.GetDesc().is_ok_and(|d| d.Monitor == mon))).map(|a| texto(&a.1.Description)).unwrap_or_default();
    let a = l.into_iter().filter(|a| a.1.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).max_by_key(|a| a.1.DedicatedVideoMemory).map(|a| a.0);
    (a, m)
}

struct D3d {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    luid: LUID,
    nome: String,
    monitor: String,
    video: bool,
}

unsafe fn d3d(hwnd: HWND) -> R<D3d> {
    let (a, monitor) = placa(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
    let mut ult = String::new();
    for (ad, tipo, fl) in [
        (a.as_ref(), D3D_DRIVER_TYPE_UNKNOWN, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT),
        (None, D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT),
        (None, D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT),
        (None, D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT),
        (None, D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT),
    ] {
        if tipo == D3D_DRIVER_TYPE_UNKNOWN && ad.is_none() {
            continue;
        }
        let ad: Option<IDXGIAdapter> = ad.and_then(|x| x.cast().ok());
        let (mut dev, mut ctx) = (None, None);
        match D3D11CreateDevice(ad.as_ref(), tipo, HMODULE::default(), fl, Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)) {
            Ok(()) => {
                let (Some(dev), Some(ctx)) = (dev, ctx) else { continue };
                if let Ok(m) = dev.cast::<ID3D11Multithread>() {
                    let _ = m.SetMultithreadProtected(true);
                }
                let x: IDXGIDevice = dev.cast().map_err(|e| e.to_string())?;
                let d = x.GetAdapter().and_then(|a| a.GetDesc()).map_err(|e| e.to_string())?;
                return Ok(D3d { dev, ctx, luid: d.AdapterLuid, nome: texto(&d.Description), monitor, video: fl.contains(D3D11_CREATE_DEVICE_VIDEO_SUPPORT) });
            }
            Err(e) => ult = e.to_string(),
        }
    }
    Err(format!("O Windows não abriu a placa de vídeo: {ult}"))
}

struct Cod {
    m: IMFTransform,
    api: Option<ICodecAPI>,
    /// Quando saiu o ultimo quadro-chave.
    chave: i64,
    ev: Option<IMFMediaEventGenerator>,
    ids: (u32, u32),
    pede: u32,
    da: Option<u32>,
    t0: i64,
    nome: String,
}

unsafe fn tipo_video(sub: &GUID, w: u32, h: u32, fps: u32) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, (fps as u64) << 32 | 1)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    Ok(t)
}

impl Cod {
    unsafe fn abre(a: &IMFActivate, d3: Option<&IMFDXGIDeviceManager>, w: u32, h: u32, c: &Cfg) -> Result<Cod> {
        let m: IMFTransform = a.ActivateObject()?;
        let at = m.GetAttributes().ok();
        let asin = at.as_ref().is_some_and(|x| x.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) != 0);
        if let Some(x) = &at {
            if asin {
                x.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            }
            let _ = x.SetUINT32(&MF_LOW_LATENCY, 1);
        }
        if let Some(d) = d3 {
            m.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, d.as_raw() as usize)?;
        }
        let (mut i, mut o) = ([0u32], [0u32]);
        let ids = if m.GetStreamIDs(&mut i, &mut o).is_ok() { (i[0], o[0]) } else { (0, 0) };
        let api = m.cast::<ICodecAPI>().ok();
        // uns codificadores leem as escolhas antes do formato, outros so depois: manda nas duas horas
        let escolhas = || {
            let Some(api) = &api else { return };
            let n = |g: &GUID, v: u32| { let _ = api.SetValue(g, &VARIANT::from(v)); };
            n(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32);
            n(&CODECAPI_AVEncCommonMeanBitRate, c.mbps * 1_000_000);
            n(&CODECAPI_AVEncCommonMaxBitRate, c.mbps * 1_500_000);
            n(&CODECAPI_AVEncMPVGOPSize, c.fps);
            n(&CODECAPI_AVEncMPVDefaultBPictureCount, 0);
            let _ = api.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
        };
        escolhas();
        let o = tipo_video(&MFVideoFormat_H264, w, h, c.fps)?;
        o.SetUINT32(&MF_MT_AVG_BITRATE, c.mbps * 1_000_000)?;
        o.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        if m.SetOutputType(ids.1, &o, 0).is_err() {
            o.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
            m.SetOutputType(ids.1, &o, 0)?;
        }
        m.SetInputType(ids.0, &tipo_video(&MFVideoFormat_NV12, w, h, c.fps)?, 0)?;
        escolhas();
        let inf = m.GetOutputStreamInfo(ids.1)?;
        let proprio = inf.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32 != 0;
        let _ = m.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
        m.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        m.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        let mut n = [0u16; 128];
        let mut k = 0;
        let _ = a.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut n, Some(&mut k));
        Ok(Cod { api, chave: 0, ev: if asin { Some(m.cast()?) } else { None }, m, ids, pede: 0, da: (!proprio).then_some(inf.cbSize.max(w * h * 2)), t0: 0, nome: String::from_utf16_lossy(&n[..k as usize]) })
    }

    unsafe fn sai(&mut self, st: &Estado, c: &Cfg) -> Result<bool> {
        let r = saida(&self.m, self.ids.1, self.da);
        if r.as_ref().is_err_and(|e| e.code() == MF_E_TRANSFORM_STREAM_CHANGE) {
            let t = self.m.GetOutputAvailableType(self.ids.1, 0)?;
            self.m.SetOutputType(self.ids.1, &t, 0)?;
            return Ok(true);
        }
        let (Some(s), d) = r? else { return Ok(false) };
        if d.is_empty() {
            return Ok(true);
        }
        if st.cab.lock().unwrap().is_empty() {
            if let Ok(t) = self.m.GetOutputCurrentType(self.ids.1) {
                let n = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).unwrap_or(0);
                let mut b = vec![0u8; n as usize];
                if n > 0 && t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut b, None).is_ok() {
                    *st.cab.lock().unwrap() = b;
                }
            }
        }
        let chave = s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0 || mp4::tem_idr(&d);
        let t = s.GetSampleTime()? + self.t0;
        if chave {
            self.chave = t;
        }
        st.poe_quadro(Quadro { t, dados: Arc::new(d), chave }, c.guarda);
        Ok(true)
    }

    /// Recolhe o que ficou pronto.
    unsafe fn recolhe(&mut self, st: &Estado, c: &Cfg) -> Result<()> {
        let Some(ev) = self.ev.clone() else {
            while self.sai(st, c)? {}
            return Ok(());
        };
        while let Ok(e) = ev.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
            match MF_EVENT_TYPE(e.GetType()? as i32) {
                x if x == METransformNeedInput => self.pede += 1,
                x if x == METransformHaveOutput => { self.sai(st, c)?; }
                _ => {}
            }
        }
        Ok(())
    }

    unsafe fn entra(&mut self, s: &IMFSample, t: i64, dur: i64) -> Result<()> {
        if self.t0 == 0 {
            self.t0 = t;
            self.chave = t;
        }
        // o clipe so pode comecar num quadro-chave: se o codificador nao mandar um por segundo, pede
        if t - self.chave > SEG * 3 / 2 {
            if let Some(a) = &self.api {
                let _ = a.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32));
            }
        }
        s.SetSampleTime(t - self.t0)?;
        s.SetSampleDuration(dur)?;
        self.m.ProcessInput(self.ids.0, s, 0)?;
        self.pede = self.pede.saturating_sub(1);
        Ok(())
    }
}

/// Os codificadores, do melhor para o pior. `true` = na placa.
unsafe fn codificadores(luid: LUID, processador: bool) -> Vec<(IMFActivate, bool)> {
    let mut v = vec![];
    let e = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_NV12 };
    let o = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
    for hw in [true, false] {
        // o do processador so existe para o teste automatico: no PC da pessoa, ele pesaria no jogo
        if !hw && !processador {
            continue;
        }
        let mut at = None;
        if hw && MFCreateAttributes(&mut at, 1).is_ok() {
            if let Some(a) = &at {
                let _ = a.SetBlob(&MFT_ENUM_ADAPTER_LUID, std::slice::from_raw_parts(&luid as *const _ as *const u8, 8));
            }
        }
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        let fl = if hw { MFT_ENUM_FLAG_HARDWARE } else { MFT_ENUM_FLAG_SYNCMFT } | MFT_ENUM_FLAG_SORTANDFILTER;
        if MFTEnum2(MFT_CATEGORY_VIDEO_ENCODER, fl, Some(&e), Some(&o), at.as_ref(), &mut p, &mut n).is_ok() && !p.is_null() {
            for i in 0..n as usize {
                if let Some(a) = (*p.add(i)).take() {
                    v.push((a, hw));
                }
            }
            CoTaskMemFree(Some(p as _));
        }
    }
    v
}

/// Passa a imagem do jogo para o formato do codificador, dentro da placa.
struct Conv {
    vd: ID3D11VideoDevice,
    vc: ID3D11VideoContext,
    en: ID3D11VideoProcessorEnumerator,
    vp: ID3D11VideoProcessor,
}

fn encaixa(de: (u32, u32), para: (u32, u32)) -> RECT {
    let k = (para.0 as f64 / de.0 as f64).min(para.1 as f64 / de.1 as f64);
    let (w, h) = (((de.0 as f64 * k).round() as i32 + 1) & !1, ((de.1 as f64 * k).round() as i32 + 1) & !1);
    let (w, h) = (w.min(para.0 as i32), h.min(para.1 as i32));
    let (x, y) = (((para.0 as i32 - w) / 2) & !1, ((para.1 as i32 - h) / 2) & !1);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

impl Conv {
    unsafe fn nova(d: &D3d, de: (u32, u32), para: (u32, u32), fps: u32) -> Result<Conv> {
        let (vd, vc): (ID3D11VideoDevice, ID3D11VideoContext) = (d.dev.cast()?, d.ctx.cast()?);
        let r = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
        let en = vd.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: r, InputWidth: de.0, InputHeight: de.1, OutputFrameRate: r, OutputWidth: para.0, OutputHeight: para.1, Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED })?;
        let vp = vd.CreateVideoProcessor(&en, 0)?;
        vc.VideoProcessorSetStreamFrameFormat(&vp, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
        // sem "melhorias" da placa: a imagem sai como no jogo
        vc.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
        vc.VideoProcessorSetStreamSourceRect(&vp, 0, true, Some(&RECT { left: 0, top: 0, right: de.0 as i32, bottom: de.1 as i32 }));
        vc.VideoProcessorSetStreamDestRect(&vp, 0, true, Some(&encaixa(de, para)));
        vc.VideoProcessorSetOutputTargetRect(&vp, true, Some(&RECT { left: 0, top: 0, right: para.0 as i32, bottom: para.1 as i32 }));
        if let Ok(c) = vc.cast::<ID3D11VideoContext1>() {
            c.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            c.VideoProcessorSetOutputColorSpace1(&vp, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
        }
        Ok(Conv { vd, vc, en, vp })
    }
    unsafe fn passa(&self, de: &ID3D11Texture2D, para: &ID3D11Texture2D, camada: u32) -> Result<()> {
        let mut t = D3D11_TEXTURE2D_DESC::default();
        para.GetDesc(&mut t);
        let mut i = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
        i.Anonymous.Texture2D = D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 };
        let mut o = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: if t.ArraySize > 1 { D3D11_VPOV_DIMENSION_TEXTURE2DARRAY } else { D3D11_VPOV_DIMENSION_TEXTURE2D }, ..Default::default() };
        if t.ArraySize > 1 {
            o.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: camada, ArraySize: 1 };
        }
        let (mut vi, mut vo) = (None, None);
        self.vd.CreateVideoProcessorInputView(de, &self.en, &i, Some(&mut vi))?;
        self.vd.CreateVideoProcessorOutputView(para, &self.en, &o, Some(&mut vo))?;
        let mut s = [D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(vi), ..Default::default() }];
        let r = self.vc.VideoProcessorBlt(&self.vp, vo.as_ref(), 0, &s);
        drop(ManuallyDrop::take(&mut s[0].pInputSurface));
        r
    }
}

/// Sem ajuda da placa: le a imagem e converte no processador (mais pesado, so quando nao tem outro jeito).
unsafe fn no_processador(d: &D3d, copia: &mut Option<(ID3D11Texture2D, u32, u32)>, tex: &ID3D11Texture2D, de: (u32, u32), para: (u32, u32), nv: &mut Vec<u8>) -> Result<()> {
    let mut t = D3D11_TEXTURE2D_DESC::default();
    tex.GetDesc(&mut t);
    if copia.as_ref().is_none_or(|c| (c.1, c.2) != (t.Width, t.Height)) {
        let mut x = None;
        d.dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, MipLevels: 1, ArraySize: 1, ..t }, None, Some(&mut x))?;
        *copia = x.map(|x| (x, t.Width, t.Height));
    }
    let c = &copia.as_ref().unwrap().0;
    d.ctx.CopyResource(c, tex);
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    d.ctx.Map(c, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
    let (w, h) = (para.0 as usize, para.1 as usize);
    nv.clear();
    nv.resize(w * h * 3 / 2, 128);
    nv[..w * h].fill(16);
    let r = encaixa(de, para);
    let (rw, rh) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let xs: Vec<usize> = (0..rw).map(|x| (x * de.0 as usize / rw).min(t.Width as usize - 1) * 4).collect();
    let src = m.pData as *const u8;
    let (y0, uv) = nv.split_at_mut(w * h);
    for y in 0..rh {
        let l = std::slice::from_raw_parts(src.add((y * de.1 as usize / rh).min(t.Height as usize - 1) * m.RowPitch as usize), t.Width as usize * 4);
        let dy = &mut y0[(y + r.top as usize) * w + r.left as usize..][..rw];
        for (o, x) in dy.iter_mut().zip(&xs) {
            let (b, g, r) = (l[*x] as i32, l[x + 1] as i32, l[x + 2] as i32);
            *o = (16 + ((47 * r + 157 * g + 16 * b + 128) >> 8)) as u8;
        }
        if y % 2 == 0 {
            let duv = &mut uv[((y + r.top as usize) / 2) * w + r.left as usize..][..rw];
            for (o, x) in duv.chunks_exact_mut(2).zip(xs.iter().step_by(2)) {
                let (b, g, r) = (l[*x] as i32, l[x + 1] as i32, l[x + 2] as i32);
                o[0] = (128 + ((-26 * r - 87 * g + 112 * b + 128) >> 8)) as u8;
                o[1] = (128 + ((112 * r - 102 * g - 10 * b + 128) >> 8)) as u8;
            }
        }
    }
    d.ctx.Unmap(c, 0);
    Ok(())
}

unsafe fn textura(f: &Direct3D11CaptureFrame) -> Result<ID3D11Texture2D> {
    f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()
}

/// Le uma imagem da placa: (dados, bytes por linha).
unsafe fn le(d: &D3d, t: &ID3D11Texture2D, camada: u32) -> Result<(Vec<u8>, usize)> {
    let mut x = D3D11_TEXTURE2D_DESC::default();
    t.GetDesc(&mut x);
    let mut c = None;
    d.dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, MipLevels: 1, ArraySize: 1, ..x }, None, Some(&mut c))?;
    let c = c.ok_or(Error::from(E_FAIL))?;
    d.ctx.CopySubresourceRegion(&c, 0, 0, 0, 0, t, camada * x.MipLevels, None);
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    d.ctx.Map(&c, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
    let v = std::slice::from_raw_parts(m.pData as *const u8, m.RowPitch as usize * x.Height as usize).to_vec();
    d.ctx.Unmap(&c, 0);
    Ok((v, m.RowPitch as usize))
}

/// A imagem convertida pela placa e a mesma do jogo? Compara a luz em varios pontos.
unsafe fn confere(d: &D3d, de: (&ID3D11Texture2D, (u32, u32)), para: (&ID3D11Texture2D, u32, (u32, u32))) -> Result<f64> {
    let ((a, pa), (b, pb)) = (le(d, de.0, 0)?, le(d, para.0, para.1)?);
    let r = encaixa(de.1, para.2);
    let (rw, rh) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let mut soma = 0.0;
    for gy in 0..12usize {
        for gx in 0..16usize {
            // media de um quadradinho de 8 pontos, para o tamanho diferente nao atrapalhar
            let (mut x, mut y) = (0.0, 0.0);
            for k in 0..64usize {
                let (fx, fy) = ((gx * 8 + k % 8) as f64 / 128.0 + 0.003, (gy * 8 + k / 8) as f64 / 96.0 + 0.004);
                let i = (fy * de.1 .1 as f64) as usize * pa + (fx * de.1 .0 as f64) as usize * 4;
                let p = a.get(i..i + 3).ok_or(Error::from(E_FAIL))?;
                x += 16.0 + (47.0 * p[2] as f64 + 157.0 * p[1] as f64 + 16.0 * p[0] as f64) / 256.0;
                y += *b.get((r.top as usize + (fy * rh as f64) as usize) * pb + r.left as usize + (fx * rw as f64) as usize).ok_or(Error::from(E_FAIL))? as f64;
            }
            soma += (x - y).abs() / 64.0;
        }
    }
    Ok(soma / 192.0)
}

struct Tela {
    pool: Direct3D11CaptureFramePool,
    ses: GraphicsCaptureSession,
    tam: windows::Graphics::SizeInt32,
}
impl Drop for Tela {
    fn drop(&mut self) {
        let _ = self.ses.Close();
        let _ = self.pool.Close();
    }
}

const BGRA: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

unsafe fn captura(dev: &IDirect3DDevice, hwnd: HWND, fps: u32) -> Result<Tela> {
    let i = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let it: GraphicsCaptureItem = i.CreateForWindow(hwnd)?;
    let tam = it.Size()?;
    // duas na fila: com uma so, num monitor de 60 Hz metade dos quadros se perdia
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(dev, BGRA, 2, tam)?;
    let ses = pool.CreateCaptureSession(&it)?;
    // sem a borda amarela em volta do jogo (Windows 11)
    if let Ok(o) = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless) {
        let _ = o.get();
    }
    let _ = ses.SetIsBorderRequired(false);
    let _ = ses.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: SEG / fps as i64 / 2 });
    ses.StartCapture()?;
    Ok(Tela { pool, ses, tam })
}

/// Imagens que voltam sozinhas para a fila quando o codificador termina de usar.
unsafe fn alocador(m: &IMFDXGIDeviceManager, liga: u32, tam: (u32, u32), fps: u32) -> Result<IMFVideoSampleAllocatorEx> {
    let mut p = std::ptr::null_mut();
    MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut p)?;
    let a = IMFVideoSampleAllocatorEx::from_raw(p);
    a.SetDirectXManager(m)?;
    let mut at = None;
    MFCreateAttributes(&mut at, 2)?;
    let at = at.ok_or(Error::from(E_FAIL))?;
    at.SetUINT32(&MF_SA_D3D11_BINDFLAGS, liga)?;
    at.SetUINT32(&MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT.0 as u32)?;
    a.InitializeSampleAllocatorEx(4, 8, &at, &tipo_video(&MFVideoFormat_NV12, tam.0, tam.1, fps)?)?;
    // ja pega uma, para saber agora se funciona
    drop(a.AllocateSample()?);
    Ok(a)
}

unsafe fn nova_textura(d: &D3d, tam: (u32, u32), nv12: bool) -> Result<ID3D11Texture2D> {
    let t = D3D11_TEXTURE2D_DESC {
        Width: tam.0, Height: tam.1, MipLevels: 1, ArraySize: 1,
        Format: if nv12 { DXGI_FORMAT_NV12 } else { DXGI_FORMAT_B8G8R8A8_UNORM },
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, CPUAccessFlags: 0, MiscFlags: 0,
    };
    let mut x = None;
    d.dev.CreateTexture2D(&t, None, Some(&mut x))?;
    x.ok_or(Error::from(E_FAIL))
}

/// Quem transforma a imagem em video.
enum Motor {
    /// Direto no driver da NVIDIA.
    Nvidia(crate::nvenc::Nv),
    /// O codificador da placa pelo Windows (AMD, Intel, ou se o direto falhar).
    Windows(Cod, IMFVideoSampleAllocatorEx),
    /// So no teste automatico.
    Processador(Cod),
}

enum Fim {
    Acabou,
    /// Vai para este nivel (ou o mesmo, se o jogo mudou de tamanho).
    Nivel(usize),
}

fn cpu() -> i64 {
    unsafe {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        let _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d);
        [t[2], t[3]].iter().map(|x| (x.dwHighDateTime as i64) << 32 | x.dwLowDateTime as i64).sum()
    }
}

fn meio(v: &mut [f32]) -> (f32, f32) {
    v.sort_by(f32::total_cmp);
    (v.get(v.len() / 2).copied().unwrap_or(0.0), v.last().copied().unwrap_or(0.0))
}

unsafe fn video(st: &Estado, alvo: Alvo, cfg: &Cfg) -> R<()> {
    let hwnd = HWND(alvo.hwnd as _);
    let s = |e: Error| format!("A gravação não começou: {e}");
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        return Err("Esta versão do Windows não deixa gravar a tela.".into());
    }
    let d = d3d(hwnd)?;
    if let Ok(x) = d.dev.cast::<IDXGIDevice>() {
        // o jogo passa na frente na placa: se faltar tempo, quem espera e a gravacao
        let _ = x.SetGPUThreadPriority(-2);
    }
    st.linha(format!("placa: {} · monitor do jogo ligado em: {}", d.nome, if d.monitor.is_empty() { "?" } else { &d.monitor }));
    let wd: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&d.dev.cast::<IDXGIDevice>().map_err(s)?).and_then(|x| x.cast()).map_err(s)?;
    let niveis = cfg.niveis();
    let mut n = if cfg.direto { niveis.len() - 1 } else { 0 };
    let mut freio = Freio { freou: cfg.direto, ..Default::default() };
    loop {
        let (altura, fps, mbps) = niveis[n];
        st.nivel.store(n as u32, SeqCst);
        freio.troca();
        match nivel(st, alvo, cfg, &d, &wd, (altura, fps, mbps), (n, niveis.len() - 1), &mut freio)? {
            Fim::Acabou => return Ok(()),
            Fim::Nivel(x) => {
                if x < n {
                    *st.freio.lock().unwrap() = freio.motivo.clone();
                }
                n = x;
            }
        }
    }
}

/// Grava num nivel de qualidade ate o jogo fechar, o freio agir ou o jogo mudar de tamanho.
unsafe fn nivel(st: &Estado, alvo: Alvo, cfg: &Cfg, d: &D3d, wd: &IDirect3DDevice, (altura, fps, mbps): (u32, u32, u32), (n, ultimo): (usize, usize), freio: &mut Freio) -> R<Fim> {
    let hwnd = HWND(alvo.hwnd as _);
    let s = |e: Error| format!("A gravação não começou: {e}");
    let teste = std::env::var("TG_AUTOTESTE").is_ok();
    let mut tela = captura(wd, hwnd, fps).map_err(s)?;
    // a primeira imagem diz o tamanho de verdade
    let mut ini = std::time::Instant::now();
    let pri = loop {
        st.pulso.store(agora(), SeqCst);
        // minimizado nao manda imagem: isso nao e defeito
        if IsIconic(hwnd).as_bool() {
            ini = std::time::Instant::now();
        }
        if st.para.load(SeqCst) || !IsWindow(Some(hwnd)).as_bool() {
            return Ok(Fim::Acabou);
        }
        if let Ok(f) = tela.pool.TryGetNextFrame() {
            break f;
        }
        if ini.elapsed() > Duration::from_secs(60) {
            return Err("O jogo não entregou imagem para gravar. No jogo, escolha \"sem bordas\" no modo de tela.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let c = pri.ContentSize().map_err(s)?;
    let de = (c.Width.max(64) as u32, c.Height.max(64) as u32);
    let k = (altura as f64 / de.1 as f64).min(1.0);
    let mut tam = ((((de.0 as f64 * k) as u32) & !1).clamp(64, 4096), (((de.1 as f64 * k) as u32) & !1).max(64));
    let conv = if d.video { Conv::nova(d, de, tam, fps).ok() } else { None };
    // `fonte`: a imagem ja pronta para codificar. Se o jogo nao mandar nada novo, ela e usada de novo
    let fonte = match &conv {
        Some(_) => nova_textura(d, tam, true),
        None => {
            tam = if teste && std::env::var("TG_NVENC").is_err() { tam } else { (de.0 & !1, de.1 & !1) };
            nova_textura(d, de, false)
        }
    }.map_err(s)?;

    // direto na NVIDIA; se nao der, o caminho do Windows, sempre na placa
    let mut falhas = vec![];
    let mut motor = None;
    match crate::nvenc::Nv::abre(&d.dev, &fonte, conv.is_none(), tam, fps, mbps) {
        Ok(x) => motor = Some(Motor::Nvidia(x)),
        Err(e) => falhas.push(e),
    }
    let c2 = Cfg { fps, mbps, ..cfg.clone() };
    if let (None, Some(_)) = (&motor, &conv) {
        let (mut dm, mut x) = (None, 0);
        if MFCreateDXGIDeviceManager(&mut x, &mut dm).is_ok() {
            if let Some(m) = dm.filter(|m| m.ResetDevice(&d.dev, x).is_ok()) {
                let a = [D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0, D3D11_BIND_RENDER_TARGET.0].iter().find_map(|l| alocador(&m, *l as u32, tam, fps).map_err(|e| falhas.push(format!("alocador: {e}"))).ok());
                for (at, _) in codificadores(d.luid, false).into_iter().filter(|_| a.is_some()) {
                    match Cod::abre(&at, Some(&m), tam.0, tam.1, &c2) {
                        Ok(x) => { motor = Some(Motor::Windows(x, a.clone().unwrap())); break }
                        Err(e) => falhas.push(e.to_string()),
                    }
                }
            }
        }
    }
    if motor.is_none() && teste {
        motor = codificadores(d.luid, true).into_iter().filter(|x| !x.1).find_map(|(at, _)| Cod::abre(&at, None, tam.0, tam.1, &c2).ok()).map(Motor::Processador);
    }
    let Some(mut motor) = motor else {
        return Err(format!("A placa de vídeo não aceitou gravar, então não gravei. ({})", falhas.join("; ")));
    };
    let quem = match &motor { Motor::Nvidia(x) => format!("NVENC {}", x.versao), Motor::Windows(c, _) | Motor::Processador(c) => c.nome.clone() };
    st.placa.store(!matches!(motor, Motor::Processador(_)), SeqCst);
    *st.quem.lock().unwrap() = format!("{} ({quem})", d.nome);
    st.recomeca(tam);
    st.linha(format!("nível {n}: {}x{} a {fps} quadros, {mbps} Mbps, com {quem}{}{}", tam.0, tam.1, if conv.is_some() { "" } else { ", sem conversão na placa" }, if falhas.is_empty() { String::new() } else { format!(" (tentou: {})", falhas.join("; ")) }));

    let per = SEG / fps as i64;
    let (mut prox, mut novo) = (agora(), Some(pri));
    let (mut copia, mut nv) = (None, vec![]);
    let (mut conferido, mut erros, mut parado) = (false, 0u32, None::<std::time::Instant>);
    let (mut m, mut vp, mut va) = (Medida::default(), Vec::<f32>::new(), Vec::<f32>::new());
    let (mut t_seg, mut t_cpu) = (agora(), cpu());
    let ms = |a: i64| (agora() - a) as f32 / 10_000.0;
    while !st.para.load(SeqCst) {
        st.pulso.store(agora(), SeqCst);
        prox += per;
        let f = prox - agora();
        if f > 0 {
            std::thread::sleep(Duration::from_nanos(f as u64 * 100));
        } else if f < -per * 4 {
            // ficou para tras: pula, em vez de correr atras do prejuizo
            m.perdidos += (-f / per) as u32;
            prox = agora();
        }
        va.push(((agora() - prox).max(0) as f32 / 10_000.0).min(1000.0));

        // um segundo fechado: mede e decide
        if agora() - t_seg >= SEG {
            let (dt, c) = ((agora() - t_seg) as f32, cpu());
            // juntar o som de um clipe usa o processador por um instante: nao e a captura pesando
            m.cpu = if st.salvando.load(SeqCst) { 0.0 } else { (c - t_cpu) as f32 / dt * 100.0 };
            (t_seg, t_cpu) = (agora(), c);
            (m.placa, m.placa_max) = meio(&mut vp);
            (m.atraso, m.atraso_max) = meio(&mut va);
            vp.clear();
            va.clear();
            m.frente = na_frente(alvo) || teste;
            st.frente.store(m.frente, SeqCst);
            st.perdidos.fetch_add(m.perdidos as u64, SeqCst);
            let a = if cfg.direto { Acao::Nada } else { freio.passo(&m, fps, n, ultimo) };
            st.linha(format!("n{n} imagens {} gravados {} perdidos {} placa {:.1}/{:.0} ms atraso {:.1}/{:.0} ms processador {:.0}%{}", m.novos, m.quadros, m.perdidos, m.placa, m.placa_max, m.atraso, m.atraso_max, m.cpu, if m.frente { "" } else { " (fora do jogo)" }));
            m = Medida::default();
            if !IsWindow(Some(hwnd)).as_bool() {
                break;
            }
            match a {
                Acao::Nada => {}
                Acao::Sobe => { st.linha("folgado: sobe a qualidade".into()); return Ok(Fim::Nivel(n + 1)) }
                Acao::Desce => { st.linha(format!("freio: {} · baixa a qualidade", freio.motivo)); return Ok(Fim::Nivel(n - 1)) }
                Acao::Para => {
                    *st.freio.lock().unwrap() = freio.motivo.clone();
                    st.linha(format!("freio: {} · desliga", freio.motivo));
                    return Err(PESOU.into());
                }
            }
        }

        let t = agora();
        let r = (|| -> R<bool> {
            let e = |x: Error| x.to_string();
            // primeiro recolhe o anterior: so depois a imagem pode ser trocada
            let mut livre = true;
            match &mut motor {
                Motor::Nvidia(x) => if let Some((v, t, chave)) = x.recolhe()? {
                    st.poe_quadro(Quadro { dados: Arc::new(v), t, chave }, cfg.guarda);
                    m.quadros += 1;
                },
                Motor::Windows(x, _) | Motor::Processador(x) => {
                    let a = st.quadros.load(SeqCst);
                    x.recolhe(st, &c2).map_err(e)?;
                    livre = x.ev.is_none() || x.pede > 0;
                    m.quadros += (st.quadros.load(SeqCst) - a) as u32;
                }
            }
            if novo.is_none() {
                while let Ok(f) = tela.pool.TryGetNextFrame() {
                    if let Some(v) = novo.replace(f) {
                        let _ = v.Close();
                    }
                }
            }
            if let Some(f) = novo.take() {
                m.novos += 1;
                st.novos.fetch_add(1, SeqCst);
                let ct = f.ContentSize().map_err(e)?;
                if (ct.Width, ct.Height) != (c.Width, c.Height) && ct.Width >= 64 && ct.Height >= 64 {
                    let _ = f.Close();
                    return Err("tamanho".into());
                }
                let x = (|| -> Result<()> {
                    let tex = textura(&f)?;
                    match &conv {
                        Some(k) => k.passa(&tex, &fonte, 0)?,
                        None => {
                            let q = D3D11_BOX { left: 0, top: 0, front: 0, right: de.0, bottom: de.1, back: 1 };
                            d.ctx.CopySubresourceRegion(&fonte, 0, 0, 0, 0, &tex, 0, Some(&q));
                        }
                    }
                    if !conferido && conv.is_some() {
                        conferido = true;
                        let e = confere(d, (&tex, de), (&fonte, 0, tam))?;
                        st.linha(format!("conversão na placa: diferença {e:.1}"));
                        if e > 14.0 {
                            return Err(Error::new(E_FAIL, "a placa entregou a imagem errada"));
                        }
                    }
                    Ok(())
                })();
                // devolve logo, para o Windows nao esperar pela gravacao
                let _ = f.Close();
                x.map_err(e)?;
            }
            if !livre {
                return Ok(false);
            }
            match &mut motor {
                Motor::Nvidia(x) => x.manda(prox)?,
                Motor::Windows(x, a) => {
                    let q = a.AllocateSample().map_err(e)?;
                    let b = q.GetBufferByIndex(0).map_err(e)?;
                    let g: IMFDXGIBuffer = b.cast().map_err(e)?;
                    let mut p = std::ptr::null_mut();
                    g.GetResource(&ID3D11Texture2D::IID, &mut p).map_err(e)?;
                    d.ctx.CopySubresourceRegion(&ID3D11Texture2D::from_raw(p), g.GetSubresourceIndex().map_err(e)?, 0, 0, 0, &fonte, 0, None);
                    b.SetCurrentLength(b.GetMaxLength().map_err(e)?).map_err(e)?;
                    x.entra(&q, prox, per).map_err(e)?;
                }
                Motor::Processador(x) => {
                    if conv.is_some() {
                        let (v, p) = le(d, &fonte, 0).map_err(e)?;
                        nv.clear();
                        v.chunks(p).for_each(|l| nv.extend_from_slice(&l[..tam.0 as usize]));
                    } else {
                        no_processador(d, &mut copia, &fonte, de, tam, &mut nv).map_err(e)?;
                    }
                    x.entra(&amostra(&nv).map_err(e)?, prox, per).map_err(e)?;
                }
            }
            Ok(true)
        })();
        vp.push(ms(t));
        match r {
            Ok(true) => (erros, parado) = (0, None),
            Ok(false) => {
                m.perdidos += 1;
                if parado.get_or_insert_with(std::time::Instant::now).elapsed() > Duration::from_secs(4) {
                    return Err("A placa de vídeo parou de responder à gravação.".into());
                }
            }
            Err(e) if e == "tamanho" => {
                st.linha("o jogo mudou de tamanho: recomeça".into());
                std::thread::sleep(Duration::from_millis(500));
                return Ok(Fim::Nivel(n));
            }
            Err(e) => {
                m.perdidos += 1;
                erros += 1;
                if erros == 1 {
                    st.linha(format!("erro: {e}"));
                }
                if erros > fps {
                    return Err(format!("A gravação parou: {e}"));
                }
            }
        }
    }
    match &motor {
        Motor::Nvidia(_) => {}
        Motor::Windows(x, _) | Motor::Processador(x) => {
            let _ = x.m.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(x) = x.m.cast::<IMFShutdown>() {
                let _ = x.Shutdown();
            }
        }
    }
    tela.tam = c;
    Ok(Fim::Acabou)
}
