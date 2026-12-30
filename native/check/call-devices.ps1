# Read only. No recording, speech, device changes or network calls.
$ErrorActionPreference = 'Stop'
$root = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio'
$voice = New-Object -ComObject SAPI.SpVoice
try {
    $outputs = @($voice.GetAudioOutputs() | ForEach-Object { $_.GetDescription() } |
        Where-Object { $_ -match 'cable|voicemeeter' })
} finally {
    [void][Runtime.InteropServices.Marshal]::ReleaseComObject($voice)
}
$endpoints = foreach ($direction in 'Render', 'Capture') {
    foreach ($device in Get-ChildItem -LiteralPath (Join-Path $root $direction)) {
        if ((Get-ItemProperty -LiteralPath $device.PSPath).DeviceState -ne 1) { continue }
        $properties = Get-ItemProperty -LiteralPath (Join-Path $device.PSPath 'Properties')
        $name = $properties.'{a45c254e-df1c-4efd-8020-67d146a850e0},2'
        if ($name -match 'cable|voicemeeter') {
            [PSCustomObject]@{ Direction = $direction; Name = $name }
        }
    }
}
[PSCustomObject]@{
    TalkingOutputs = $outputs
    Playback = @($endpoints | Where-Object Direction -eq Render | ForEach-Object Name)
    Microphones = @($endpoints | Where-Object Direction -eq Capture | ForEach-Object Name)
    RemoteHearing = 'requires confirmation from a consenting participant'
} | ConvertTo-Json
