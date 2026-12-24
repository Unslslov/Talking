# Prepares the agent's terminal. Runs once with the consent of an administrator.
# Talking puts these lines before the script:
#   $remove, $secret (a file with the new password), $bridge, $owner (a SID)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$name = 'TalkingAgent'
$note = 'Runs commands of the Talking agent'
$rule = 'Talking-Agent-Offline'
$base = Join-Path $env:ProgramData 'Talking'
$list = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\SpecialAccounts\UserList'
function Access {
  & "$env:SystemRoot\System32\icacls.exe" @args /Q | Out-Null
  if ($LASTEXITCODE) { throw "icacls $($args[0]): $LASTEXITCODE" }
}
try {
  $user = Get-LocalUser -Name $name -ErrorAction SilentlyContinue
  if ($user -and $user.Description -ne $note) { throw "The user $name is not from Talking" }
  if ($remove) {
    Get-NetFirewallRule -Name $rule -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    if ($user) {
      Get-CimInstance Win32_UserProfile -Filter "SID='$($user.SID.Value)'" | Remove-CimInstance
      Remove-LocalUser -Name $name
    }
    if (Test-Path $list) { Remove-ItemProperty $list -Name $name -ErrorAction SilentlyContinue }
    if (Test-Path $base) { Remove-Item $base -Recurse -Force }
    exit 0
  }
  $password = ConvertTo-SecureString ([IO.File]::ReadAllText($secret)) -AsPlainText -Force
  if ($user) {
    Set-LocalUser -Name $name -Password $password -PasswordNeverExpires $true
    Enable-LocalUser -Name $name
  } else {
    New-LocalUser -Name $name -Description $note -Password $password `
      -PasswordNeverExpires -AccountNeverExpires -UserMayNotChangePassword | Out-Null
  }
  $sid = (Get-LocalUser -Name $name).SID.Value
  # An ordinary user: without this group it could not start anything.
  try { Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $name }
  catch { if ($_.FullyQualifiedErrorId -notlike 'MemberExists*') { throw } }
  # Not shown on the sign-in screen.
  if (-not (Test-Path $list)) { New-Item $list -Force | Out-Null }
  New-ItemProperty $list -Name $name -Value 0 -PropertyType DWord -Force | Out-Null
  # No network for this user, whatever program it starts.
  Get-NetFirewallRule -Name $rule -ErrorAction SilentlyContinue | Remove-NetFirewallRule
  New-NetFirewallRule -Name $rule -DisplayName 'Talking: the terminal of the agent is offline' `
    -Direction Outbound -Action Block -Profile Any -LocalUser "D:(A;;CC;;;$sid)" | Out-Null
  # Its program can be changed by administrators only, its own folder by itself.
  $run = Join-Path $base 'run'
  $work = Join-Path $base 'work'
  foreach ($folder in $base, $run, $work) { New-Item -ItemType Directory -Force $folder | Out-Null }
  Access $base /setowner '*S-1-5-32-544' /T
  Access $base /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-545:(OI)(CI)RX'
  Access $work /grant:r "*${sid}:(OI)(CI)M" "*${owner}:(OI)(CI)M"
  Copy-Item $bridge (Join-Path $run 'talking-bridge.exe') -Force
  exit 0
} catch {
  if ($secret) { [IO.File]::WriteAllText("$secret.log", "$_") }
  exit 1
}
