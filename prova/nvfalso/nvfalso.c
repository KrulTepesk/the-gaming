// Um driver da NVIDIA de mentira, so para o teste automatico (la nao existe placa).
// Confere tudo o que o app manda, com o arquivo oficial da NVIDIA, e devolve quadros prontos.
// No TEMP: "nv-lento" faz a placa demorar; "nv-trava" faz ela nunca mais responder.
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include "nvEncodeAPI.h"
__asm__(".data\n.globl vid\nvid:\n.incbin \"quadros.h264\"\n.globl vidf\nvidf:\n.byte 0\n.text\n");
extern const unsigned char vid[], vidf[];
static int ini[200], nq;
static struct { int aberto, pronto, mapa, indo, lido, n, w, h, gop; NV_ENC_BUFFER_FORMAT fmt; void *tex; ULONGLONG t; } S;
static void diz(const char *f, long long a, long long b) {
  char p[MAX_PATH]; GetTempPathA(MAX_PATH, p); strcat(p, "nvfalso.log");
  FILE *x = fopen(p, "a"); if (x) { fprintf(x, "%s (%lld, %lld)\n", f, a, b); fclose(x); }
}
static int tem(const char *n) { char p[MAX_PATH]; GetTempPathA(MAX_PATH, p); strcat(p, n); return GetFileAttributesA(p) != INVALID_FILE_ATTRIBUTES; }
#define EXIGE(c, a, b) do { if (!(c)) { diz("ERRADO: " #c, a, b); return NV_ENC_ERR_INVALID_PARAM; } } while (0)
#define V(p, v) EXIGE((p)->version == (v), (p)->version, v)
static NVENCSTATUS NVENCAPI abre(NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS *p, void **e) {
  V(p, NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS_VER); EXIGE(p->apiVersion == NVENCAPI_VERSION, p->apiVersion, NVENCAPI_VERSION);
  EXIGE(p->deviceType == NV_ENC_DEVICE_TYPE_DIRECTX && p->device, p->deviceType, 0); EXIGE(!S.aberto, 0, 0);
  memset(&S, 0, sizeof S); S.aberto = 1; *e = &S; return 0;
}
static NVENCSTATUS NVENCAPI preset(void *e, GUID c, GUID p, NV_ENC_TUNING_INFO t, NV_ENC_PRESET_CONFIG *o) {
  EXIGE(e == &S, 0, 0); V(o, NV_ENC_PRESET_CONFIG_VER); V(&o->presetCfg, NV_ENC_CONFIG_VER);
  EXIGE(!memcmp(&c, &NV_ENC_CODEC_H264_GUID, 16) && !memcmp(&p, &NV_ENC_PRESET_P3_GUID, 16) && t == NV_ENC_TUNING_INFO_HIGH_QUALITY, t, 0);
  memset(&o->presetCfg, 0, sizeof o->presetCfg); o->presetCfg.version = NV_ENC_CONFIG_VER; o->presetCfg.frameIntervalP = 1; return 0;
}
static NVENCSTATUS NVENCAPI inicia(void *e, NV_ENC_INITIALIZE_PARAMS *p) {
  EXIGE(e == &S, 0, 0); V(p, NV_ENC_INITIALIZE_PARAMS_VER); EXIGE(p->encodeConfig, 0, 0); V(p->encodeConfig, NV_ENC_CONFIG_VER);
  EXIGE(!memcmp(&p->encodeGUID, &NV_ENC_CODEC_H264_GUID, 16) && !memcmp(&p->presetGUID, &NV_ENC_PRESET_P3_GUID, 16), 0, 0);
  EXIGE(p->encodeWidth == 1280 && p->encodeHeight == 720, p->encodeWidth, p->encodeHeight); // os quadros prontos sao deste tamanho
  EXIGE(p->enablePTD == 1 && !p->enableEncodeAsync && p->frameRateDen == 1 && (p->frameRateNum == 30 || p->frameRateNum == 60), p->frameRateNum, p->frameRateDen);
  NV_ENC_CONFIG *c = p->encodeConfig; NV_ENC_CONFIG_H264 *h = &c->encodeCodecConfig.h264Config;
  EXIGE(!memcmp(&c->profileGUID, &NV_ENC_H264_PROFILE_HIGH_GUID, 16), 0, 0);
  EXIGE(c->gopLength == p->frameRateNum && h->idrPeriod == c->gopLength && c->frameIntervalP == 1, c->gopLength, h->idrPeriod);
  EXIGE(c->rcParams.rateControlMode == NV_ENC_PARAMS_RC_VBR && c->rcParams.averageBitRate >= 1000000 && c->rcParams.maxBitRate >= c->rcParams.averageBitRate, c->rcParams.averageBitRate, c->rcParams.maxBitRate);
  EXIGE(!c->rcParams.enableLookahead && !c->rcParams.enableAQ && !c->rcParams.enableTemporalAQ && !c->rcParams.multiPass, 0, 0);
  EXIGE(h->repeatSPSPPS && h->chromaFormatIDC == 1 && !h->disableSPSPPS, h->repeatSPSPPS, h->chromaFormatIDC);
  EXIGE(h->h264VUIParameters.videoSignalTypePresentFlag && h->h264VUIParameters.colourMatrix == 1, h->h264VUIParameters.colourMatrix, 0);
  S.gop = c->gopLength; S.pronto = 1; diz("ligou", p->frameRateNum, c->rcParams.averageBitRate); return 0;
}
static NVENCSTATUS NVENCAPI saida(void *e, NV_ENC_CREATE_BITSTREAM_BUFFER *p) { EXIGE(e == &S && S.pronto, 0, 0); V(p, NV_ENC_CREATE_BITSTREAM_BUFFER_VER); p->bitstreamBuffer = &S.n; return 0; }
static NVENCSTATUS NVENCAPI registra(void *e, NV_ENC_REGISTER_RESOURCE *p) {
  EXIGE(e == &S && S.pronto, 0, 0); V(p, NV_ENC_REGISTER_RESOURCE_VER);
  EXIGE(p->resourceType == NV_ENC_INPUT_RESOURCE_TYPE_DIRECTX && p->resourceToRegister && p->width == 1280 && p->height == 720 && p->bufferUsage == NV_ENC_INPUT_IMAGE, p->width, p->height);
  EXIGE(p->bufferFormat == NV_ENC_BUFFER_FORMAT_ARGB || p->bufferFormat == NV_ENC_BUFFER_FORMAT_NV12, p->bufferFormat, 0);
  S.fmt = p->bufferFormat; S.tex = p->resourceToRegister; p->registeredResource = &S.tex; return 0;
}
static NVENCSTATUS NVENCAPI mapeia(void *e, NV_ENC_MAP_INPUT_RESOURCE *p) {
  EXIGE(e == &S, 0, 0); V(p, NV_ENC_MAP_INPUT_RESOURCE_VER); EXIGE(p->registeredResource == (void *)&S.tex && !S.mapa, S.mapa, 0);
  S.mapa = 1; p->mappedResource = &S.mapa; p->mappedBufferFmt = S.fmt; return 0;
}
static NVENCSTATUS NVENCAPI codifica(void *e, NV_ENC_PIC_PARAMS *p) {
  EXIGE(e == &S, 0, 0); V(p, NV_ENC_PIC_PARAMS_VER); EXIGE(S.mapa && !S.indo, S.mapa, S.indo);
  EXIGE(p->inputBuffer == (void *)&S.mapa && p->outputBitstream == (void *)&S.n && p->bufferFmt == S.fmt && p->pictureStruct == NV_ENC_PIC_STRUCT_FRAME, p->bufferFmt, p->pictureStruct);
  EXIGE(p->inputWidth == 1280 && p->inputHeight == 720 && !p->completionEvent && !p->encodePicFlags, p->inputWidth, p->encodePicFlags);
  EXIGE(p->inputTimeStamp > S.t, p->inputTimeStamp, S.t); S.t = p->inputTimeStamp; S.indo = 1; return 0;
}
static NVENCSTATUS NVENCAPI tranca(void *e, NV_ENC_LOCK_BITSTREAM *p) {
  EXIGE(e == &S, 0, 0); V(p, NV_ENC_LOCK_BITSTREAM_VER); EXIGE(S.indo && !S.lido && p->outputBitstream == (void *)&S.n, S.indo, S.lido);
  if (tem("nv-trava")) Sleep(INFINITE);
  if (tem("nv-lento")) Sleep(45);
  int k = S.n % S.gop; S.lido = 1;
  p->bitstreamBufferPtr = (void *)(vid + ini[k]); p->bitstreamSizeInBytes = ini[k + 1] - ini[k];
  p->pictureType = k ? NV_ENC_PIC_TYPE_P : NV_ENC_PIC_TYPE_IDR; p->outputTimeStamp = S.t; return 0;
}
static NVENCSTATUS NVENCAPI destranca(void *e, NV_ENC_OUTPUT_PTR b) { EXIGE(e == &S && S.lido && b == (void *)&S.n, S.lido, 0); S.lido = S.indo = 0; S.n++; return 0; }
static NVENCSTATUS NVENCAPI desmapeia(void *e, NV_ENC_INPUT_PTR m) { EXIGE(e == &S && S.mapa && !S.indo && m == (void *)&S.mapa, S.mapa, S.indo); S.mapa = 0; return 0; }
static NVENCSTATUS NVENCAPI esquece(void *e, NV_ENC_REGISTERED_PTR r) { EXIGE(e == &S && !S.mapa && r == (void *)&S.tex, S.mapa, 0); S.tex = 0; return 0; }
static NVENCSTATUS NVENCAPI joga(void *e, NV_ENC_OUTPUT_PTR b) { EXIGE(e == &S && b == (void *)&S.n && !S.indo, S.indo, 0); return 0; }
static NVENCSTATUS NVENCAPI fecha(void *e) { EXIGE(e == &S && !S.mapa && !S.indo && !S.tex, S.mapa, S.indo); S.aberto = 0; diz("fechou certo", S.n, 0); return 0; }
__declspec(dllexport) NVENCSTATUS NVENCAPI NvEncodeAPIGetMaxSupportedVersion(uint32_t *v) { *v = 12 << 4 | 2; return 0; }
__declspec(dllexport) NVENCSTATUS NVENCAPI NvEncodeAPICreateInstance(NV_ENCODE_API_FUNCTION_LIST *f) {
  V(f, NV_ENCODE_API_FUNCTION_LIST_VER);
  if (!nq) { for (const unsigned char *p = vid; p + 5 < vidf; p++) if (!p[0] && !p[1] && !p[2] && p[3] == 1 && p[4] == 9) ini[nq++] = p - vid; ini[nq] = vidf - vid; }
  EXIGE(nq == 60, nq, 0);
  f->nvEncOpenEncodeSessionEx = abre; f->nvEncGetEncodePresetConfigEx = preset; f->nvEncInitializeEncoder = inicia; f->nvEncCreateBitstreamBuffer = saida;
  f->nvEncRegisterResource = registra; f->nvEncMapInputResource = mapeia; f->nvEncEncodePicture = codifica; f->nvEncLockBitstream = tranca; f->nvEncUnlockBitstream = destranca;
  f->nvEncUnmapInputResource = desmapeia; f->nvEncUnregisterResource = esquece; f->nvEncDestroyBitstreamBuffer = joga; f->nvEncDestroyEncoder = fecha; return 0;
}
