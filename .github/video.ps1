# Num Windows de verdade: baixa o player, toca um video de uma cor so e confere, pela cor dos pixels,
# que o video aparece por tras e os controles por cima. Depois ve se o episodio foi marcado e se os clipes tem miniatura.
$ErrorActionPreference = 'Stop'
if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) { choco install ffmpeg -y --no-progress | Out-Null; $env:Path += ';C:\ProgramData\chocolatey\bin' }
$t = Join-Path $env:RUNNER_TEMP 'pc'; $ani = "$t\Animes"; $env:TG_VIDEOS = "$t\Videos"; $lol = "$t\Videos\NVIDIA\League of Legends"; $dis = "$t\Videos\Discord Clips"
New-Item -ItemType Directory -Force $ani, $lol, $dis, prints | Out-Null
"1`n00:00:00,000 --> 00:00:40,000`nLegenda de teste: ação, coração`n" | Set-Content "$t\l.srt" -Encoding utf8
foreach ($n in '01', '02') { ffmpeg -v error -y -f lavfi -i 'color=c=0x2060C0:s=1280x720:r=30:d=30' -f lavfi -i 'sine=330:d=30' -f lavfi -i 'sine=660:d=30' -i "$t\l.srt" -map 0 -map 1 -map 2 -map 3 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac -c:s srt -metadata:s:a:0 language=jpn -metadata:s:a:1 language=por -metadata:s:s:0 language=por "$ani\[Fan] Yamato - $n.mkv" }
ffmpeg -v error -y -f lavfi -i 'testsrc2=s=1280x720:r=30:d=9' -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$lol\League of Legends 2026.12.20 - 21.33.10.05.DVR.mp4"
ffmpeg -v error -y -f lavfi -i 'smptebars=s=1280x720:r=30:d=5' -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$dis\League of Legends_26296f44-1135-465d-bc9b-eeb779f1f534.mp4"
if ((Get-ChildItem $t -Recurse -File).Count -lt 5) { throw 'nao criou os videos' }

$env:TG_TESTA_CORTE = "$t\pede.txt"
$aviso = Join-Path $env:RUNNER_TEMP 'vid.json'; $env:TG_AUTOTESTE = $aviso; $env:TG_DIR = Join-Path $env:RUNNER_TEMP 'dados-vid'
function Banco($sql) { python -c "import sqlite3,sys,json;c=sqlite3.connect(r'$env:TG_DIR\dados.db',timeout=20);r=c.execute(sys.argv[1]).fetchall();c.commit();print(json.dumps(r))" $sql }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;using System.Text;using System.Runtime.InteropServices;
public static class K {
  delegate bool F(IntPtr h, IntPtr l); public struct R { public int L, T, Ri, B; } public struct Pt { public int X, Y; }
  [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref Pt p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  public static IntPtr Acha(string fim) { IntPtr r = IntPtr.Zero; EnumWindows((h, x) => { var s = new StringBuilder(300); GetWindowTextW(h, s, 300); if (IsWindowVisible(h) && s.ToString().EndsWith(fim)) { r = h; return false; } return true; }, IntPtr.Zero); return r; }
  public static void Clica(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(120); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  public static void Tecla(params byte[] k) { foreach (var x in k) keybd_event(x, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); Array.Reverse(k); foreach (var x in k) keybd_event(x, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(60); }
}
'@
function Foto($nome) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($f).CopyFromScreen(0, 0, 0, 0, $f.Size); $f.Save("$PWD/prints/$nome.png")
  $m = New-Object IO.MemoryStream; $f.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg); Write-Host "FOTO $nome $([Convert]::ToBase64String($m.ToArray()))"; $f
}
function Espera($texto, $teste, $vezes = 60) { for ($i = 0; $i -lt $vezes; $i++) { if (& $teste) { Write-Host "ok: $texto"; return }; if ($p.HasExited) { throw "O app fechou sozinho em: $texto" }; Start-Sleep 1 }; Foto 'falhou' | Out-Null; if (Test-Path "$env:TG_DIR\player.log") { Get-Content "$env:TG_DIR\player.log" -Tail 60 | Out-Host }; throw "Falhou: $texto" }
$p = Start-Process ./Tsuzuku.exe -PassThru
Espera 'a janela abre' { Test-Path $aviso } 120
Banco "INSERT INTO items(kind,title,status,progress,total,minutes,local,created,updated) VALUES('anime','Yamato','andamento',0,12,24,'$ani',1,1)" | Out-Null
[K]::Tecla(0x11, 0x12, 0x47); Start-Sleep 5
foreach ($k in 'YAMATO'.ToCharArray()) { [K]::Tecla([byte][char]$k) }; Start-Sleep 1; [K]::Tecla(0x0D)
Espera 'baixa o player e abre o episodio 1' { (Banco "SELECT COUNT(*) FROM videos WHERE pos>1") -eq '[[1]]' } 150
$h = [K]::Acha('Yamato - Ep. 1 - Tsuzuku'); if ($h -eq [IntPtr]::Zero) { throw 'Nao achei a janela do player' }
[K]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 1000, 660, 0) | Out-Null; Start-Sleep 1
$r = New-Object K+R; [K]::GetClientRect($h, [ref]$r) | Out-Null; $o = New-Object K+Pt; [K]::ClientToScreen($h, [ref]$o) | Out-Null
[K]::SetCursorPos($o.X + 300, $o.Y + 200) | Out-Null; Start-Sleep -Milliseconds 300; [K]::SetCursorPos($o.X + 320, $o.Y + 220) | Out-Null; Start-Sleep -Milliseconds 400
$f = Foto 'player'
$c = $f.GetPixel($o.X + [int]($r.Ri / 2), $o.Y + [int]($r.B * 0.4)); Write-Host "meio da tela: $c"
if ([Math]::Abs($c.R - 0x20) -gt 25 -or [Math]::Abs($c.G - 0x60) -gt 25 -or [Math]::Abs($c.B - 0xC0) -gt 25) { throw 'O video nao aparece atras dos controles' }
$achou = $false; for ($y = $r.B - 110; $y -lt $r.B - 50; $y++) { $c = $f.GetPixel($o.X + 30, $o.Y + $y); if ($c.R -gt 220 -and $c.G -lt 110 -and $c.B -lt 100) { $achou = $true } }
if (-not $achou) { throw 'Os controles nao aparecem por cima do video' }
Write-Host 'ok: video atras, controles na frente'
# clique no meio pausa: prova que o mouse chega na pagina, e nao no mpv
[K]::Clica($o.X + 320, $o.Y + 220); Start-Sleep 7; $a = Banco 'SELECT pos FROM videos'; Start-Sleep 6; $b = Banco 'SELECT pos FROM videos'
if ($a -ne $b) { throw "O clique nao pausou: $a $b" }; Write-Host 'ok: clique pausa'
[K]::Tecla(0x20)
Espera 'marca o episodio no fim' { (Banco "SELECT progress FROM items WHERE title='Yamato'") -eq '[[1.0]]' } 60
Espera 'vai sozinho para o episodio 2' { [K]::Acha('Yamato - Ep. 2 - Tsuzuku') -ne [IntPtr]::Zero } 80
[K]::PostMessageW([K]::Acha('Yamato - Ep. 2 - Tsuzuku'), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Espera 'fechar a janela fecha o mpv' { -not (Get-Process mpv -ErrorAction SilentlyContinue) } 20

$h = [K]::Acha('Tsuzuku'); [K]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 1000, 700, 0) | Out-Null; Start-Sleep 1
$o = New-Object K+Pt; [K]::ClientToScreen($h, [ref]$o) | Out-Null
[K]::Clica($o.X + 70, $o.Y + 321); Start-Sleep 6; [K]::SetCursorPos($o.X + 600, $o.Y + 40) | Out-Null; Start-Sleep 1
function Cores { $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f = New-Object Drawing.Bitmap $b.Width, $b.Height; [Drawing.Graphics]::FromImage($f).CopyFromScreen(0, 0, 0, 0, $f.Size); $cores = @{}
  for ($x = 244; $x -lt 700; $x += 5) { for ($y = 268; $y -lt 385; $y += 6) { $c = $f.GetPixel($o.X + $x, $o.Y + $y); if ([Math]::Max($c.R, [Math]::Max($c.G, $c.B)) - [Math]::Min($c.R, [Math]::Min($c.G, $c.B)) -gt 120) { $cores["$([int]($c.R/64))$([int]($c.G/64))$([int]($c.B/64))"] = 1 } } }; $cores.Count }
$t0 = Get-Date; for ($i = 0; $i -lt 60 -and @(Get-ChildItem "$env:TG_DIR\minis\*.jpg" -ErrorAction SilentlyContinue).Count -lt 2; $i++) { Start-Sleep -Milliseconds 500 }; Write-Host "miniaturas guardadas em $([int]((Get-Date) - $t0).TotalSeconds) s, mais uns 7 s da abertura da aba"
$lt = Get-Content "$env:TG_DIR\minis\tempo.log"; $lt | Out-Host; if ($lt -match 'imagem ([3-9]|\d{2,})\.\d+s') { throw 'Miniatura demorou mais de 3 segundos' }; Start-Sleep 2; Write-Host "$(Cores) cores"
Foto 'clipes' | Out-Null
if ((Cores) -lt 5) {
  Get-ChildItem "$env:TG_DIR\minis" -Recurse -ErrorAction SilentlyContinue | Out-Host
  New-Item -ItemType Directory -Force "$t\m" | Out-Null; $v = (Get-ChildItem $lol)[0].FullName
  Measure-Command { & "$env:TG_DIR\player\mpv.exe" --no-config --load-scripts=no --ytdl=no --ao=null --no-sub --frames=1 --start=10% --vo=image --vo-image-format=jpg --vf=scale=480:-2 "--vo-image-outdir=$t\m" "--log-file=$t\m.log" -- $v | Out-Host } | Out-Host
  Get-ChildItem "$t\m" | Out-Host; Get-Content "$t\m.log" -Tail 40 | Out-Host; throw 'As miniaturas dos clipes nao apareceram'
}
Write-Host 'ok: clipes com miniatura'
# corta e junta de dentro do app
@((Get-ChildItem $lol)[0].FullName, (Get-ChildItem $dis)[0].FullName) | Set-Content "$t\pede.txt" -Encoding utf8
Espera 'o app corta e junta' { Test-Path "$env:TG_DIR\corte.json" } 90
$cj = Get-Content "$env:TG_DIR\corte.json" -Raw -Encoding utf8; Write-Host $cj; $cj = $cj | ConvertFrom-Json
$q = "$t\pe.jpg"; ffprobe -v error -show_entries stream=codec_name,width,height,duration -of csv=p=0 $cj.fx.path | Out-Host; ffmpeg -v error -y -ss 1.5 -i $cj.fx.path -frames:v 1 -vf scale=360:-1 $q; Write-Host "FOTO pe $([Convert]::ToBase64String([IO.File]::ReadAllBytes($q)))"
if ($cj.erro_fx) { throw "O corte em pe falhou: $($cj.erro_fx)" }
if ($cj.erro -or -not (Test-Path -LiteralPath $cj.r.path) -or -not $cj.r.copiou) { Get-Content "$env:TG_DIR\cortes\erro.txt" -ErrorAction SilentlyContinue | Out-Host; throw 'O app nao cortou' }
if (@(Get-ChildItem "$env:TG_DIR\minis\*.jpg").Count -lt 2) { throw 'As miniaturas nao ficaram guardadas' }; Write-Host 'ok: miniaturas guardadas'
# so informa: quanto demora num clipe de 1 minuto em 1080p60
ffmpeg -v error -y -f lavfi -i 'testsrc2=s=1920x1080:r=60:d=10' -vf noise=alls=12:allf=t -c:v libx264 -preset ultrafast -b:v 11M -g 300 -pix_fmt yuv420p "$t\dez.mp4"
ffmpeg -v error -y -stream_loop 5 -i "$t\dez.mp4" -c copy "$t\um.mp4"
$env:TG_MEDE = "$t\um.mp4"; $env:TG_MPV = "$env:TG_DIR\player\mpv.exe"
Push-Location src-tauri; cargo test --locked --release -- --ignored mede --nocapture 2>&1 | Select-String 'mpv ' | Out-Host; Pop-Location; $global:LASTEXITCODE = 0

# cortar, diminuir e juntar com o mpv do Windows; Lixeira; canal do Discord
$env:TG_CORTE = "$t\corte"; New-Item -ItemType Directory -Force $env:TG_CORTE | Out-Null
ffmpeg -v error -y -stream_loop 5 -i "$t\dez.mp4" -f lavfi -i 'sine=440:d=60' -map 0:v -map 1:a -c:v copy -c:a aac -t 60 "$env:TG_CORTE\um.mp4"
ffmpeg -v error -y -i "$t\dez.mp4" -f lavfi -i 'sine=440:d=10' -f lavfi -i 'sine=880:d=10' -map 0:v -map 1:a -map 2:a -c:v copy -c:a aac "$env:TG_CORTE\dois.mp4"
ffmpeg -v error -y -f lavfi -i 'smptebars=s=1280x720:r=30:d=5' -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$env:TG_CORTE\mudo.mp4"
ffmpeg -v error -y -f lavfi -i 'sine=700:d=5' "$env:TG_CORTE\musica.mp3"
ffmpeg -v error -y -f lavfi -i 'testsrc=s=2560x1080:r=60:d=5' -f lavfi -i 'sine=880:d=5' -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac "$env:TG_CORTE\largo.mp4"
$env:TG_AREA = "$t\area"; New-Item -ItemType Directory -Force "$env:TG_AREA\pasta" | Out-Null; $ws = New-Object -ComObject WScript.Shell
foreach ($x in @('League of Legends', "$env:TEMP\RiotClientServices.exe", '--launch-product=league_of_legends --launch-patchline=live'), @("Bloco $([char]0xE7)$([char]0xE3)o - Atalho", "$env:WINDIR\System32\notepad.exe", ''), @('Discord', "$env:TEMP\Update.exe", '--processStart Discord.exe'), @('pasta\Uninstall Discord', "$env:TEMP\Update.exe", '--uninstall'), @('Pasta', "$env:TG_AREA\pasta", ''), @('Documento', "$t\l.srt", '')) { $a = $ws.CreateShortcut("$env:TG_AREA\atalho.lnk"); $a.TargetPath = $x[1]; $a.Arguments = $x[2]; $a.Save(); Move-Item "$env:TG_AREA\atalho.lnk" "$env:TG_AREA\$($x[0]).lnk" }
"[InternetShortcut]`r`nURL=steam://rungameid/1145360" | Set-Content "$env:TG_AREA\Hades.url"; "[InternetShortcut]`r`nURL=https://exemplo.com" | Set-Content "$env:TG_AREA\Site.url"
$env:TG_DISCORD = '\\.\pipe\tsdisc-'; $dl = "$t\disc.txt"; $dj = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', '.github/discord.ps1', $dl -PassThru -NoNewWindow
Espera 'o Discord de mentira esta no ar' { Test-Path $dl } 30
Push-Location src-tauri; $sai = cargo test --locked --release -- --ignored _de_verdade --nocapture --test-threads=1 2>&1; $cod = $LASTEXITCODE; Pop-Location
$sai | Select-String 'corte |montagem |diminuiu |som de |area |ok$|panicked|assert|left|right|test ' | Out-Host; Get-Content $dl | Out-Host
if ($cod) { $sai | Select-Object -Last 40 | Out-Host; throw 'O corte, a Lixeira ou o Discord falhou' }
if (-not (Get-Process notepad -ErrorAction SilentlyContinue)) { throw 'O atalho nao abriu o programa' }; Get-Process notepad | Stop-Process -Force; Write-Host 'ok: atalho da Area de Trabalho abre o programa'
$env:TG_AREA = $null
$dj | Stop-Process -Force -ErrorAction SilentlyContinue
$lx = (New-Object -ComObject Shell.Application).Namespace(10).Items() | ForEach-Object { $_.Name }; Write-Host "na Lixeira: $lx"
if (-not ($lx -like 'tsuzuku lixeira*')) { throw 'O arquivo nao foi para a Lixeira' }; Write-Host 'ok: apagar manda para a Lixeira'

# clicar em Assistir no aviso do Windows abre o episodio
Start-Process ./Tsuzuku.exe -ArgumentList '--aviso', "the-gaming:assistir/$((Banco "SELECT id FROM items WHERE title='Yamato'").Trim('[', ']'))" -Wait
Espera 'o aviso abre o episodio' { [K]::Acha('Yamato - Ep. 2 - Tsuzuku') -ne [IntPtr]::Zero } 30
$p | Stop-Process -Force; Start-Sleep 1
