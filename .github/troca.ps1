# Simula uma versao nova num servidor local e confere a troca completa do programa.
$ErrorActionPreference = 'Stop'
$pasta = Join-Path $env:RUNNER_TEMP 'troca'; $serv = Join-Path $env:RUNNER_TEMP 'servidor'
New-Item -ItemType Directory -Force $pasta, $serv | Out-Null
$env:TG_DIR = Join-Path $env:RUNNER_TEMP 'dados-troca'
$aviso = Join-Path $env:RUNNER_TEMP 'troca.json'; $env:TG_AUTOTESTE = $aviso
$env:TG_ATUALIZA = 'http://127.0.0.1:9922'
foreach ($x in @(@($env:VERSAO, $pasta), @('99.0.0', $serv))) {
  $env:TG_VERSAO = $x[0]
  Push-Location src-tauri
  cargo build --locked --release --target-dir "$env:RUNNER_TEMP/teste"
  if ($LASTEXITCODE) { throw 'nao compilou' }
  Pop-Location
  Copy-Item "$env:RUNNER_TEMP/teste/release/tsuzuku.exe" "$($x[1])/Tsuzuku.exe"
}
Copy-Item "$pasta/Tsuzuku.exe" teste-atualiza.exe   # o teste do instalador usa este
$sha = (Get-FileHash "$serv/Tsuzuku.exe" -Algorithm SHA256).Hash
@{versao = '99.0.0'; titulo = 'Teste'; itens = @(); windows = @{url = 'http://127.0.0.1:9922/Tsuzuku.exe'; sha256 = $sha } } | ConvertTo-Json -Depth 5 | Set-Content "$serv/versao.json" -Encoding utf8NoBOM
$http = Start-Process python -ArgumentList '-m', 'http.server', '9922', '--bind', '127.0.0.1', '--directory', $serv -PassThru
for ($i = 0; $i -lt 30; $i++) { try { Invoke-RestMethod 'http://127.0.0.1:9922/versao.json' -TimeoutSec 2 | Out-Null; break } catch { Start-Sleep 1 } }
function Espera($texto, $teste) { for ($i = 0; $i -lt 60; $i++) { try { if (& $teste) { Write-Host "ok: $texto"; return } } catch {}; Start-Sleep 1 }; throw "Falhou: $texto" }
try {
  Start-Process "$pasta/Tsuzuku.exe"   # a versao de teste instala sozinha quando ve a nova
  Espera 'trocou o arquivo' { (Get-FileHash "$pasta/Tsuzuku.exe").Hash -eq $sha }
  Espera 'reabriu na versao nova' { (Get-Content $aviso -Raw | ConvertFrom-Json).app -eq '99.0.0' }
  Espera 'apagou a versao antiga' { -not (Test-Path "$pasta/Tsuzuku.antigo.exe") }
  if (@(Get-Process Tsuzuku).Count -ne 1) { throw 'Devia ter so um aberto' }
  # so na bandeja: troca sozinho e continua sem abrir janela
  Get-Process Tsuzuku | Stop-Process -Force; Start-Sleep 2; Copy-Item teste-atualiza.exe "$pasta/Tsuzuku.exe" -Force; Remove-Item $aviso
  Start-Process "$pasta/Tsuzuku.exe" -ArgumentList '--bandeja'
  Espera 'trocou sozinho na bandeja' { (Get-FileHash "$pasta/Tsuzuku.exe").Hash -eq $sha }
  Espera 'voltou para a bandeja' { $x = @(Get-Process Tsuzuku); $x.Count -eq 1 -and $x[0].StartTime -gt (Get-Item "$pasta/Tsuzuku.exe").LastWriteTime }
  # a pagina escreve este arquivo quando a janela abre (o Tauri tem uma janela interna que nunca aparece, entao contar janelas nao serve)
  Start-Sleep 12; if (Test-Path $aviso) { throw 'Abriu a janela sem ninguem pedir' }; Write-Host 'ok: sem abrir janela'
} finally {
  Get-Process Tsuzuku -ErrorAction SilentlyContinue | Stop-Process -Force
  $http | Stop-Process -Force
}
