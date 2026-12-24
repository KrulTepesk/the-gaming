# O app grava um jogo de mentira: clipe sozinho pelos avisos do LoL, clipe pelo atalho e teste de quadros por segundo.
$ErrorActionPreference = 'Stop'
$env:TG_AUTOTESTE = Join-Path $env:RUNNER_TEMP 'clipes.json'
$env:TG_DIR = Join-Path $env:RUNNER_TEMP 'dados-clipes'; $env:TG_VIDEOS = Join-Path $env:RUNNER_TEMP 'videos-clipes'
$env:TG_TESTA_FPS = Join-Path $env:RUNNER_TEMP 'vai-fps'
New-Item -ItemType Directory -Force $env:TG_VIDEOS | Out-Null
function Banco($sql) { python -c "import sqlite3,sys,json;c=sqlite3.connect(r'$env:TG_DIR\dados.db',timeout=20);r=c.execute(sys.argv[1]).fetchall();c.commit();print(json.dumps(r,ensure_ascii=True))" $sql }
function Espera($texto, $teste, $vezes = 60) { for ($i = 0; $i -lt $vezes; $i++) { if (& $teste) { Write-Host "ok: $texto"; return }; if ($p.HasExited) { throw "O app fechou sozinho (codigo $($p.ExitCode)) em: $texto" }; Start-Sleep 1 }; Get-Content "$env:TG_DIR/detalhes.json" -ErrorAction SilentlyContinue; throw "Falhou: $texto" }
$p = Start-Process ./Tsuzuku.exe -ArgumentList '--bandeja' -PassThru
Espera 'cria o banco' { Test-Path "$env:TG_DIR/dados.db" }; Start-Sleep 3
Stop-Process -Id $p.Id -Force; Start-Sleep 1
Banco "INSERT INTO settings(k,v) VALUES('grava','1'),('g_seg','15')" | Out-Null
$p = Start-Process ./Tsuzuku.exe -ArgumentList '--bandeja' -PassThru
Copy-Item prova/target/release/prova.exe 'League of Legends.exe'
$jogo = Start-Process './League of Legends.exe' -ArgumentList 'jogo', '240' -PassThru
$lol = Start-Process python -ArgumentList '.github/lol.py', '25' -PassThru -NoNewWindow
Espera 'clipe sozinho do triple' { (Banco "SELECT nome FROM clips WHERE tipo='auto'") -like '*Triple kill de Ahri*' } 90
Add-Type 'using System;using System.Runtime.InteropServices;public static class T{[DllImport("user32.dll")]public static extern void keybd_event(byte k,byte s,uint f,UIntPtr e);}'
foreach ($e in @(0x12, 0), @(0x77, 0), @(0x77, 2), @(0x12, 2)) { [T]::keybd_event($e[0], 0, $e[1], [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
Espera 'clipe pelo atalho Alt+F8' { (Banco "SELECT COUNT(*) FROM clips WHERE tipo='manual'") -eq '[[1]]' } 30
$m = Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq $p.Id }; Write-Host "memoria gravando: $([math]::Round($m.WorkingSetSize/1MB)) MB"
pip install -q av numpy pillow 2>&1 | Out-Null
$l = Get-ChildItem $env:TG_VIDEOS -Recurse -File; $l | ForEach-Object { Write-Host "$($_.FullName) $([math]::Round($_.Length/1KB)) KB"; python prova/ve.py $_.FullName 2>$null | Where-Object { $_ -notlike 'IMG*' }; if ($LASTEXITCODE) { throw 'O clipe nao abre' } }
if ($l.Count -ne 2) { throw 'Eram para ser 2 clipes' }
Set-Content $env:TG_TESTA_FPS 'vai'
Espera 'conta os quadros com e sem a gravacao' { Test-Path "$env:TG_DIR/fps.json" } 110
Get-Content "$env:TG_DIR/fps.json", "$env:TG_DIR/detalhes.json"
if ((Get-Content "$env:TG_DIR/fps.json" -Raw) -notlike 'Ok*') { throw 'O teste de quadros falhou' }
# fechou o jogo: para de gravar e solta a memoria
Stop-Process -Id $jogo.Id -Force; Start-Sleep 12
$m = Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq $p.Id }; Write-Host "memoria parado: $([math]::Round($m.WorkingSetSize/1MB)) MB, processador $([math]::Round($p.TotalProcessorTime.TotalSeconds, 1)) s no teste todo"
if ($p.HasExited) { throw 'O app fechou sozinho' }
$lol, $p | Stop-Process -Force -ErrorAction SilentlyContinue
Remove-Item Env:TG_VIDEOS, Env:TG_TESTA_FPS
