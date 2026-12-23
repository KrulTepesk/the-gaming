# Abre o programa que vai ser publicado num Windows de verdade: janela, bandeja, musica, icone e tempo de jogo.
$ErrorActionPreference = 'Stop'
$aviso = Join-Path $env:RUNNER_TEMP 'janela.json'; $env:TG_AUTOTESTE = $aviso
$env:TG_DIR = Join-Path $env:RUNNER_TEMP 'dados'
New-Item -ItemType Directory -Force prints | Out-Null
function Pronta { if (-not (Test-Path $aviso)) { return $false }; try { $script:r = Get-Content $aviso -Raw | ConvertFrom-Json } catch { return $false }; $r.janela -like '*Edg/*' -and $r.app -eq $env:VERSAO -and $r.titulo }
function Espera($texto, $teste, $vezes = 60) { for ($i = 0; $i -lt $vezes; $i++) { if (& $teste) { Write-Host "ok: $texto"; return }; if ($p.HasExited) { throw "O app fechou sozinho (codigo $($p.ExitCode)) em: $texto" }; Start-Sleep 1 }; throw "Falhou: $texto" }
function Foto($nome) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $t = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f = New-Object Drawing.Bitmap $t.Width, $t.Height
  try { [Drawing.Graphics]::FromImage($f).CopyFromScreen(0, 0, 0, 0, $f.Size); $f.Save("$PWD/prints/$nome.png") } catch { Write-Host "sem foto: $_" }
}
function Banco($sql) { python -c "import sqlite3,sys,json;c=sqlite3.connect(r'$env:TG_DIR\dados.db',timeout=20);r=c.execute(sys.argv[1]).fetchall();c.commit();print(json.dumps(r))" $sql }

$env:TG_TESTE_SEG = '3'
$p = Start-Process ./Tsuzuku.exe -PassThru
Espera 'a janela abre e carrega' { Pronta } 120
# a janela lembra o lugar e o tamanho
Add-Type 'using System;using System.Runtime.InteropServices;public static class J{[StructLayout(LayoutKind.Sequential)]public struct R{public int L,T,Ri,B;}[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int t,uint f);[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);}'
$p.Refresh(); [J]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, 40, 30, 900, 650, 0) | Out-Null; Start-Sleep 2; $r1 = New-Object J+R; [J]::GetWindowRect($p.MainWindowHandle, [ref]$r1) | Out-Null
$p.CloseMainWindow() | Out-Null; Start-Sleep 4
if ($p.HasExited) { throw 'Devia continuar na bandeja' }
Write-Host 'ok: fechar a janela deixa na bandeja'

# um "jogo" (o Bloco de Notas) e uma musica de mentira tocando no controle de midia do Windows
Banco "INSERT INTO items(kind,title,exe,status,created,updated) VALUES('jogo','AION 2','notepad.exe','andamento',1,1)" | Out-Null
$jogo = Start-Process notepad -PassThru
$musica = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', '.github/musica.ps1' -PassThru -NoNewWindow
Start-Sleep 75
Remove-Item $aviso
Start-Process ./Tsuzuku.exe -Wait   # abrir de novo pelo atalho
Espera 'a janela volta' { Pronta }
Start-Sleep 1; $p.Refresh(); $r2 = New-Object J+R; [J]::GetWindowRect($p.MainWindowHandle, [ref]$r2) | Out-Null; Write-Host "janela antes $($r1.L),$($r1.T),$($r1.Ri),$($r1.B) depois $($r2.L),$($r2.T),$($r2.Ri),$($r2.B)"
if ([Math]::Abs($r1.L - $r2.L) + [Math]::Abs($r1.T - $r2.T) + [Math]::Abs($r1.Ri - $r2.Ri) + [Math]::Abs($r1.B - $r2.B) -gt 12) { throw 'A janela nao lembrou o lugar' }; Write-Host 'ok: a janela lembra o lugar e o tamanho'
Write-Host "tocando agora: $($r.tocando | ConvertTo-Json -Compress -Depth 3 | ForEach-Object { $_.Substring(0, [Math]::Min(300, $_.Length)) })"
Write-Host "ouvidas: $(Banco 'SELECT t.title,t.artist,l.seconds,t.cover FROM listens l JOIN tracks t ON t.id=l.track')"
$s = Banco 'SELECT seconds FROM sessions' ; Write-Host "tempo de jogo: $s"
$i = Banco "SELECT substr(icon,1,30), length(icon), substr(cover,1,120) FROM items"; Write-Host "icone e capa: $i"
Start-Sleep 4; Foto 'janela'
if ($s -eq '[]') { throw 'Nao contou o jogo aberto' }
if ($i -notlike '*data:image/png*') { throw 'Nao pegou o icone do programa' }
$m = Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq $p.Id }; Write-Host "memoria do programa: $([math]::Round($m.WorkingSetSize/1MB)) MB"
# fechou o jogo: faz o resumo
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Espera 'resumo ao fechar o jogo' { (Banco "SELECT v FROM settings WHERE k='sessao'") -like '*AION 2*' } 40
$env:TG_TESTE_SEG = $null
$jogo, $musica, $p | Stop-Process -Force -ErrorAction SilentlyContinue
