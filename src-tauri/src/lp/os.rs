//! O pouco que a aba LoL precisa do Windows. O resto ja e do Tsuzuku.
use base64::Engine;

const B: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// A chave da Riot fica cifrada pelo Windows, do mesmo jeito que no Last Pick: a de la abre aqui.
pub fn protect(s: &str) -> Option<String> {
    crate::sys::protect(s.as_bytes(), false).map(|b| B.encode(b))
}
pub fn unprotect(s: &str) -> Option<String> {
    String::from_utf8(crate::sys::protect(&B.decode(s).ok()?, true)?).ok()
}
pub fn open_url(u: &str) -> std::io::Result<()> {
    if crate::sys::open(u) { Ok(()) } else { Err(std::io::ErrorKind::Other.into()) }
}
/// A tarefa cede a vez: o jogo sempre passa na frente.
pub fn quiet_thread() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
}
/// O app esta na frente e na aba LoL?
pub fn watching() -> bool {
    crate::lp::OLHANDO.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn balloon(title: &str, text: &str, nav: &str) {
    crate::sys::toast_with(title, text, &format!("lol/{nav}"));
}
