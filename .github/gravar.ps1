$ErrorActionPreference = 'Continue'
pip install -q av numpy pillow 2>&1 | Select-Object -Last 1
Get-CimInstance Win32_SoundDevice | Select-Object -ExpandProperty Name
Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name
$p = 'prova/target/release'
& "$p/prova.exe" aac som.aac
python -c "import av,numpy as np;x=np.concatenate([f.to_ndarray().mean(0) for f in av.open('som.aac').decode(audio=0)]);print('tom comeca em',int(np.argmax(np.abs(x)>.1)),'esperado 48000 + o que o codificador poe')"
Copy-Item $p/prova.exe "$p/League of Legends.exe"
$j = Start-Process "$p/League of Legends.exe" -ArgumentList 'jogo', '200' -PassThru
$env:TG_AUTOTESTE = '1'
$log = "$([IO.Path]::GetTempPath())"
Push-Location prova/nvfalso; gcc -shared -O1 -o ../../nvfalso.dll nvfalso.c; Pop-Location; Get-Item nvfalso.dll
function Roda($nome, $seg, $modo) {
  "== $nome"
  & "$p/prova.exe" grava 'League of Legends.exe' $seg "clipe-$nome.mp4" $modo
  if (Test-Path "clipe-$nome.mp4") { python prova/ve.py "clipe-$nome.mp4" }
  Get-Content "$log/nvfalso.log" -ErrorAction SilentlyContinue; Remove-Item "$log/nvfalso.log" -ErrorAction SilentlyContinue
}
$env:TG_NVENC = (Resolve-Path nvfalso.dll).Path
"microfones: $(& "$p/prova.exe" mics)"
foreach ($x in @('Discord', 'pai', '700'), @('TeamSpeak', 'tom', '1100'), @('musica', 'tom', '1900')) { Copy-Item $p/prova.exe "$p/$($x[0]).exe"; Start-Process "$p/$($x[0]).exe" -ArgumentList $x[1], $x[2], '200' -WindowStyle Hidden }
$ruim = 0
function Som($nome, $quer) { Roda $nome 14 'direto'; python prova/ouve.py "clipe-$nome.mp4" @quer; if ($LASTEXITCODE) { $script:ruim++ } }
Som 'tudo' @('Tudo=700,1100,1900,1318', 'Jogo=1318', 'Discord=700', 'TeamSpeak=1100', 'PC=1900')
$env:TG_SEM_SEPARAR = '1'; $env:TG_MIC = 'desligado'
Som 'sem-separar' @('Tudo=700,1100,1900,1318', 'Jogo=1318', '-Discord', '-TeamSpeak', '-PC')
Remove-Item Env:TG_SEM_SEPARAR, Env:TG_MIC; $env:TG_PC = '0'; $env:TG_SEM_MIC = '1'
Som 'so-jogo' @('Tudo=700,1100,1318', 'Discord=700', 'TeamSpeak=1100', '-PC')
Remove-Item Env:TG_PC, Env:TG_SEM_MIC
Get-Process Discord, TeamSpeak, musica -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item Env:TG_NVENC
Roda 'processador' 10 'direto'
Stop-Process -Id $j.Id -ErrorAction SilentlyContinue
if ($ruim) { throw "Som errado em $ruim provas" }
