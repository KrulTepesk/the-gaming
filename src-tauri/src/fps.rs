//! Compara os quadros por segundo do jogo com e sem a gravacao, contando os avisos que o proprio Windows da
//! quando um programa entrega uma imagem (o mesmo caminho do PresentMon). Nada entra no jogo.
use crate::grava::SEG;
use serde_json::{json, Value};

/// (media, 1% pior) dos quadros entre `de` e `ate`.
pub fn conta(t: &[i64], de: i64, ate: i64) -> Option<(f64, f64)> {
    let v: Vec<i64> = t.iter().copied().filter(|x| (de..ate).contains(x)).collect();
    if v.len() < 30 {
        return None;
    }
    let mut d: Vec<i64> = v.windows(2).map(|x| x[1] - x[0]).collect();
    let m = d.iter().sum::<i64>() as f64 / d.len() as f64;
    d.sort_unstable_by_key(|x| std::cmp::Reverse(*x));
    let n = (d.len() / 100).max(1);
    let p = d[..n].iter().sum::<i64>() as f64 / n as f64;
    Some((SEG as f64 / m, SEG as f64 / p.max(1.0)))
}

/// `fases`: (gravando, de, ate).
pub fn resultado(t: &[i64], fases: &[(bool, i64, i64)]) -> Result<Value, String> {
    let f = |g: bool| -> Option<(f64, f64)> {
        let v: Vec<(f64, f64)> = fases.iter().filter(|x| x.0 == g).filter_map(|x| conta(t, x.1, x.2)).collect();
        (v.len() * 2 == fases.len()).then(|| (v.iter().map(|x| x.0).sum::<f64>() / v.len() as f64, v.iter().map(|x| x.1).sum::<f64>() / v.len() as f64))
    };
    let (Some(s), Some(c)) = (f(false), f(true)) else { return Err("Não consegui contar os quadros desse jogo. Deixe ele aberto na frente durante o teste.".into()) };
    // o quanto o jogo variou sozinho, sem mudar nada: abaixo disso, a diferenca nao quer dizer nada
    let sem: Vec<f64> = fases.iter().filter(|x| !x.0).filter_map(|x| conta(t, x.1, x.2)).map(|x| x.0).collect();
    let varia = sem.iter().fold(0.0f64, |m, x| m.max((x - s.0).abs())) / s.0 * 100.0;
    Ok(json!({"sem": s.0, "com": c.0, "sem1": s.1, "com1": c.1, "perda": (1.0 - c.0 / s.0) * 100.0, "varia": varia, "quando": crate::db::now()}))
}

#[cfg(not(windows))]
pub fn ajudante(_: &[String]) {}
#[cfg(not(windows))]
pub fn chama(_: u32, _: u64, arq: &std::path::Path) -> Result<(), String> {
    // de mentira: 120 quadros por segundo
    let t = crate::grava::agora();
    std::fs::write(arq, (0..9000i64).flat_map(|i| (t + i * SEG / 120).to_le_bytes()).collect::<Vec<u8>>()).map_err(|e| e.to_string())?;
    std::fs::write(arq.with_extension("vai"), "ok").map_err(|e| e.to_string())
}

#[cfg(windows)]
pub use imp::*;
#[cfg(windows)]
mod imp {
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::sync::Mutex;
    use windows::core::{w, GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Diagnostics::Etw::*;

    static PID: AtomicU32 = AtomicU32::new(0);
    static T: Mutex<Vec<i64>> = Mutex::new(vec![]);
    const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
    const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
    const NOME: PCWSTR = w!("TsuzukuFPS");

    unsafe extern "system" fn cada(e: *mut EVENT_RECORD) {
        let h = &(*e).EventHeader;
        if h.ProcessId != PID.load(Relaxed) {
            return;
        }
        let ok = h.ProviderId == DXGI && matches!(h.EventDescriptor.Id, 42 | 55) || h.ProviderId == D3D9 && h.EventDescriptor.Id == 1;
        if ok {
            T.lock().unwrap().push(h.TimeStamp);
        }
    }

    /// Roda como administrador, so durante o teste: `--mede-fps PID SEGUNDOS ARQUIVO`.
    pub fn ajudante(a: &[String]) {
        let (Some(pid), Some(seg), Some(arq)) = (a.first().and_then(|x| x.parse().ok()), a.get(1).and_then(|x| x.parse::<u64>().ok()), a.get(2)) else { return };
        let arq = Path::new(arq);
        PID.store(pid, Relaxed);
        let r = unsafe { mede(seg.min(180), arq) };
        if let Err(e) = r {
            let _ = std::fs::write(arq.with_extension("vai"), format!("erro {e}"));
        }
    }

    unsafe fn mede(seg: u64, arq: &Path) -> Result<(), String> {
        #[repr(C)]
        struct P(EVENT_TRACE_PROPERTIES, [u16; 64]);
        let props = || {
            let mut p: P = std::mem::zeroed();
            p.0.Wnode.BufferSize = std::mem::size_of::<P>() as u32;
            p.0.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            p.0.Wnode.ClientContext = 1; // o mesmo relogio da gravacao
            p.0.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
            p.0.BufferSize = 64;
            p.0.MinimumBuffers = 16;
            p.0.FlushTimer = 1;
            p.0.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            p
        };
        // sobrou de um teste interrompido
        let mut p = props();
        let _ = ControlTraceW(CONTROLTRACE_HANDLE::default(), NOME, &mut p.0, EVENT_TRACE_CONTROL_STOP);
        let (mut h, mut p) = (CONTROLTRACE_HANDLE::default(), props());
        let e = StartTraceW(&mut h, NOME, &mut p.0);
        if e != ERROR_SUCCESS {
            return Err(format!("{}", e.0));
        }
        for g in [DXGI, D3D9] {
            let _ = EnableTraceEx2(h, &g, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, 4, 0, 0, 0, None);
        }
        let mut l = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(NOME.0 as *mut u16), ..Default::default() };
        l.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        l.Anonymous2.EventRecordCallback = Some(cada);
        let t = OpenTraceW(&mut l);
        let fio = std::thread::spawn(move || { let _ = ProcessTrace(&[t], None, None); });
        let _ = std::fs::write(arq.with_extension("vai"), "ok");
        std::thread::sleep(std::time::Duration::from_secs(seg));
        let mut p = props();
        let _ = ControlTraceW(h, NOME, &mut p.0, EVENT_TRACE_CONTROL_STOP);
        let _ = CloseTrace(t);
        let _ = fio.join();
        let mut f = 0;
        let _ = windows::Win32::System::Performance::QueryPerformanceFrequency(&mut f);
        let mut v = T.lock().unwrap().clone();
        v.sort_unstable();
        let b: Vec<u8> = v.iter().flat_map(|x| ((*x as i128 * 10_000_000 / f.max(1) as i128) as i64).to_le_bytes()).collect();
        let tmp = arq.with_extension("tmp");
        std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, arq)).map_err(|e| e.to_string())
    }

    /// Abre o ajudante. O Windows pede a permissao uma vez.
    pub fn chama(pid: u32, seg: u64, arq: &Path) -> Result<(), String> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let exe = w(&std::env::current_exe().map_err(|e| e.to_string())?.display().to_string());
        let a = w(&format!("--mede-fps {pid} {seg} \"{}\"", arq.display()));
        let r = unsafe { ShellExecuteW(None, w!("runas"), PCWSTR(exe.as_ptr()), PCWSTR(a.as_ptr()), None, SW_HIDE) };
        if r.0 as usize <= 32 { Err("Para contar os quadros, o Windows precisa da sua permissão. O teste foi cancelado.".into()) } else { Ok(()) }
    }
}

#[cfg(test)]
#[test]
fn compara() {
    let mut t = vec![];
    let mut x = 0;
    for f in [100i64, 80, 100, 80] {
        for i in 0..f * 10 {
            x += SEG / f + if i % 100 == 0 { SEG / 50 } else { 0 };
            t.push(x);
        }
    }
    let q = |i: usize| t[..i].last().copied().unwrap_or(0);
    let r = resultado(&t, &[(false, 0, q(1000)), (true, q(1000), q(1800)), (false, q(1800), q(2800)), (true, q(2800), q(3600))]).unwrap();
    assert!((r["sem"].as_f64().unwrap() - 98.0).abs() < 1.0 && (r["com"].as_f64().unwrap() - 78.7).abs() < 1.0, "{r}");
    assert!((r["perda"].as_f64().unwrap() - 19.7).abs() < 1.0 && r["sem1"].as_f64().unwrap() < 40.0 && r["varia"].as_f64().unwrap() < 1.0, "{r}");
    assert!(resultado(&t[..20], &[(false, 0, SEG), (true, SEG, 2 * SEG)]).is_err());
}
