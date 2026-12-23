# Um Discord de mentira: aceita uma conexao no canal local, responde e escreve o que recebeu.
param($saida)
$s = New-Object IO.Pipes.NamedPipeServerStream('tsdisc-0', 'InOut', 1, 'Byte', 'None', 65536, 65536)
'pronto' | Set-Content $saida
$s.WaitForConnection(); $r = New-Object IO.BinaryReader $s
function Le { $op = $r.ReadInt32(); $n = $r.ReadInt32(); $t = [Text.Encoding]::UTF8.GetString($r.ReadBytes($n)); Add-Content $saida "$op $t" -Encoding utf8; $t | ConvertFrom-Json }
function Manda($o) { $b = [Text.Encoding]::UTF8.GetBytes(($o | ConvertTo-Json -Compress)); $q = [BitConverter]::GetBytes([int]1) + [BitConverter]::GetBytes([int]$b.Length) + $b; $s.Write($q, 0, $q.Length); $s.Flush() }
Le | Out-Null; Manda @{cmd = 'DISPATCH'; evt = 'READY'}
try { while ($true) { $v = Le; Manda @{cmd = 'SET_ACTIVITY'; nonce = $v.nonce} } } catch { }
