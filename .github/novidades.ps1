# Num Windows de verdade: percebe o episodio pelo titulo da janela, atalho global, leitor e estante no celular.
$ErrorActionPreference = 'Stop'
$aviso = Join-Path $env:RUNNER_TEMP 'nov.json'; $env:TG_AUTOTESTE = $aviso; $env:TG_TESTE_SEG = '8'
$env:TG_DIR = Join-Path $env:RUNNER_TEMP 'dados-nov'; $conta = Join-Path $env:RUNNER_TEMP 'conta.txt'
New-Item -ItemType Directory -Force prints | Out-Null; '' | Set-Content $conta
function Banco($sql) { python -c "import sqlite3,sys,json;c=sqlite3.connect(r'$env:TG_DIR\dados.db',timeout=20);r=c.execute(sys.argv[1]).fetchall();c.commit();print(json.dumps(r))" $sql }
function Espera($texto, $teste, $vezes = 60) { for ($i = 0; $i -lt $vezes; $i++) { if (& $teste) { Write-Host "ok: $texto"; return }; if ($p.HasExited) { throw "O app fechou sozinho (codigo $($p.ExitCode)) em: $texto" }; Start-Sleep 1 }; Foto 'falhou'; throw "Falhou: $texto" }
function Foto($nome) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $t = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f = New-Object Drawing.Bitmap $t.Width, $t.Height
  try { [Drawing.Graphics]::FromImage($f).CopyFromScreen(0, 0, 0, 0, $f.Size); $f.Save("$PWD/prints/$nome.png"); if ($nome -eq 'falhou') { $q = New-Object Drawing.Bitmap $f, 800, 600; $m = New-Object IO.MemoryStream; $q.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg); Write-Host "FOTO $nome $([Convert]::ToBase64String($m.ToArray()))" } } catch { Write-Host "sem foto: $_" }
}
Add-Type @'
using System;using System.Text;using System.Collections.Generic;using System.Runtime.InteropServices;
public static class J {
  delegate bool F(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  public static string Lista() { var l = new List<string>(); EnumWindows((h, x) => { var s = new StringBuilder(300); GetWindowTextW(h, s, 300); if (IsWindowVisible(h) && s.Length > 0) l.Add(s.ToString()); return true; }, IntPtr.Zero); return string.Join("\n", l); }
  public static void Tecla(params byte[] k) { foreach (var x in k) keybd_event(x, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); Array.Reverse(k); foreach (var x in k) keybd_event(x, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(60); }
}
'@
$site = Start-Process python -ArgumentList '.github/site.py', $conta -PassThru -NoNewWindow
$p = Start-Process ./Tsuzuku.exe -PassThru
Espera 'a janela abre' { (Test-Path $aviso) -and (Get-Content $aviso -Raw) -like '*Edg/*' } 120
Banco "INSERT INTO items(kind,title,status,progress,total,minutes,created,updated) VALUES('anime','86 EIGHTY-SIX','andamento',3,11,24,1,1)" | Out-Null
Banco "INSERT INTO items(kind,title,status,progress,link,created,updated) VALUES('manhua','Tales of Demons and Gods','andamento',400,'http://127.0.0.1:8123/manga/tales/capitulo-412',1,1)" | Out-Null
Banco "INSERT OR REPLACE INTO settings(k,v) VALUES('auto','sozinho')" | Out-Null
Banco "INSERT OR REPLACE INTO settings(k,v) VALUES('tel','1')" | Out-Null

$w = Start-Process powershell -ArgumentList '-NoProfile', '-Command', '"Add-Type -AssemblyName System.Windows.Forms; $f=New-Object Windows.Forms.Form; $f.Text=''86 EIGHTY-SIX Undertaker - Assista na Crunchyroll - Google Chrome''; $f.ShowDialog()"' -PassThru
Espera 'marca o episodio 4 pelo titulo da janela' { (Banco "SELECT progress FROM items WHERE kind='anime'") -eq '[[4.0]]' } 90
Stop-Process $w -Force

[J]::Tecla(0x11, 0x12, 0x47)
for ($i = 0; $i -lt 8 -and [J]::Lista() -notmatch 'Busca r'; $i++) { Start-Sleep 1 }
if ([J]::Lista() -notmatch 'Busca r') { $p.Refresh(); Write-Host "nao abriu de primeira. Respondendo: $($p.Responding). Janelas: $([J]::Lista() -replace "`n", ' | ')"; if (-not $p.Responding) { Foto 'falhou'; throw 'O app travou' }; [J]::Tecla(0x11, 0x12, 0x47) }
Espera 'Ctrl+Alt+G abre a busca rapida' { [J]::Lista() -match 'Busca r' } 20
Start-Sleep 4
foreach ($k in 'TALES'.ToCharArray()) { [J]::Tecla([byte][char]$k) }
Start-Sleep 1; Foto 'rapida'
[J]::Tecla(0x0D)
Espera 'Enter abre o leitor' { [J]::Lista() -match 'Tales of Demons and Gods.*Tsuzuku' } 30
Espera 'o leitor salva o capitulo 412' { (Banco "SELECT progress FROM items WHERE kind='manhua'") -eq '[[412.0]]' } 60
Foto 'leitor'; Start-Sleep 5
$c = Get-Content $conta -Raw; Write-Host "a pagina conseguiu: $c"
if ($c -match 'VAZOU|ABRIU') { throw 'A pagina de fora mexeu no app' }
if ($c -notmatch 'ipc=' -or $c -notmatch 'ainda=aqui') { throw 'A pagina nao ficou no lugar' }
if ([J]::Lista() -match 'Busca r') { throw 'A busca rapida devia ter fechado' }

# reabre com o celular e a extensao ligados
$p | Stop-Process -Force; Start-Sleep 3; Remove-Item $aviso
Banco "INSERT OR REPLACE INTO settings(k,v) VALUES('ext','1')" | Out-Null
$p = Start-Process ./Tsuzuku.exe -PassThru
Espera 'reabre' { Test-Path $aviso } 120
$t = Banco "SELECT v FROM settings WHERE k='tel_token'"; Write-Host "codigo do celular criado: $($t.Length -gt 10)"
if ((Invoke-WebRequest http://127.0.0.1:47812/ -UseBasicParsing).Content -notlike '*Tsuzuku*') { throw 'O celular nao abre' }
$sem = Invoke-WebRequest http://127.0.0.1:47812/api/estante -SkipHttpErrorCheck
if ($sem.StatusCode -ne 401) { throw "Sem codigo devia negar: $($sem.StatusCode)" }
$cod = ($(Banco "SELECT v FROM settings WHERE k='tel_token'") | ConvertFrom-Json)[0]
$e = Invoke-RestMethod http://127.0.0.1:47812/api/estante -Headers @{'X-Codigo' = "$cod" }
Write-Host "ok: celular le $($e.Count) obras"; if ($e.Count -ne 2) { throw 'Estante errada no celular' }
# a extensao: a pasta, quem pode falar com o app e o episodio que ela conta
$x = "$env:TG_DIR\extensao"; if (-not (Test-Path "$x\manifest.json")) { throw 'Nao escreveu a pasta da extensao' }
if ((Invoke-WebRequest http://127.0.0.1:47814/oi -Method Post -Body '{}' -SkipHttpErrorCheck).StatusCode -ne 403) { throw 'Atendeu quem nao e a extensao' }
$h = @{Origin = 'chrome-extension://inmbkihgejpnkpcfdedahfmdbkocjalj' }
Write-Host "ok: a extensao conversa, versao $((Invoke-RestMethod http://127.0.0.1:47814/oi -Method Post -Body '{}' -Headers $h).versao)"
$v = @{aba = 1; site = 'Crunchyroll'; nome = '86 EIGHTY-SIX'; temp = 1; ep = 9; pos = 100; dur = 1420; tocando = $true } | ConvertTo-Json
$r = Invoke-RestMethod http://127.0.0.1:47814/estado -Method Post -Body $v -Headers $h; Write-Host "a extensao recebeu: $($r | ConvertTo-Json -Compress -Depth 4)"
if ($r.achou.num -ne 9) { throw 'Nao achou a obra pela extensao' }
$p, $site | Stop-Process -Force -ErrorAction SilentlyContinue
