# Run after build.cmd. Pin both the compiler and original vendor archive.
param([switch]$Probe)
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot\.."
$work=Join-Path $PWD 'target\installer'
New-Item -ItemType Directory -Force $work | Out-Null
function Get-PinnedPackage($Name,$Url,$Sha256) {
    $path=Join-Path $work $Name
    if (!(Test-Path -LiteralPath $path)) { Invoke-WebRequest -UseBasicParsing $Url -OutFile $path }
    if ((Get-FileHash -LiteralPath $path).Hash -ne $Sha256) {throw "Checksum mismatch: $path"}
    return $path
}
$nsis=Get-PinnedPackage 'nsis.zip' 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/nsis-3.11.zip' 'c7d27f780ddb6cffb4730138cd1591e841f4b7edb155856901cdf5f214394fa1'
$driver=Get-PinnedPackage 'VBCABLE_Driver_Pack46.zip' 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip' 'bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90'
$stage=Join-Path $work ([guid]::NewGuid().ToString())
New-Item -ItemType Directory $stage | Out-Null
try {
    Expand-Archive $nsis "$stage\compiler"
    $payload=New-Item -ItemType Directory "$stage\payload"
    Copy-Item $driver,target\release\talking.exe,target\release\talking-bridge.exe $payload
    Copy-Item "$PSScriptRoot\setup.nsi",icons\icon.ico $stage
    $assets=git -C .. ls-files -- chrome_extension desktop themes runner.sh native/acp.sh native/Cargo.toml native/sandbox.ps1 LICENSE
    if ($LASTEXITCODE -or !$assets) {throw 'Expected Git checkout'}
    $assets = @($assets) + @('chrome_extension/icons/16.png','chrome_extension/icons/32.png','chrome_extension/icons/48.png','chrome_extension/icons/128.png') | Sort-Object -Unique
    foreach($asset in $assets) {
        if ($asset -notmatch '^[a-zA-Z0-9._/-]+$' -or $asset.Contains('..')) {throw "Unexpected resource: $asset"}
        $dst=Join-Path $payload $asset
        New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
        Copy-Item -LiteralPath "..\$asset" -Destination $dst
    }
    # Never bundle a developer's locally edited account settings.
    git -C .. archive --format=zip "--output=$stage\default.zip" HEAD account.yml
    if ($LASTEXITCODE) {throw 'Missing default account template'}
    Expand-Archive "$stage\default.zip" $payload
    $items=Get-ChildItem $payload -Recurse
    $list=foreach($item in ($items | Sort-Object -Property FullName -Descending)) {
        $op=if($item.PSIsContainer){'RMDir'}else{'Delete'}
        $op+' "$INSTDIR\'+$item.FullName.Substring($payload.FullName.Length+1)+'"'
    }
    $list | Set-Content "$stage\remove.nsh" -Encoding ASCII
    $options=@('/V2','/INPUTCHARSET','UTF8')
    $file='Talking-Setup.exe'
    if($Probe){$options+='/DPROBE';$file='Talking-Probe.exe'}
    & "$stage\compiler\nsis-3.11\makensis.exe" @options "$stage\setup.nsi"
    if($LASTEXITCODE){throw 'NSIS failed'}
    Copy-Item "$stage\Talking-Setup.exe" "target\release\$file" -Force
    Copy-Item $driver 'target\release' -Force
    Get-FileHash "target\release\$file"
} finally {
    if ((Split-Path ([IO.Path]::GetFullPath($stage))) -eq $work -and (Split-Path $stage -Leaf) -match '^[a-f0-9-]{36}$') {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}
