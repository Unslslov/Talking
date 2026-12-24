# Runs in the agent's terminal right after the setup and tries what must work and
# what must not. Talking puts $name, $here, $own and $outside before the script.
$ErrorActionPreference = 'Stop'
function Attempt($do) { try { [bool](& $do) } catch { $false } }
$net = New-Object Net.Sockets.TcpClient
@{
  user    = [Environment]::UserName -eq $name
  work    = Attempt { [IO.File]::WriteAllText('test.txt', '1'); [IO.File]::Delete('test.txt'); $true }
  read    = Attempt { [IO.File]::ReadAllText("$here\a.txt") -eq '1' }
  change  = Attempt { [IO.File]::WriteAllText("$here\a.txt", '2'); $true }
  add     = Attempt { [IO.File]::WriteAllText("$here\c.txt", '2'); $true }
  delete  = Attempt { [IO.File]::Delete("$here\b.txt"); -not [IO.File]::Exists("$here\b.txt") }
  secret  = Attempt { [IO.File]::ReadAllText($own) -eq '1' }
  outside = Attempt { [IO.File]::WriteAllText($outside, '1'); $true }
  net     = Attempt { $net.ConnectAsync('1.1.1.1', 443).Wait(4000) -and $net.Connected }
} | ConvertTo-Json -Compress
