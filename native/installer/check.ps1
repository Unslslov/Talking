# Run after build.ps1 -Probe. No Start shortcut, ARP registration or elevation.
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot\.."
$dir=Join-Path ([IO.Path]::GetTempPath()) ("Talking-Setup-Test-"+[guid]::NewGuid().ToString())
if(Test-Path $dir){throw 'Expected unused directory'}
$setup=Start-Process -FilePath 'target\release\Talking-Probe.exe' -ArgumentList "/S /D=$dir" -PassThru -Wait -WindowStyle Hidden
if($setup.ExitCode -ne 0){throw 'Probe failed'}
$expected=@('Uninstall.exe','talking.exe','talking-bridge.exe','native\Cargo.toml','runner.sh','chrome_extension\manifest.json','chrome_extension\icons\128.png','account.yml','VBCABLE_Driver_Pack46.zip')
foreach($file in $expected){
    if(!(Test-Path -LiteralPath (Join-Path $dir $file))){throw "Missing $file"}
}
foreach($file in 'talking.exe','talking-bridge.exe','VBCABLE_Driver_Pack46.zip'){
    if((Get-FileHash "$dir\$file").Hash -ne (Get-FileHash "target\release\$file").Hash){throw "Changed $file"}
}
Write-Output "Installed in $dir. Executables and original ZIP match."
Set-Content -LiteralPath "$dir\keep.txt" -Value 'test'
$remove=Start-Process -FilePath "$dir\Uninstall.exe" -ArgumentList "/S _?=$dir" -PassThru -Wait -WindowStyle Hidden
if($remove.ExitCode -ne 0){throw 'Probe uninstall failed'}
if((Get-Content -LiteralPath "$dir\keep.txt") -ne 'test'){throw 'Unrelated file changed'}
$remaining=Get-ChildItem -LiteralPath $dir -Force|Where-Object Name -NotIn 'keep.txt','Uninstall.exe'
if($remaining){throw "Unexpected files: $remaining"}
if ((Split-Path $dir -Parent) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and (Split-Path $dir -Leaf) -match '^Talking-Setup-Test-[0-9a-f-]{36}$') {
    Remove-Item -LiteralPath "$dir\keep.txt"
    if(Test-Path -LiteralPath "$dir\Uninstall.exe"){Remove-Item -LiteralPath "$dir\Uninstall.exe"}
    [IO.Directory]::Delete($dir)
}
Write-Output 'Uninstall preserved unrelated files.'
