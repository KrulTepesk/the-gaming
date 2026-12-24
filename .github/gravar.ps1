$ErrorActionPreference = 'Continue'
pip install -q av numpy pillow 2>&1 | Select-Object -Last 1
Get-CimInstance Win32_SoundDevice | Select-Object -ExpandProperty Name
Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name
$p = 'prova/target/release'
Copy-Item $p/prova.exe "$p/League of Legends.exe"
$j = Start-Process "$p/League of Legends.exe" -ArgumentList 'jogo', '75' -PassThru
foreach ($m in 'normal', 'cpu') {
  "== $m"
  & "$p/prova.exe" grava 'League of Legends.exe' 12 "clipe-$m.mp4" $m
  if (Test-Path "clipe-$m.mp4") { python prova/ve.py "clipe-$m.mp4" }
}
Stop-Process -Id $j.Id -ErrorAction SilentlyContinue
