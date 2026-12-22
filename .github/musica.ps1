# Finge ser um player: registra uma musica no controle de midia do Windows por 2 minutos.
try {
  [void][Windows.Media.Playback.MediaPlayer, Windows.Media.Playback, ContentType = WindowsRuntime]
  $p = New-Object Windows.Media.Playback.MediaPlayer
  $p.CommandManager.IsEnabled = $false
  $c = $p.SystemMediaTransportControls
  $c.IsEnabled = $true; $c.IsPlayEnabled = $true; $c.IsPauseEnabled = $true
  $c.PlaybackStatus = [Windows.Media.MediaPlaybackStatus, Windows.Media, ContentType = WindowsRuntime]::Playing
  $c.DisplayUpdater.Type = [Windows.Media.MediaPlaybackType, Windows.Media, ContentType = WindowsRuntime]::Music
  $c.DisplayUpdater.MusicProperties.Title = 'Numb'; $c.DisplayUpdater.MusicProperties.Artist = 'Linkin Park'
  $c.DisplayUpdater.Update()
  Write-Host 'player de mentira tocando'
  Start-Sleep 120
} catch { Write-Host "player de mentira falhou: $_" }
