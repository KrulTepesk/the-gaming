# Instala de verdade por cima de uma "Toca" 0.1.0, abre, instala por cima e remove.
$ErrorActionPreference = 'Stop'
$inst = Join-Path (Get-Location) 'TheGaming-Instalador.exe'
$pasta = 'C:\Jogos Teste\TheGaming'; $exe = "$pasta\TheGaming.exe"
$un = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TheGaming'; $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$mesa = [Environment]::GetFolderPath('Desktop'); $menu = [Environment]::GetFolderPath('Programs')
$versao = (Get-Content changelog.json -Raw -Encoding utf8 | ConvertFrom-Json)[0].versao
function Confere($texto, $ok) { if (-not $ok) { throw "Falhou: $texto" }; Write-Host "ok: $texto" }
function Espera($texto, $teste) { for ($i = 0; $i -lt 60; $i++) { if (& $teste) { Write-Host "ok: $texto"; return }; Start-Sleep 1 }; throw "Falhou: $texto" }
function Roda($arq, $arg) { $p = Start-Process $arq -ArgumentList $arg -PassThru; if (-not $p.WaitForExit(90000)) { $p.Kill(); throw "$arq travou" }; $p.ExitCode }

# a versao antiga, com dados e abrindo com o Windows, sem atalho na mesa
$velha = "$env:LOCALAPPDATA\Programs\Toca"; $dadosV = "$env:LOCALAPPDATA\com.krul.toca"
New-Item -ItemType Directory -Force $velha, $dadosV | Out-Null; Set-Content "$velha\Toca.exe" x
New-Item 'HKCU:\Software\Toca' -Force | Out-Null; Set-ItemProperty 'HKCU:\Software\Toca' Pasta $velha
if (-not (Test-Path $run)) { New-Item $run -Force | Out-Null }; Set-ItemProperty $run Toca "`"$velha\Toca.exe`" --bandeja"
python -c "import sqlite3;c=sqlite3.connect(r'$dadosV\toca.db');c.executescript('CREATE TABLE items(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, alt TEXT, cover TEXT, status TEXT NOT NULL DEFAULT ''quero'', season INTEGER NOT NULL DEFAULT 1, progress REAL NOT NULL DEFAULT 0, total REAL, score REAL, link TEXT, notes TEXT, genres TEXT, minutes INTEGER, fav INTEGER NOT NULL DEFAULT 0, source TEXT, source_id TEXT, md_id TEXT, seasons TEXT, latest_s INTEGER, latest REAL, exe TEXT, created INTEGER NOT NULL, updated INTEGER NOT NULL, finished INTEGER)');c.execute('INSERT INTO items(kind,title,created,updated) VALUES(''jogo'',''Meu jogo'',1,1)');c.commit()"
if ($LASTEXITCODE) { throw 'nao criou os dados antigos' }

Confere 'instalou' ((Roda $inst "/S /D=$pasta") -eq 0)
Confere 'gravou na pasta escolhida' ((Test-Path $exe) -and (Test-Path "$pasta\Desinstalar.exe"))
Confere 'tirou a Toca' (-not (Test-Path $velha) -and -not (Test-Path 'HKCU:\Software\Toca') -and -not (Get-ItemProperty $run).Toca)
Confere 'manteve abrir com o Windows' ((Get-ItemProperty $run).TheGaming -eq "`"$exe`" --bandeja")
Confere 'manteve a escolha de nao ter atalho na mesa' (-not (Test-Path "$mesa\The Gaming.lnk") -and (Test-Path "$menu\The Gaming.lnk"))
Confere 'aparece em Aplicativos' ((Get-ItemProperty $un).DisplayVersion -eq $versao)

Set-ItemProperty $un DisplayVersion '0.0.1'
$aviso = Join-Path $env:RUNNER_TEMP 'instalado.json'; $env:TG_AUTOTESTE = $aviso
$p = Start-Process $exe -PassThru
Espera 'abre com os dados da Toca' { (Test-Path $aviso) -and (Get-Content $aviso -Raw | ConvertFrom-Json).itens -eq 1 }
Confere 'corrige a versao em Aplicativos' ((Get-ItemProperty $un).DisplayVersion -eq $versao)
Confere 'instala por cima com o app aberto' ((Roda $inst '/S') -eq 0)
Confere 'fechou o app antes' $p.WaitForExit(3000)
Confere 'usou a mesma pasta' ((Get-ItemProperty $un).InstallLocation -eq $pasta)
Roda "$pasta\Desinstalar.exe" '/S' | Out-Null
Espera 'removeu o programa' { -not (Test-Path $exe) -and -not (Test-Path $un) }
Confere 'manteve os dados' (Test-Path "$env:LOCALAPPDATA\com.krul.thegaming\dados.db")
