# Instala a 0.4.1 publicada (The Gaming), deixa o app novo trocar tudo para Tsuzuku sozinho, instala por cima e remove.
$ErrorActionPreference = 'Stop'
$inst = Join-Path (Get-Location) 'Tsuzuku-Instalador.exe'
$prog = "$env:LOCALAPPDATA\Programs"; $velha = "$prog\TheGaming"; $pasta = "$prog\Tsuzuku"; $exe = "$pasta\Tsuzuku.exe"; $dados = "$env:LOCALAPPDATA\com.krul.thegaming"
$base = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'; $un = "$base\Uninstall\Tsuzuku"; $unV = "$base\Uninstall\TheGaming"; $run = "$base\Run"
$mesa = [Environment]::GetFolderPath('Desktop'); $menu = [Environment]::GetFolderPath('Programs')
$versao = (Get-Content changelog.json -Raw -Encoding utf8 | ConvertFrom-Json)[0].versao
function Confere($texto, $ok) { if (-not $ok) { throw "Falhou: $texto" }; Write-Host "ok: $texto" }
function Espera($texto, $teste) { for ($i = 0; $i -lt 90; $i++) { try { if (& $teste) { Write-Host "ok: $texto"; return } } catch {}; Start-Sleep 1 }; Get-CimInstance Win32_Process | Where-Object Name -match 'suzuku|gaming' | ForEach-Object CommandLine | Out-Host; throw "Falhou: $texto" }
function Roda($arq, $arg) { $p = Start-Process $arq -ArgumentList $arg -PassThru; if (-not $p.WaitForExit(90000)) { $p.Kill(); throw "$arq travou" }; $p.ExitCode }

$ant = Join-Path $env:RUNNER_TEMP 'antigo.exe'
Invoke-WebRequest 'https://github.com/KrulTepesk/the-gaming/releases/download/v0.4.1/TheGaming-Instalador.exe' -OutFile $ant
Confere 'instalou a 0.4.1' ((Roda $ant '/S') -eq 0 -and (Test-Path "$velha\TheGaming.exe") -and (Test-Path "$mesa\The Gaming.lnk"))
New-Item -ItemType Directory -Force $dados | Out-Null
python .github/banco.py "$dados\dados.db"; if ($LASTEXITCODE) { throw 'nao criou os dados' }

# a atualizacao troca so o arquivo, com o nome antigo; o app novo faz o resto
Copy-Item teste-atualiza.exe "$velha\TheGaming.exe" -Force
$serv = Join-Path $env:RUNNER_TEMP 'servidor'; New-Item -ItemType Directory -Force $serv | Out-Null; Copy-Item $inst $serv
@{versao = $versao; titulo = 'x'; itens = @(); windows = @{url = ''; sha256 = '' }; instalador = @{url = 'http://127.0.0.1:9922/Tsuzuku-Instalador.exe'; sha256 = (Get-FileHash $inst).Hash } } | ConvertTo-Json -Depth 5 | Set-Content "$serv/versao.json" -Encoding utf8NoBOM
$http = Start-Process python -ArgumentList '-m', 'http.server', '9922', '--bind', '127.0.0.1', '--directory', $serv -PassThru
for ($i = 0; $i -lt 30; $i++) { try { Invoke-RestMethod 'http://127.0.0.1:9922/versao.json' -TimeoutSec 2 | Out-Null; break } catch { Start-Sleep 1 } }; Write-Host "servidor pronto depois de $i s"
$aviso = Join-Path $env:RUNNER_TEMP 'instalado.json'; $env:TG_AUTOTESTE = $aviso
Start-Process "$velha\TheGaming.exe"
Espera 'reabriu como Tsuzuku' { (Get-Process Tsuzuku).Path -eq $exe -and -not (Get-Process TheGaming -ErrorAction SilentlyContinue) }
Espera 'com os mesmos dados' { (Get-Content $aviso -Raw | ConvertFrom-Json).itens -eq 1 }
Confere 'tirou o programa antigo' (-not (Test-Path $velha) -and -not (Test-Path $unV) -and -not (Get-ItemProperty $run).TheGaming)
Confere 'trocou os atalhos' ((Test-Path "$mesa\Tsuzuku.lnk") -and (Test-Path "$menu\Tsuzuku.lnk") -and -not (Test-Path "$mesa\The Gaming.lnk") -and -not (Test-Path "$menu\The Gaming.lnk"))
Confere 'manteve abrir com o Windows' ((Get-ItemProperty $run).Tsuzuku -eq "`"$exe`" --bandeja")
Confere 'aparece em Aplicativos' ((Get-ItemProperty $un).DisplayName -eq 'Tsuzuku' -and (Get-ItemProperty $un).DisplayVersion -eq $versao)
$http | Stop-Process -Force
$av = 'HKCU:\Software\Classes\AppUserModelId'
Confere 'avisos com o nome novo' ((Get-ItemProperty "$av\com.krul.tsuzuku").DisplayName -eq 'Tsuzuku' -and (Test-Path (Get-ItemProperty "$av\com.krul.tsuzuku").IconUri) -and -not (Test-Path "$av\com.krul.thegaming"))
Add-Type -AssemblyName System.Drawing, System.Windows.Forms; New-Item -ItemType Directory -Force prints | Out-Null; Start-Sleep 3
try { $t = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f = New-Object Drawing.Bitmap $t.Width, $t.Height; [Drawing.Graphics]::FromImage($f).CopyFromScreen(0, 0, 0, 0, $f.Size); $f.Save("$PWD/prints/instalado.png") } catch {}

Set-ItemProperty $un DisplayVersion '0.0.1'; Remove-Item "$mesa\Tsuzuku.lnk"
Confere 'instala por cima com o app aberto' ((Roda $inst '/S') -eq 0 -and -not (Get-Process Tsuzuku -ErrorAction SilentlyContinue))
Confere 'nao recria o atalho que a pessoa apagou' (-not (Test-Path "$mesa\Tsuzuku.lnk"))
Confere 'usou a mesma pasta' ((Get-ItemProperty $un).InstallLocation -eq $pasta)
Roda "$pasta\Desinstalar.exe" '/S' | Out-Null
Espera 'removeu o programa' { -not (Test-Path $exe) -and -not (Test-Path $un) }
Confere 'manteve os dados' (Test-Path "$dados\dados.db")

# quem escolheu outra pasta continua nela
Confere 'instalou a 0.4.1 em outra pasta' ((Roda $ant '/S /D=C:\Jogos Teste\TG') -eq 0)
Confere 'troca na mesma pasta' ((Roda $inst '/S') -eq 0 -and (Test-Path 'C:\Jogos Teste\TG\Tsuzuku.exe') -and -not (Test-Path 'C:\Jogos Teste\TG\TheGaming.exe'))
