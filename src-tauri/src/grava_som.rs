//! O som da gravacao. Tres jeitos, cada um numa faixa:
//! - a saida inteira dos fones (pega tudo, venha de onde vier);
//! - o som de um programa so (jogo, Discord, TeamSpeak);
//! - o microfone.
//! O Windows as vezes "entrega" um programa em silencio total sem dar erro. Por isso o vigia olha
//! o medidor de volume do Windows: se ele mexe e aqui nao chega nada, tenta de outro jeito e conta.
use super::imp::{agora, liga_com, processos};
use super::*;
use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::{VT_BLOB, VT_LPWSTR};

const NOME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
const DISCORD: &[&str] = &["discord", "vesktop"];
const TS: &[&str] = &["teamspeak", "ts3client", "ts6client"];

/// Um programa tocando (ou ouvindo) num aparelho, visto pelo Windows.
#[derive(Clone, Debug)]
struct Sessao {
    pid: u32,
    exe: String,
    aparelho: String,
    entrada: bool,
    /// Quando o medidor do Windows mexeu pela ultima vez, e desde quando mexe sem parar.
    som_em: i64,
    desde: i64,
}

/// O que o vigia descobriu, para os outros fios.
#[derive(Default)]
struct Visto {
    sessoes: Mutex<Vec<Sessao>>,
}

fn da_familia(exe: &str, nomes: &[&str]) -> bool {
    nomes.iter().any(|n| exe.starts_with(n))
}

impl Visto {
    fn tocando(&self, nomes: &[&str]) -> Vec<Sessao> {
        let mut l: Vec<Sessao> = self.sessoes.lock().unwrap().iter().filter(|s| !s.entrada && da_familia(&s.exe, nomes)).cloned().collect();
        l.sort_by_key(|s| -s.som_em);
        l
    }
    /// O programa esta tocando agora, sem parar, ha mais de um segundo?
    fn toca(&self, nomes: &[&str]) -> bool {
        let t = agora();
        self.tocando(nomes).iter().any(|s| t - s.som_em < SEG * 6 / 10 && s.som_em - s.desde > SEG)
    }
    /// Neste aparelho so sai a conversa?
    fn so_dele(&self, aparelho: &str, nomes: &[&str]) -> bool {
        let t = agora();
        !self.sessoes.lock().unwrap().iter().any(|s| s.aparelho == aparelho && !s.entrada && !da_familia(&s.exe, nomes) && t - s.som_em < 120 * SEG)
    }
    /// O microfone que o Discord ou o TeamSpeak esta usando.
    fn mic(&self) -> Option<String> {
        self.sessoes.lock().unwrap().iter().find(|s| s.entrada && (da_familia(&s.exe, DISCORD) || da_familia(&s.exe, TS))).map(|s| s.aparelho.clone())
    }
}

unsafe fn enumera() -> Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}

unsafe fn codigo(d: &IMMDevice) -> String {
    let Ok(p) = d.GetId() else { return String::new() };
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    s
}

unsafe fn nome(d: &IMMDevice) -> String {
    let Ok(v) = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&NOME)) else { return "aparelho sem nome".into() };
    let x = &v.Anonymous.Anonymous;
    if x.vt == VT_LPWSTR { x.Anonymous.pwszVal.to_string().unwrap_or_default() } else { "aparelho sem nome".into() }
}

/// Algum destes e este processo, ou foi aberto por ele? Pegar o som de um programa traz junto o de quem ele abriu.
fn abriu(l: &[(u32, u32, String)], pai: u32, filhos: &dyn Fn(&(u32, u32, String)) -> bool) -> bool {
    l.iter().filter(|p| filhos(p)).any(|p| {
        let mut x = p.0;
        // o Windows reaproveita numeros: 32 passos bastam e evitam dar voltas
        for _ in 0..32 {
            if x == pai {
                return true;
            }
            match l.iter().find(|q| q.0 == x) {
                Some(q) if q.1 != 0 && q.1 != x => x = q.1,
                _ => return false,
            }
        }
        false
    })
}

unsafe fn aparelhos(e: &IMMDeviceEnumerator, lado: EDataFlow) -> Vec<IMMDevice> {
    let Ok(c) = e.EnumAudioEndpoints(lado, DEVICE_STATE_ACTIVE) else { return vec![] };
    (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()).collect()
}

/// Os microfones ligados: (codigo, nome).
pub fn microfones() -> Vec<(String, String)> {
    liga_com();
    unsafe { enumera().map(|e| aparelhos(&e, eCapture).iter().map(|d| (codigo(d), nome(d))).collect()).unwrap_or_default() }
}

/// O primeiro da familia: o Discord e o TeamSpeak abrem varios processos com o mesmo nome.
fn raiz(nomes: &[&str]) -> Option<u32> {
    let l = processos();
    l.iter().find(|p| da_familia(&p.2, nomes) && !l.iter().any(|x| x.0 == p.1 && x.2 == p.2)).map(|p| p.0)
}

#[derive(Clone)]
enum Fonte {
    Jogo(u32),
    Programa(&'static [&'static str]),
    /// Qualquer outro programa que faz som, pelo nome.
    Outro(&'static [&'static str]),
    /// Vazio: automatico.
    Mic(String),
    Saida(String),
}

/// De onde pegar agora.
#[derive(Clone, Debug, PartialEq)]
enum De {
    Processo(u32),
    Saida(String),
    Entrada(String),
}

pub fn fios(alvo: Alvo, cfg: &Cfg, st: &Arc<Estado>) -> Vec<std::thread::JoinHandle<()>> {
    let visto: Arc<Visto> = Default::default();
    let mut v = vec![];
    let guarda = if cfg.so_som { 2 } else { cfg.guarda + 2 };
    let faixa = |nome, g, f| faixa(st, &visto, nome, g, guarda, f);
    if alvo.pid != 0 {
        v.push(faixa("Jogo", Grupo::Jogo, Fonte::Jogo(alvo.pid)));
    }
    if cfg.mic {
        if cfg.so_som {
            for (id, _) in microfones() {
                v.push(faixa("Microfone", Grupo::Mic, Fonte::Mic(id)));
            }
        } else {
            v.push(faixa("Microfone", Grupo::Mic, Fonte::Mic(cfg.mic_id.clone())));
        }
    }
    if cfg.voz {
        v.push(faixa("Discord", Grupo::Voz, Fonte::Programa(DISCORD)));
        v.push(faixa("TeamSpeak", Grupo::Voz, Fonte::Programa(TS)));
    }
    let (st, pc, so_som) = (st.clone(), cfg.pc, cfg.so_som);
    v.push(std::thread::spawn(move || {
        liga_com();
        if let Err(e) = unsafe { vigia(&st, &visto, alvo, pc, so_som, guarda) } {
            st.linha(format!("som: o vigia parou: {e}"));
        }
    }));
    v
}

fn faixa(st: &Arc<Estado>, visto: &Arc<Visto>, nome: &'static str, g: Grupo, guarda: i64, f: Fonte) -> std::thread::JoinHandle<()> {
    let mut t = Trilha::nova(nome, g, guarda);
    if let Fonte::Mic(id) | Fonte::Saida(id) = &f {
        t.id = id.clone();
    }
    let t = Arc::new(Mutex::new(t));
    st.sons.lock().unwrap().push(t.clone());
    let (st, visto) = (st.clone(), visto.clone());
    std::thread::spawn(move || roda(&st, &visto, &t, f))
}

/// Olha o medidor de cada programa e abre uma faixa para cada saida que importa.
unsafe fn vigia(st: &Arc<Estado>, visto: &Arc<Visto>, alvo: Alvo, pc: bool, so_som: bool, guarda: i64) -> Result<()> {
    let e = enumera()?;
    let mut fios = vec![];
    let mut abertas: Vec<String> = vec![];
    let mut outros: Vec<String> = vec![];
    let eu = processos().into_iter().find(|p| p.0 == std::process::id()).map(|p| p.2).unwrap_or_default();
    let mut medem: Vec<(u32, String, bool, IAudioMeterInformation)> = vec![];
    let (mut volta, mut dito, ini) = (0u32, Instant::now(), agora());
    while !st.para.load(SeqCst) {
        if volta % 12 == 0 {
            medem.clear();
            let l = processos();
            let mut novas = vec![];
            for (lado, entrada) in [(eRender, false), (eCapture, true)] {
                for d in aparelhos(&e, lado) {
                    let id = codigo(&d);
                    let Ok(x) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) else { continue };
                    for i in 0..x.GetCount().unwrap_or(0) {
                        let Ok(s) = x.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                        let pid = s.GetProcessId().unwrap_or(0);
                        if pid == 0 || entrada && s.GetState() != Ok(AudioSessionStateActive) {
                            continue;
                        }
                        let exe = l.iter().find(|p| p.0 == pid).map(|p| p.2.clone()).unwrap_or_default();
                        if let Ok(m) = s.cast::<IAudioMeterInformation>() {
                            if !entrada {
                                medem.push((pid, id.clone(), entrada, m));
                            }
                        }
                        novas.push(Sessao { pid, exe, aparelho: id.clone(), entrada, som_em: 0, desde: 0 });
                    }
                }
            }
            let mut v = visto.sessoes.lock().unwrap();
            for n in &mut novas {
                if let Some(a) = v.iter().find(|a| a.pid == n.pid && a.aparelho == n.aparelho && a.entrada == n.entrada) {
                    (n.som_em, n.desde) = (a.som_em, a.desde);
                }
            }
            *v = novas;
            drop(v);
            if pc {
                // a saida padrao, a de chamadas, e onde o jogo e a conversa estiverem tocando
                let mut quer: Vec<String> = [eConsole, eCommunications].iter().filter_map(|p| e.GetDefaultAudioEndpoint(eRender, *p).ok()).map(|d| codigo(&d)).collect();
                quer.extend(visto.sessoes.lock().unwrap().iter().filter(|s| !s.entrada && s.som_em > 0 && (s.pid == alvo.pid || da_familia(&s.exe, DISCORD) || da_familia(&s.exe, TS))).map(|s| s.aparelho.clone()));
                for id in quer {
                    if !id.is_empty() && !abertas.contains(&id) && abertas.len() < 4 {
                        abertas.push(id.clone());
                        fios.push(faixa(st, visto, "Som do PC", Grupo::Pc, guarda, Fonte::Saida(id)));
                    }
                }
                // musica, navegador e o que mais tocar: cada programa a parte, para juntar numa faixa so no clipe
                let jogo = l.iter().find(|p| p.0 == alvo.pid).map(|p| p.2.clone()).unwrap_or_default();
                let conversa = |x: &str| da_familia(x, DISCORD) || da_familia(x, TS);
                let novos: Vec<String> = visto.sessoes.lock().unwrap().iter().filter(|s| !so_som && !s.entrada && s.som_em > 0 && !s.exe.is_empty() && s.exe != jogo && s.exe != eu && !conversa(&s.exe)).map(|s| s.exe.clone()).collect();
                for x in novos {
                    // se ele abriu o jogo, a conversa ou outro que ja esta sendo ouvido, o som viria dobrado
                    let dobra = l.iter().filter(|p| p.2 == x).any(|p| abriu(&l, p.0, &|q| q.0 == alvo.pid || conversa(&q.2) || outros.contains(&q.2)))
                        || l.iter().filter(|p| outros.contains(&p.2)).any(|p| abriu(&l, p.0, &|q| q.2 == x));
                    if outros.contains(&x) || dobra || outros.len() >= 6 {
                        continue;
                    }
                    outros.push(x.clone());
                    // no maximo seis por partida, e o processo acaba com ela
                    let n: &'static str = Box::leak(x.into_boxed_str());
                    fios.push(faixa(st, visto, "PC", Grupo::Outro, guarda, Fonte::Outro(Box::leak(Box::new([n])))));
                }
            }
        }
        volta = volta.wrapping_add(1);
        let t = agora();
        {
            let mut v = visto.sessoes.lock().unwrap();
            for (pid, id, _, m) in &medem {
                if m.GetPeakValue().unwrap_or(0.0) > 0.001 {
                    if let Some(s) = v.iter_mut().find(|s| s.pid == *pid && s.aparelho == *id && !s.entrada) {
                        if t - s.som_em > SEG {
                            s.desde = t;
                        }
                        s.som_em = t;
                    }
                }
            }
        }
        // a cada 15 s, uma linha no relatorio com o volume de cada som
        if dito.elapsed() > Duration::from_secs(15) {
            dito = Instant::now();
            let l: Vec<String> = st.sons.lock().unwrap().iter().map(|x| {
                let x = x.lock().unwrap();
                let p = x.picos.iter().rev().take_while(|p| t - p.0 < 15 * SEG).map(|p| p.1).fold(0.0, f32::max);
                format!("{} {}", x.nome, if p > 0.0001 { format!("{:.0} dB", 20.0 * p.log10()) } else { "mudo".into() })
            }).collect();
            st.linha(format!("som: {}", l.join(" · ")));
        }
        // o microfone que nunca deu sinal
        if t - ini > 45 * SEG {
            for x in st.sons.lock().unwrap().iter() {
                let mut x = x.lock().unwrap();
                if x.grupo == Grupo::Mic && x.som_em == 0 && x.aviso.is_none() {
                    let a = format!("Não chega som nenhum de {}. Ele pode estar mudo, ou não ser o que você usa.", x.de);
                    st.linha(format!("som: {a}"));
                    x.aviso = Some(a);
                } else if x.grupo == Grupo::Mic && x.som_em > 0 && x.aviso.as_ref().is_some_and(|a| a.starts_with("Não chega som")) {
                    x.aviso = None;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    for f in fios {
        let _ = f.join();
    }
    Ok(())
}

/// Por que `ouve` parou.
#[derive(PartialEq)]
enum Fim {
    /// O programa fechou, ou mandaram parar.
    Fechou,
    /// O Windows diz que toca, mas aqui so chega silencio.
    Vazio,
    /// Outro aparelho serve melhor agora.
    Troca,
}

/// Fica pegando o som ate mandarem parar. Se o aparelho ou o programa sumir, tenta de novo.
fn roda(st: &Estado, visto: &Visto, t: &Mutex<Trilha>, f: Fonte) {
    liga_com();
    let nome_t = if let Fonte::Outro(n) = &f { n[0] } else { t.lock().unwrap().nome };
    // os jeitos que ja entregaram silencio; `desisti`: nenhum funcionou
    let (mut ruins, mut desisti): (Vec<De>, bool) = (vec![], false);
    let mut ultimo = String::new();
    let avisa = |x: Option<String>| {
        // de um programa qualquer, so o relatorio precisa saber
        if matches!(f, Fonte::Outro(_)) {
            return;
        }
        let mut t = t.lock().unwrap();
        if t.aviso != x {
            t.aviso = x;
        }
    };
    while !st.para.load(SeqCst) {
        let de = match &f {
            Fonte::Jogo(p) => Some(De::Processo(*p)),
            Fonte::Saida(x) => Some(De::Saida(x.clone())),
            Fonte::Mic(id) => match qual_mic(visto, id) {
                Some((x, falta)) => {
                    avisa(falta);
                    Some(De::Entrada(x))
                }
                None => {
                    avisa(Some("Não achei nenhum microfone ligado.".into()));
                    None
                }
            },
            Fonte::Programa(n) | Fonte::Outro(n) => {
                let l = visto.tocando(n);
                let mut c: Vec<De> = raiz(n).map(De::Processo).into_iter().collect();
                // o processo que toca de verdade, e por ultimo a saida, se so ele toca nela
                c.extend(l.iter().map(|s| De::Processo(s.pid)));
                c.extend(l.iter().filter(|s| s.som_em > 0 && visto.so_dele(&s.aparelho, n)).map(|s| De::Saida(s.aparelho.clone())));
                if c.is_empty() {
                    ruins.clear();
                    desisti = false;
                }
                let livre = c.iter().find(|x| !ruins.contains(x)).cloned();
                if livre.is_none() && !c.is_empty() && !desisti {
                    desisti = true;
                    st.linha(format!("som: o Windows não entrega o {nome_t} separado (tentei {} jeitos)", ruins.len()));
                }
                avisa(if c.is_empty() { Some("Fechado".into()) } else if livre.is_none() { Some(format!("O Windows não entrega o som do {nome_t} separado{}.", if st.pc.load(SeqCst) { ", mas ele entra no clipe junto com o resto" } else { ". Para ele entrar no clipe, escolha “Tudo o que sai no meu fone”" })) } else { None });
                livre.or(c.first().cloned())
            }
        };
        if let Some(de) = de {
            let r = unsafe { ouve(st, visto, t, &f, &de, desisti, &mut ultimo) };
            match r {
                Ok(Fim::Vazio) => {
                    st.linha(format!("som: {nome_t} toca, mas por {de:?} só chega silêncio"));
                    ruins.push(de);
                    continue;
                }
                Ok(Fim::Troca) => continue,
                Ok(Fim::Fechou) => ruins.clear(),
                Err(e) => {
                    st.desligados.fetch_add(1, SeqCst);
                    let x = format!("som: {nome_t} falhou: {e}");
                    if x != ultimo {
                        st.linha(x.clone());
                        ultimo = x;
                    }
                    avisa(Some(if e.code() == E_ACCESSDENIED && matches!(f, Fonte::Mic(_)) {
                        "O Windows está bloqueando o microfone. Libere em Configurações, Privacidade e segurança, Microfone.".into()
                    } else {
                        format!("O Windows não abriu este som ({}).", e.message())
                    }));
                    // um programa que nao abre de um jeito pode abrir de outro
                    if matches!(f, Fonte::Programa(_) | Fonte::Outro(_)) && !desisti && !ruins.contains(&de) {
                        ruins.push(de);
                    }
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

/// O microfone que vale agora, e um aviso se nao for o escolhido.
fn qual_mic(visto: &Visto, id: &str) -> Option<(String, Option<String>)> {
    unsafe {
        let e = enumera().ok()?;
        let l = aparelhos(&e, eCapture);
        if !id.is_empty() && l.iter().any(|d| codigo(d) == id) {
            return Some((id.into(), None));
        }
        let d = visto.mic().filter(|m| l.iter().any(|d| codigo(d) == *m)).or_else(|| [eCommunications, eConsole].iter().find_map(|p| e.GetDefaultAudioEndpoint(eCapture, *p).ok()).map(|d| codigo(&d)))?;
        Some((d, (!id.is_empty()).then(|| "O microfone que você escolheu está desligado. Estou usando o padrão do Windows.".into())))
    }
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

unsafe fn do_aparelho(id: &str) -> Result<(IAudioClient, String)> {
    let d = enumera()?.GetDevice(&HSTRING::from(id))?;
    Ok((d.Activate(CLSCTX_ALL, None)?, nome(&d)))
}

unsafe fn ouve(st: &Estado, visto: &Visto, t: &Mutex<Trilha>, f: &Fonte, de: &De, desisti: bool, ultimo: &mut String) -> Result<Fim> {
    let (c, quem) = match de {
        De::Processo(p) => (do_processo(*p)?, format!("processo {p}")),
        De::Saida(id) | De::Entrada(id) => do_aparelho(id)?,
    };
    let fmt = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: 48_000, nAvgBytesPerSec: 192_000, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    let fl = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if matches!(de, De::Entrada(_)) { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, fl, 5_000_000, 0, &fmt, None)?;
    let ev = Owned::new(CreateEventW(None, false, false, None)?);
    c.SetEventHandle(*ev)?;
    let g: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    {
        let mut t = t.lock().unwrap();
        t.de = quem.clone();
        // o que deu errado antes passou; o aviso de "nao separa" e o de "outro microfone" continuam
        if t.aviso.as_ref().is_some_and(|a| a.starts_with("O Windows não abriu") || a.starts_with("O Windows está bloqueando")) {
            t.aviso = None;
        }
        let x = format!("som: {} vem de {quem}{}", t.nome, if let Fonte::Outro(n) = f { format!(" ({})", n[0]) } else { String::new() });
        if *ultimo != x {
            st.linha(x.clone());
            *ultimo = x;
        }
    }
    let proc = if let De::Processo(p) = de { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, *p).ok().map(|h| Owned::new(h)) } else { None };
    // so no teste automatico: finge que o Windows entrega silencio
    let finge = matches!((f, de), (Fonte::Programa(_) | Fonte::Outro(_), De::Processo(_))) && std::env::var("TG_AUTOTESTE").is_ok() && std::env::var("TG_SEM_SEPARAR").is_ok();
    let (mut vivo, mut vazio, mut voltas) = (Instant::now(), 0u32, 0u32);
    let mut teve = false;
    let mut fim = Fim::Fechou;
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
                if finge || fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    t.poe(q, &vec![0; n as usize * 2]);
                } else {
                    let s = std::slice::from_raw_parts(p as *const i16, n as usize * 2);
                    teve |= s.iter().any(|x| x.unsigned_abs() > MUDO);
                    t.poe(q, s);
                }
            }
            g.ReleaseBuffer(n)?;
        }
        if vivo.elapsed() > Duration::from_secs(1) {
            vivo = Instant::now();
            voltas += 1;
            // o programa fechou: volta e procura de novo
            if proc.as_ref().is_some_and(|h| WaitForSingleObject(**h, 0) == WAIT_OBJECT_0) {
                break;
            }
            match f {
                Fonte::Programa(n) | Fonte::Outro(n) => {
                    if !teve && !desisti {
                        vazio = if visto.toca(n) { vazio + 1 } else { 0 };
                        if vazio >= 3 {
                            fim = Fim::Vazio;
                            break;
                        }
                    }
                    // a saida so vale enquanto so ele tocar nela
                    if matches!(de, De::Saida(x) if !visto.so_dele(x, n)) {
                        fim = Fim::Troca;
                        break;
                    }
                }
                Fonte::Mic(id) if voltas % 3 == 0 => {
                    if let (De::Entrada(x), Some((y, _))) = (de, qual_mic(visto, id)) {
                        if *x != y {
                            fim = Fim::Troca;
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let _ = c.Stop();
    Ok(fim)
}
