//! Tudo que conversa com o Windows. Fora dele, versoes vazias (para testes).
use crate::tracker::Snap;

#[cfg(windows)]
pub const AUMID: &str = "com.krul.thegaming"; // o da barra de tarefas: trocar soltaria o icone fixado
/// O dos avisos. O Windows guarda para sempre o nome da primeira vez, entao nome novo pede codigo novo.
#[cfg(windows)]
const AVISOS: &str = "com.krul.tsuzuku";

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{w, Interface, HSTRING, PCWSTR};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Media::Control::*;
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    pub fn init() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
    }

    fn manager() -> windows::core::Result<GlobalSystemMediaTransportControlsSessionManager> {
        GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()
    }

    fn playing(s: &GlobalSystemMediaTransportControlsSession) -> bool {
        s.GetPlaybackInfo()
            .and_then(|p| p.PlaybackStatus())
            .map(|x| x == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false)
    }

    /// A sessao que esta tocando; se nenhuma, a atual (pausada).
    fn session(app: Option<&str>) -> windows::core::Result<GlobalSystemMediaTransportControlsSession> {
        let m = manager()?;
        let list: Vec<_> = m.GetSessions()?.into_iter().collect();
        if let Some(a) = app {
            if let Some(s) = list.iter().find(|s| s.SourceAppUserModelId().map(|x| x.to_string() == a).unwrap_or(false)) {
                return Ok(s.clone());
            }
        }
        // musica de verdade ganha de aba de navegador
        let mut on: Vec<_> = list.into_iter().filter(playing).collect();
        on.sort_by_key(|s| s.SourceAppUserModelId().map(|x| crate::tracker::is_browser(&x.to_string())).unwrap_or(true));
        match on.into_iter().next() {
            Some(s) => Ok(s),
            None => m.GetCurrentSession(),
        }
    }

    pub fn now_playing() -> Option<Snap> {
        let s = session(None).ok()?;
        let p = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let (pos, dur) = s
            .GetTimelineProperties()
            .and_then(|t| Ok((t.Position()?.Duration as f64 / 1e7, t.EndTime()?.Duration as f64 / 1e7)))
            .unwrap_or((0.0, 0.0));
        let g = |r: windows::core::Result<HSTRING>| r.map(|x| x.to_string()).unwrap_or_default();
        // o programa so informa a posicao quando algo muda: o resto e o tempo que passou desde entao
        let idade = s.GetTimelineProperties().and_then(|t| t.LastUpdatedTime()).map(|t| crate::db::now() as f64 + 11_644_473_600.0 - t.UniversalTime as f64 / 1e7).unwrap_or(0.0);
        let agora = if playing(&s) && (0.0..=14_400.0).contains(&idade) { pos + idade } else { pos };
        Some(Snap {
            agora,
            title: g(p.Title()),
            artist: g(p.Artist()),
            album: g(p.AlbumTitle()),
            app: g(s.SourceAppUserModelId()),
            playing: playing(&s),
            pos,
            dur,
        })
    }

    /// Capa da musica atual, como data URL.
    pub fn cover() -> Option<String> {
        let f = || -> windows::core::Result<Vec<u8>> {
            let p = session(None)?.TryGetMediaPropertiesAsync()?.get()?;
            let st = p.Thumbnail()?.OpenReadAsync()?.get()?;
            let n = st.Size()? as u32;
            if n == 0 || n > 600_000 {
                return Ok(vec![]);
            }
            let r = DataReader::CreateDataReader(&st.cast::<windows::Storage::Streams::IInputStream>()?)?;
            r.LoadAsync(n)?.get()?;
            let mut b = vec![0u8; n as usize];
            r.ReadBytes(&mut b)?;
            Ok(b)
        };
        let b = f().ok().filter(|b| b.len() > 100)?;
        let mime = if b.starts_with(&[0x89, b'P']) { "image/png" } else { "image/jpeg" };
        Some(format!("data:{mime};base64,{}", super::b64(&b)))
    }

    pub fn media_cmd(app: &str, cmd: &str) -> bool {
        let f = || -> windows::core::Result<bool> {
            let s = session(Some(app))?;
            match cmd {
                "next" => s.TrySkipNextAsync()?.get(),
                "prev" => s.TrySkipPreviousAsync()?.get(),
                _ => s.TryTogglePlayPauseAsync()?.get(),
            }
        };
        f().unwrap_or(false)
    }

    pub fn procs() -> Vec<String> {
        list().into_iter().map(|x| x.1).collect()
    }

    fn list() -> Vec<(u32, String)> {
        let mut v = vec![];
        unsafe {
            let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(h, &mut e).is_ok() {
                loop {
                    let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                    v.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
                    if Process32NextW(h, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(h);
        }
        v
    }

    /// Icone de um arquivo, atalho ou programa, em PNG.
    pub fn file_icon(path: &str, lado: i32) -> Option<String> {
        unsafe {
            let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
            let bmp = f.GetImage(windows::Win32::Foundation::SIZE { cx: lado, cy: lado }, SIIGBF_ICONONLY).ok()?;
            let png = bitmap_png(bmp);
            let _ = DeleteObject(bmp.into());
            Some(format!("data:image/png;base64,{}", super::b64(&png?)))
        }
    }

    /// Para onde um atalho do Windows aponta: (programa, argumentos).
    pub fn atalho(path: &str) -> Option<(String, String)> {
        use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
            let (mut p, mut a) = ([0u16; 1024], [0u16; 1024]);
            let _ = l.GetPath(&mut p, std::ptr::null_mut(), 0);
            let _ = l.GetArguments(&mut a);
            let t = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
            Some((t(&p), t(&a)))
        }
    }

    /// O Windows sabe abrir enderecos desse tipo? ("spotify" -> spotify:)
    pub fn protocolo(p: &str) -> bool {
        unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(p), w!("URL Protocol"), RRF_RT_REG_SZ, None, None, None).is_ok() }
    }

    /// Abre um programa ou atalho, na pasta dele. `quieto` = minimizado e sem tomar a frente.
    pub fn open_file(path: &str, quieto: bool) -> bool {
        let d = HSTRING::from(std::path::Path::new(path).parent().map(|x| x.display().to_string()).unwrap_or_default());
        let u = HSTRING::from(path);
        // num atalho, a pasta de trabalho e a que esta escrita nele
        let d = if path.to_lowercase().ends_with(".exe") { PCWSTR(d.as_ptr()) } else { PCWSTR::null() };
        unsafe { ShellExecuteW(None, w!("open"), &u, PCWSTR::null(), d, if quieto { windows::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE } else { SW_SHOWNORMAL }).0 as isize > 32 }
    }

    /// Icone do programa aberto, em PNG. So pergunta ao Windows onde esta o arquivo; nao mexe no programa.
    pub fn proc_icon(exe: &str) -> Option<String> {
        let names: Vec<String> = exe.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
        let pid = list().into_iter().find(|(_, n)| names.contains(&n.to_lowercase()))?.0;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut n);
            let _ = CloseHandle(h);
            r.ok()?;
            let path = HSTRING::from_wide(&buf[..n as usize]);
            let f: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
            let bmp = f.GetImage(windows::Win32::Foundation::SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY).ok()?;
            let png = bitmap_png(bmp);
            let _ = DeleteObject(bmp.into());
            Some(format!("data:image/png;base64,{}", super::b64(&png?)))
        }
    }

    unsafe fn bitmap_png(bmp: HBITMAP) -> Option<Vec<u8>> {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) == 0 || b.bmWidth <= 0 || b.bmWidth > 1024 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let dc = GetDC(None);
        let ok = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if ok == 0 {
            return None;
        }
        let alfa = px.chunks(4).any(|p| p[3] != 0);
        for p in px.chunks_mut(4) {
            p.swap(0, 2);
            if !alfa {
                p[3] = 255;
            } else if p[3] != 0 {
                // vem multiplicado pela transparencia
                for i in 0..3 {
                    p[i] = (p[i] as u32 * 255 / p[3] as u32).min(255) as u8;
                }
            }
        }
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().ok()?.write_image_data(&px).ok()?;
        Some(out)
    }

    /// Espera um programa fechar (na troca de versao).
    pub fn wait_pid(pid: u32) {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(h, 20_000);
                let _ = CloseHandle(h);
            }
        }
    }

    /// Miniatura do video, a mesma do Explorador de Arquivos, e a duracao em segundos.
    pub fn video_thumb(path: &str) -> Option<Vec<u8>> {
        use windows::Win32::UI::Shell::{SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY};
        init();
        unsafe {
            let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
            let bmp = f.GetImage(windows::Win32::Foundation::SIZE { cx: 480, cy: 480 }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).ok()?;
            let r = bitmap_png(bmp);
            let _ = DeleteObject(bmp.into());
            r
        }
    }

    /// Manda para a Lixeira. Se o disco nao tem Lixeira, nao apaga nada: apagar de vez nunca acontece sozinho.
    pub fn lixeira(l: &[String]) -> Result<(), String> {
        use windows::Win32::Storage::FileSystem::GetDriveTypeW;
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
        use windows::Win32::UI::Shell::*;
        init();
        for p in l {
            let raiz = HSTRING::from(p.chars().take(3).collect::<String>());
            // 3 = disco interno ou HD externo; pendrive e rede apagam direto
            if p.as_bytes().get(1) != Some(&b':') || unsafe { GetDriveTypeW(&raiz) } != 3 {
                return Err("Esse disco não tem Lixeira, então não apaguei nada. Use Mostrar na pasta e apague por lá.".into());
            }
        }
        let f = || -> windows::core::Result<()> {
            unsafe {
                let o: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                o.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT | FOFX_RECYCLEONDELETE)?;
                for p in l {
                    let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(p.as_str()), None)?;
                    o.DeleteItem(&i, None)?;
                }
                o.PerformOperations()
            }
        };
        f().map_err(|_| "O Windows não deixou mandar para a Lixeira. Veja se algum clipe está aberto em outro programa.".to_string())
    }

    /// Duracao do video, em segundos, pelas propriedades do Windows.
    pub fn video_dur(path: &str) -> f64 {
        use windows::Win32::UI::Shell::IShellItem2;
        init();
        unsafe {
            let key = windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03), pid: 3 };
            SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None).and_then(|i| i.GetUInt64(&key)).unwrap_or(0) as f64 / 1e7
        }
    }

    /// Pasta de gravacao escolhida no NVIDIA App (ou no antigo GeForce Experience).
    pub fn nvidia_dir() -> Option<String> {
        let k = HSTRING::from("Software\\NVIDIA Corporation\\Global\\ShadowPlay\\NVSPCAPS");
        ["DefaultPathW", "DefaultPath"].iter().find_map(|n| unsafe {
            let (v, mut b, mut l) = (HSTRING::from(*n), vec![0u8; 4096], 4096u32);
            RegGetValueW(HKEY_CURRENT_USER, &k, &v, RRF_RT_ANY, None, Some(b.as_mut_ptr() as _), Some(&mut l)).ok().ok()?;
            let w: Vec<u16> = b[..l as usize].chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]])).take_while(|x| *x != 0).collect();
            let s = String::from_utf16(&w).ok()?.trim_end_matches('\\').to_string();
            (s.len() > 2 && s.as_bytes()[1] == b':').then_some(s)
        })
    }

    /// Mostra o arquivo selecionado no Explorador.
    pub fn reveal(path: &str) -> bool {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn().is_ok()
    }

    /// Copia o arquivo, como o Ctrl+C do Explorador: da para colar no Discord.
    pub fn copy_file(path: &str) -> bool {
        use windows::Win32::System::{DataExchange::*, Memory::*};
        let mut b: Vec<u8> = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]; // DROPFILES, em UTF-16
        b.extend(path.encode_utf16().chain([0, 0]).flat_map(|x| x.to_le_bytes()));
        unsafe {
            let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, b.len()) else { return false };
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() || OpenClipboard(None).is_err() {
                return false;
            }
            std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
            let _ = GlobalUnlock(h);
            let _ = EmptyClipboard();
            let ok = SetClipboardData(15, Some(windows::Win32::Foundation::HANDLE(h.0))).is_ok();
            let _ = CloseClipboard();
            ok
        }
    }

    /// Amarra o programa filho ao app: se o app fechar de qualquer jeito, o Windows fecha o filho.
    pub fn tie(child: &std::process::Child) {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        static JOB: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
        unsafe {
            let j = *JOB.get_or_init(|| {
                let Ok(j) = CreateJobObjectW(None, None) else { return 0 };
                let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let _ = SetInformationJobObject(j, JobObjectExtendedLimitInformation, &i as *const _ as _, std::mem::size_of_val(&i) as u32);
                j.0 as isize
            });
            if j != 0 {
                let _ = AssignProcessToJobObject(HANDLE(j as _), HANDLE(child.as_raw_handle()));
            }
        }
    }

    /// O mpv entra como janela filha; ela vai para tras da pagina, que e transparente e tem os controles.
    pub fn mpv_behind(parent: isize) -> bool {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
        unsafe {
            let Ok(h) = FindWindowExW(Some(HWND(parent as _)), None, w!("mpv"), None) else { return false };
            SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok()
        }
    }

    pub fn open(url: &str) -> bool {
        let u = HSTRING::from(url);
        unsafe { ShellExecuteW(None, w!("open"), &u, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL).0 as isize > 32 }
    }

    fn reg_set(path: PCWSTR, name: PCWSTR, val: &str) -> bool {
        let d: Vec<u16> = val.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, path, name, REG_SZ.0, Some(d.as_ptr() as _), (d.len() * 2) as u32).is_ok() }
    }

    fn reg_get(root: HKEY, path: &str, name: &str) -> Option<String> {
        let (p, n) = (HSTRING::from(path), HSTRING::from(name));
        let mut b = [0u16; 2048];
        let mut len = (b.len() * 2) as u32;
        unsafe { RegGetValueW(root, &p, &n, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut len)).ok().ok()? };
        let n = (len as usize / 2).saturating_sub(1).min(b.len());
        Some(String::from_utf16_lossy(&b[..n]))
    }

    /// (nome, comando de desinstalar) dos programas do Windows.
    pub fn installed_apps() -> Vec<(String, String)> {
        let mut v = vec![];
        for (root, path) in [
            (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            (HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            (HKEY_CURRENT_USER, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
        ] {
            let mut k = HKEY::default();
            if unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k) }.is_err() {
                continue;
            }
            for i in 0.. {
                let mut b = [0u16; 256];
                let mut n = b.len() as u32;
                if unsafe { RegEnumKeyExW(k, i, Some(windows::core::PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
                    break;
                }
                let sub = format!("{path}\\{}", String::from_utf16_lossy(&b[..n as usize]));
                if let (Some(nome), Some(cmd)) = (reg_get(root, &sub, "DisplayName"), reg_get(root, &sub, "UninstallString")) {
                    v.push((nome, cmd));
                }
            }
            unsafe { let _ = RegCloseKey(k); }
        }
        v
    }

    /// Titulos das janelas abertas (o do navegador mostra a aba da frente).
    pub fn windows_titles() -> Vec<String> {
        use windows::Win32::Foundation::{HWND, LPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
        unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> windows::core::BOOL {
            let v = &mut *(l.0 as *mut Vec<String>);
            if IsWindowVisible(h).as_bool() {
                let mut b = [0u16; 512];
                let n = GetWindowTextW(h, &mut b);
                if n > 3 {
                    v.push(String::from_utf16_lossy(&b[..n as usize]));
                }
            }
            true.into()
        }
        let mut v: Vec<String> = vec![];
        unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize)); }
        v
    }

    /// Guarda um segredo de um jeito que so este usuario do Windows consegue abrir.
    pub fn protect(d: &[u8], abrir: bool) -> Option<Vec<u8>> {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Cryptography::*;
        let i = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as *mut u8 };
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe {
            if abrir {
                CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?;
            } else {
                CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?;
            }
            let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
            let _ = LocalFree(Some(HLOCAL(o.pbData as _)));
            Some(v)
        }
    }

    pub fn steam_dir() -> Option<std::path::PathBuf> {
        reg_get(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath").map(Into::into)
    }

    /// Numero do jogo da Steam aberto agora (a propria Steam anota isso no registro).
    pub fn steam_running() -> Option<String> {
        let (mut v, mut n) = (0u32, 4u32);
        unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Valve\\Steam"), w!("RunningAppID"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).ok().ok()? };
        (v != 0).then(|| v.to_string())
    }

    /// Da nome e icone aos avisos do Windows.
    pub fn register(icon: &str) {
        let k = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{AVISOS}"));
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{AUMID}"))); }
        reg_set(PCWSTR(k.as_ptr()), w!("DisplayName"), "Tsuzuku");
        reg_set(PCWSTR(k.as_ptr()), w!("IconUri"), icon);
        // clicar no aviso abre o app
        if let Ok(exe) = std::env::current_exe() {
            reg_set(w!("Software\\Classes\\the-gaming"), w!(""), "URL:Tsuzuku");
            reg_set(w!("Software\\Classes\\the-gaming"), w!("URL Protocol"), "");
            reg_set(w!("Software\\Classes\\the-gaming\\shell\\open\\command"), w!(""), &format!("\"{}\" --aviso \"%1\"", exe.display()));
        }
        // depois de se atualizar, a lista de Aplicativos do Windows mostra a versao certa
        let un = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Tsuzuku");
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, un, w!("DisplayName"), RRF_RT_REG_SZ, None, None, None).is_ok() {
                reg_set(un, w!("DisplayVersion"), crate::update::version());
            }
        }
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(AUMID));
        }
    }

    pub fn toast(title: &str, body: &str) {
        toast_with(title, body, "")
    }

    /// `acao` = "marcar/CODIGO" poe o botao Marcar no aviso.
    pub fn toast_with(title: &str, body: &str, acao: &str) {
        if acao.is_empty() { toast_botao(title, body, "abrir", None) } else { toast_botao(title, body, "abrir", Some(("Marcar", acao))) }
    }

    /// `clique` = o que abre ao clicar no aviso; `botao` = (texto, o que faz).
    pub fn toast_botao(title: &str, body: &str, clique: &str, botao: Option<(&str, &str)>) {
        let nao = if botao.is_some_and(|b| b.0 == "Marcar") { "Não" } else { "Agora não" };
        toast_botoes(title, body, clique, &botao.map(|(t, a)| (t.to_string(), a.to_string())).into_iter().collect::<Vec<_>>(), Some(nao).filter(|_| botao.is_some()))
    }

    /// O Windows aceita ate 5 botoes, contando o de dispensar.
    pub fn toast_botoes(title: &str, body: &str, clique: &str, botoes: &[(String, String)], nao: Option<&str>) {
        let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let mut bt: String = botoes.iter().map(|(t, a)| format!("<action content=\"{}\" activationType=\"protocol\" arguments=\"the-gaming:{}\"/>", x(t), x(a))).collect();
        if let Some(n) = nao {
            bt += &format!("<action content=\"{}\" activationType=\"system\" arguments=\"dismiss\"/>", x(n));
        }
        if !bt.is_empty() {
            bt = format!("<actions>{bt}</actions>");
        }
        let f = || -> windows::core::Result<()> {
            let d = XmlDocument::new()?;
            d.LoadXml(&HSTRING::from(format!(
                "<toast activationType=\"protocol\" launch=\"the-gaming:{}\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{bt}</toast>",
                x(clique), x(title), x(body)
            )))?;
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AVISOS))?.Show(&ToastNotification::CreateToastNotification(&d)?)
        };
        let _ = f();
    }

    /// Pasta onde o instalador pos o app quando ele ainda se chamava The Gaming.
    pub fn old_install() -> Option<std::path::PathBuf> {
        reg_get(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TheGaming", "InstallLocation").map(Into::into)
    }

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    pub fn autostart_get() -> bool {
        // "TheGaming" e o nome de antes da 0.5.0
        [w!("Tsuzuku"), w!("TheGaming")].iter().any(|n| unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, *n, RRF_RT_REG_SZ, None, None, None).is_ok() })
    }
    pub fn autostart_set(on: bool) -> bool {
        unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("TheGaming")); }
        if !on {
            unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Tsuzuku")); }
            return !autostart_get();
        }
        std::env::current_exe().map(|p| reg_set(RUN, w!("Tsuzuku"), &format!("\"{}\" --bandeja", p.display()))).unwrap_or(false)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn old_install() -> Option<std::path::PathBuf> { None }
    pub fn tie(_: &std::process::Child) {}
    pub fn video_thumb(_: &str) -> Option<Vec<u8>> { None }
    pub fn video_dur(_: &str) -> f64 { 0.0 }
    pub fn nvidia_dir() -> Option<String> { std::env::var("TG_NVIDIA").ok() }
    pub fn reveal(_: &str) -> bool { true }
    pub fn copy_file(_: &str) -> bool { true }
    pub fn init() {}
    /// Em teste, le a musica de um arquivo JSON.
    pub fn now_playing() -> Option<Snap> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("TG_FAKE").ok()?).ok()?).ok()?;
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Some(Snap { title: s("title"), artist: s("artist"), album: s("album"), app: s("app"), playing: v["playing"] == true, agora: v["pos"].as_f64().unwrap_or(0.0), pos: 0.0, dur: v["dur"].as_f64().unwrap_or(0.0) })
    }
    pub fn cover() -> Option<String> { None }
    pub fn media_cmd(_: &str, _: &str) -> bool { false }
    pub fn procs() -> Vec<String> { if let Some(t) = std::env::var("TG_PROCS").ok().and_then(|p| std::fs::read_to_string(p).ok()) { return t.lines().map(String::from).collect() } vec!["League of Legends.exe".into(), "chrome.exe".into(), "svchost.exe".into()] }
    pub fn proc_icon(_: &str) -> Option<String> { Some("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==".into()) }
    pub fn installed_apps() -> Vec<(String, String)> {
        let u = |i: &str| format!("\"C:\\x\\Blizzard Uninstaller.exe\" --lang=ptBR --uid={i} --displayname=\"x\"");
        vec![("Diablo IV".into(), u("fenris")), ("Overwatch".into(), u("prometheus"))]
    }
    pub fn steam_dir() -> Option<std::path::PathBuf> { std::env::var("TG_STEAM_DIR").ok().map(Into::into) }
    pub fn steam_running() -> Option<String> { None }
    pub fn windows_titles() -> Vec<String> { std::env::var("TG_JANELAS").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.lines().map(String::from).collect()).unwrap_or_default() }
    pub fn protect(d: &[u8], _: bool) -> Option<Vec<u8>> { Some(d.to_vec()) }
    pub fn wait_pid(pid: u32) { for _ in 0..100 { if !std::path::Path::new(&format!("/proc/{pid}/exe")).exists() { break } std::thread::sleep(std::time::Duration::from_millis(100)) } }
    pub fn open(u: &str) -> bool { println!("abrir {u}"); true }
    pub fn protocolo(p: &str) -> bool { p == "spotify" }
    pub fn open_file(u: &str, q: bool) -> bool { println!("abrir arquivo {u}{}", if q { " quieto" } else { "" }); true }
    pub fn file_icon(_: &str, _: i32) -> Option<String> { proc_icon("") }
    /// Em teste, o atalho e um texto: programa na primeira linha, argumentos na segunda.
    pub fn atalho(p: &str) -> Option<(String, String)> { let t = std::fs::read_to_string(p).ok()?; let mut l = t.lines().map(String::from); Some((l.next()?, l.next().unwrap_or_default())) }
    pub fn register(_: &str) {}
    pub fn toast(t: &str, b: &str) { println!("aviso: {t} | {b}") }
    pub fn toast_with(t: &str, b: &str, a: &str) { println!("aviso: {t} | {b} | {a}") }
    pub fn toast_botao(t: &str, b: &str, c: &str, x: Option<(&str, &str)>) { println!("aviso: {t} | {b} | {c} | {x:?}") }
    pub fn toast_botoes(t: &str, b: &str, c: &str, x: &[(String, String)], n: Option<&str>) { println!("aviso: {t} | {b} | {c} | {x:?} | {n:?}") }
    pub fn lixeira(l: &[String]) -> Result<(), String> {
        let d = std::path::PathBuf::from(std::env::var("TG_LIXEIRA").map_err(|_| "Sem Lixeira.")?);
        let _ = std::fs::create_dir_all(&d);
        for p in l { let _ = std::fs::rename(p, d.join(std::path::Path::new(p).file_name().unwrap_or_default())); }
        Ok(())
    }
    pub fn autostart_get() -> bool { false }
    pub fn autostart_set(_: bool) -> bool { true }
}
pub use imp::*;

pub fn b64(d: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            o.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    o
}

#[cfg(test)]
#[test]
fn base64_ok() {
    assert_eq!((b64(b"M"), b64(b"Ma"), b64(b"Man")), ("TQ==".into(), "TWE=".into(), "TWFu".into()));
}

#[cfg(test)]
#[test]
fn segredo_volta() {
    let g = protect(b"um segredo", false).unwrap();
    assert_eq!(protect(&g, true).as_deref(), Some(&b"um segredo"[..]));
    if cfg!(windows) {
        assert!(!String::from_utf8_lossy(&g).contains("segredo"));
    }
}

/// No Windows: o arquivo sai da pasta e aparece na Lixeira (video.ps1 confere).
#[cfg(all(test, windows))]
#[test]
#[ignore]
fn lixeira_de_verdade() {
    let p = std::env::temp_dir().join("tsuzuku lixeira ção.mp4");
    std::fs::write(&p, b"x").unwrap();
    lixeira(&[p.display().to_string()]).unwrap();
    assert!(!p.exists());
    assert!(lixeira(&["\\\\servidor\\pasta\\x.mp4".into()]).is_err());
    println!("lixeira ok");
}
