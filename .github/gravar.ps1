$ErrorActionPreference = 'Continue'
pip install -q av numpy pillow 2>&1 | Select-Object -Last 1
Get-CimInstance Win32_SoundDevice | Select-Object -ExpandProperty Name
Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name
$p = 'prova/target/release'
& "$p/prova.exe" aac som.aac
python -c "import av,numpy as np;x=np.concatenate([f.to_ndarray().mean(0) for f in av.open('som.aac').decode(audio=0)]);print('tom comeca em',int(np.argmax(np.abs(x)>.1)),'esperado 48000 + o que o codificador poe')"
Copy-Item $p/prova.exe "$p/League of Legends.exe"
$j = Start-Process "$p/League of Legends.exe" -ArgumentList 'jogo', '120' -PassThru
$env:TG_AUTOTESTE = '1'
$log = "$([IO.Path]::GetTempPath())"
Push-Location prova/nvfalso; gcc -shared -O1 -o ../../nvfalso.dll nvfalso.c; Pop-Location; Get-Item nvfalso.dll
function Roda($nome, $seg, $modo) {
  "== $nome"
  & "$p/prova.exe" grava 'League of Legends.exe' $seg "clipe-$nome.mp4" $modo
  if (Test-Path "clipe-$nome.mp4") { python prova/ve.py "clipe-$nome.mp4" }
  Get-Content "$log/nvfalso.log" -ErrorAction SilentlyContinue; Remove-Item "$log/nvfalso.log" -ErrorAction SilentlyContinue
}
Roda 'processador' 10 'direto'
$env:TG_BUF = '2'
Roda 'dois' 10 'direto'
$env:TG_NVENC = (Resolve-Path nvfalso.dll).Path
Roda 'nvidia' 30 'freio'
Set-Content "$log/nv-lento" 'x'; Roda 'lento' 12 'freio'; Remove-Item "$log/nv-lento"
Stop-Process -Id $j.Id -ErrorAction SilentlyContinue
