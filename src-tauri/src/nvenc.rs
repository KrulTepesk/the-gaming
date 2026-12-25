//! O codificador de video da NVIDIA, direto pelo driver, sem passar pelo caminho do Windows.
use crate::nvenc_sys::*;
use std::ffi::c_void;
use windows::core::{s, Interface, HSTRING, PCSTR};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::System::LibraryLoader::*;

type R<T> = Result<T, String>;

const API: u32 = 11 | 1 << 24;
const fn ver(n: u32) -> u32 {
    API | n << 16 | 0x7 << 28
}
const EXT: u32 = 1 << 31;
const H264: GUID = GUID::from_u128(0x6bc82762_4e63_4ca4_aa85_1e50f321f6bf);
const HIGH: GUID = GUID::from_u128(0xe7cbc309_4f7a_4b89_af2a_d537c92be310);
/// P3: rapido e leve, com boa imagem.
const P3: GUID = GUID::from_u128(0x36850110_3a07_441f_94d5_3670631f91f6);

// os tamanhos oficiais, medidos no arquivo da NVIDIA: se a ponte sair diferente, nem compila
const _: () = {
    use std::mem::size_of as t;
    assert!(t::<NV_ENC_CONFIG>() == 3584 && t::<NV_ENC_INITIALIZE_PARAMS>() == 1808 && t::<NV_ENC_PRESET_CONFIG>() == 5128 && t::<NV_ENC_PIC_PARAMS>() == 3344);
    assert!(t::<NV_ENC_LOCK_BITSTREAM>() == 1544 && t::<NV_ENC_REGISTER_RESOURCE>() == 1536 && t::<NV_ENC_MAP_INPUT_RESOURCE>() == 1544 && t::<NV_ENCODE_API_FUNCTION_LIST>() == 2552);
};

pub struct Nv {
    f: NV_ENCODE_API_FUNCTION_LIST,
    e: *mut c_void,
    saida: *mut c_void,
    reg: *mut c_void,
    argb: bool,
    tam: (u32, u32),
    /// O quadro que esta sendo codificado: (hora, imagem emprestada ao codificador).
    indo: Option<(i64, *mut c_void)>,
    n: u32,
    pub versao: String,
}

macro_rules! ch {
    ($s:expr, $f:ident, $($a:expr),*) => {{
        let r = match $s.f.$f { Some(f) => f($($a),*), None => return Err(concat!(stringify!($f), " não existe neste driver").to_string()) };
        if r != 0 { return Err(format!("{} {r}", stringify!($f))) }
    }};
}

impl Nv {
    /// `tex`: a imagem que sera codificada, sempre a mesma, em NV12 ou BGRA.
    pub unsafe fn abre(dev: &ID3D11Device, tex: &ID3D11Texture2D, argb: bool, tam: (u32, u32), fps: u32, mbps: u32) -> R<Nv> {
        let teste = std::env::var("TG_NVENC").ok().filter(|_| std::env::var("TG_AUTOTESTE").is_ok());
        let h = match teste {
            Some(p) => LoadLibraryW(&HSTRING::from(p)),
            None => LoadLibraryExW(windows::core::w!("nvEncodeAPI64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32),
        }.map_err(|_| "sem codificador da NVIDIA")?;
        let pega = |n: PCSTR| GetProcAddress(h, n).ok_or("driver da NVIDIA incompleto");
        let max: unsafe extern "C" fn(*mut u32) -> i32 = std::mem::transmute(pega(s!("NvEncodeAPIGetMaxSupportedVersion"))?);
        let cria: unsafe extern "C" fn(*mut NV_ENCODE_API_FUNCTION_LIST) -> i32 = std::mem::transmute(pega(s!("NvEncodeAPICreateInstance"))?);
        let mut v = 0;
        if max(&mut v) != 0 || v < (11 << 4 | 1) {
            return Err(format!("driver da NVIDIA antigo ({}.{})", v >> 4, v & 15));
        }
        let mut f: NV_ENCODE_API_FUNCTION_LIST = std::mem::zeroed();
        f.version = ver(2);
        let r = cria(&mut f);
        if r != 0 {
            return Err(format!("NvEncodeAPICreateInstance {r}"));
        }
        let mut n = Nv { f, e: std::ptr::null_mut(), saida: std::ptr::null_mut(), reg: std::ptr::null_mut(), argb, tam, indo: None, n: 0, versao: format!("{}.{}", v >> 4, v & 15) };
        let mut o: NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS = std::mem::zeroed();
        o.version = ver(1);
        o.deviceType = _NV_ENC_DEVICE_TYPE_NV_ENC_DEVICE_TYPE_DIRECTX;
        o.device = dev.as_raw();
        o.apiVersion = API;
        ch!(n, nvEncOpenEncodeSessionEx, &mut o, &mut n.e);

        let mut p: Box<NV_ENC_PRESET_CONFIG> = Box::new(std::mem::zeroed());
        p.version = ver(4) | EXT;
        p.presetCfg.version = ver(7) | EXT;
        ch!(n, nvEncGetEncodePresetConfigEx, n.e, H264, P3, NV_ENC_TUNING_INFO_NV_ENC_TUNING_INFO_HIGH_QUALITY, &mut *p);
        let c = &mut p.presetCfg;
        c.version = ver(7) | EXT;
        c.profileGUID = HIGH;
        // um quadro-chave por segundo, para o clipe comecar perto do ponto pedido
        c.gopLength = fps;
        c.frameIntervalP = 1;
        let q = &mut c.rcParams;
        q.version = ver(1);
        q.rateControlMode = _NV_ENC_PARAMS_RC_MODE_NV_ENC_PARAMS_RC_VBR;
        q.averageBitRate = mbps * 1_000_000;
        q.maxBitRate = mbps * 1_500_000;
        q.vbvBufferSize = mbps * 1_500_000;
        q.vbvInitialDelay = 0;
        q.multiPass = _NV_ENC_MULTI_PASS_NV_ENC_MULTI_PASS_DISABLED;
        // estes usariam a parte da placa que desenha o jogo
        q.set_enableLookahead(0);
        q.lookaheadDepth = 0;
        q.set_enableAQ(0);
        q.set_enableTemporalAQ(0);
        let x = &mut c.encodeCodecConfig.h264Config;
        x.idrPeriod = fps;
        x.set_repeatSPSPPS(1);
        x.chromaFormatIDC = 1;
        let u = &mut x.h264VUIParameters;
        (u.videoSignalTypePresentFlag, u.videoFormat, u.videoFullRangeFlag) = (1, 5, 0);
        (u.colourDescriptionPresentFlag, u.colourPrimaries, u.transferCharacteristics, u.colourMatrix) = (1, 1, 1, 1);

        let mut i: Box<NV_ENC_INITIALIZE_PARAMS> = Box::new(std::mem::zeroed());
        i.version = ver(5) | EXT;
        i.encodeGUID = H264;
        i.presetGUID = P3;
        (i.encodeWidth, i.encodeHeight, i.darWidth, i.darHeight) = (tam.0, tam.1, tam.0, tam.1);
        (i.maxEncodeWidth, i.maxEncodeHeight) = tam;
        (i.frameRateNum, i.frameRateDen) = (fps, 1);
        i.enablePTD = 1;
        i.tuningInfo = NV_ENC_TUNING_INFO_NV_ENC_TUNING_INFO_HIGH_QUALITY;
        i.encodeConfig = &mut p.presetCfg;
        ch!(n, nvEncInitializeEncoder, n.e, &mut *i);

        let mut b: NV_ENC_CREATE_BITSTREAM_BUFFER = std::mem::zeroed();
        b.version = ver(1);
        ch!(n, nvEncCreateBitstreamBuffer, n.e, &mut b);
        n.saida = b.bitstreamBuffer as _;
        let mut g: Box<NV_ENC_REGISTER_RESOURCE> = Box::new(std::mem::zeroed());
        g.version = ver(3);
        g.resourceType = _NV_ENC_INPUT_RESOURCE_TYPE_NV_ENC_INPUT_RESOURCE_TYPE_DIRECTX;
        (g.width, g.height) = tam;
        g.resourceToRegister = tex.as_raw();
        g.bufferFormat = n.formato();
        g.bufferUsage = 0; // imagem de entrada
        ch!(n, nvEncRegisterResource, n.e, &mut *g);
        n.reg = g.registeredResource as _;
        Ok(n)
    }

    fn formato(&self) -> i32 {
        (if self.argb { _NV_ENC_BUFFER_FORMAT_NV_ENC_BUFFER_FORMAT_ARGB } else { _NV_ENC_BUFFER_FORMAT_NV_ENC_BUFFER_FORMAT_NV12 }) as i32
    }

    /// Manda codificar o que esta na imagem agora. So depois de recolher o anterior.
    pub unsafe fn manda(&mut self, t: i64) -> R<()> {
        let mut m: Box<NV_ENC_MAP_INPUT_RESOURCE> = Box::new(std::mem::zeroed());
        m.version = ver(4);
        m.registeredResource = self.reg as _;
        ch!(self, nvEncMapInputResource, self.e, &mut *m);
        let mut p: Box<NV_ENC_PIC_PARAMS> = Box::new(std::mem::zeroed());
        p.version = ver(4) | EXT;
        (p.inputWidth, p.inputHeight, p.inputPitch) = (self.tam.0, self.tam.1, self.tam.0);
        p.inputBuffer = m.mappedResource;
        p.bufferFmt = m.mappedBufferFmt;
        p.outputBitstream = self.saida as _;
        p.pictureStruct = _NV_ENC_PIC_STRUCT_NV_ENC_PIC_STRUCT_FRAME;
        p.frameIdx = self.n;
        p.inputTimeStamp = t as u64;
        self.indo = Some((t, m.mappedResource as _));
        self.n = self.n.wrapping_add(1);
        let r = self.f.nvEncEncodePicture.map(|f| f(self.e, &mut *p)).unwrap_or(-1);
        if r != 0 {
            self.solta();
            return Err(format!("nvEncEncodePicture {r}"));
        }
        Ok(())
    }

    unsafe fn solta(&mut self) {
        if let (Some((_, m)), Some(f)) = (self.indo.take(), self.f.nvEncUnmapInputResource) {
            f(self.e, m as _);
        }
    }

    /// Espera o quadro mandado e devolve (dados, hora, quadro-chave).
    pub unsafe fn recolhe(&mut self) -> R<Option<(Vec<u8>, i64, bool)>> {
        let Some((t, _)) = self.indo else { return Ok(None) };
        let mut l: Box<NV_ENC_LOCK_BITSTREAM> = Box::new(std::mem::zeroed());
        l.version = ver(1);
        l.outputBitstream = self.saida;
        let r = self.f.nvEncLockBitstream.map(|f| f(self.e, &mut *l)).unwrap_or(-1);
        if r != 0 {
            self.solta();
            return Err(format!("nvEncLockBitstream {r}"));
        }
        let v = std::slice::from_raw_parts(l.bitstreamBufferPtr as *const u8, l.bitstreamSizeInBytes as usize).to_vec();
        let chave = l.pictureType == _NV_ENC_PIC_TYPE_NV_ENC_PIC_TYPE_IDR;
        if let Some(f) = self.f.nvEncUnlockBitstream {
            f(self.e, self.saida as _);
        }
        self.solta();
        Ok(Some((v, t, chave)))
    }
}

impl Drop for Nv {
    fn drop(&mut self) {
        if self.e.is_null() {
            return;
        }
        unsafe {
            let _ = self.recolhe();
            if let (false, Some(f)) = (self.reg.is_null(), self.f.nvEncUnregisterResource) {
                f(self.e, self.reg as _);
            }
            if let (false, Some(f)) = (self.saida.is_null(), self.f.nvEncDestroyBitstreamBuffer) {
                f(self.e, self.saida as _);
            }
            if let Some(f) = self.f.nvEncDestroyEncoder {
                f(self.e);
            }
        }
    }
}
