# Monta lojas de mentira num Windows de verdade e confere se o app acha os jogos.
$ErrorActionPreference = 'Stop'
$e = "$env:ProgramData\Epic\EpicGamesLauncher\Data\Manifests"; New-Item -ItemType Directory -Force $e | Out-Null
@{DisplayName = 'Fortnite'; AppName = 'Fortnite'; CatalogNamespace = 'fn'; CatalogItemId = '4fe75bbc5a674f4f9b356b5c90567da5'; LaunchExecutable = 'FortniteGame/Binaries/Win64/FortniteLauncher.exe'; AppCategories = @('public', 'games', 'applications'); MainGameAppName = 'Fortnite' } | ConvertTo-Json | Set-Content "$e\teste.item" -Encoding utf8NoBOM
$b = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Diablo IV'; New-Item $b -Force | Out-Null
Set-ItemProperty $b DisplayName 'Diablo IV'
Set-ItemProperty $b UninstallString '"C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=ptBR --uid=fenris --displayname="Diablo IV"'
$s = Join-Path $env:RUNNER_TEMP 'Steam'; New-Item -ItemType Directory -Force "$s\steamapps" | Out-Null
"`"AppState`"`n{`n`t`"appid`"`t`t`"3393110`"`n`t`"name`"`t`t`"AION 2`"`n}" | Set-Content "$s\steamapps\appmanifest_3393110.acf"
New-Item 'HKCU:\Software\Valve\Steam' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Valve\Steam' SteamPath ($s -replace '\\', '/')
New-ItemProperty 'HKCU:\Software\Valve\Steam' RunningAppID -Value 3393110 -PropertyType DWord -Force | Out-Null
Push-Location src-tauri
cargo test --locked --release -- --ignored lojas_no_windows --nocapture
$ok = $LASTEXITCODE; Pop-Location
Remove-Item 'HKCU:\Software\Valve', $b, "$e\teste.item" -Recurse -Force
if ($ok) { throw 'Nao achou os jogos' }
