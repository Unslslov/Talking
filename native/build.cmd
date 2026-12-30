@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
call npm.cmd ci || exit /b 1
call npm.cmd run build || exit /b 1
cargo build --locked --release || exit /b 1
if /I "%~1"=="installer" (
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File installer\build.ps1 || exit /b 1
  echo Built native\target\release\Talking-Setup.exe
)
echo Built native\target\release\talking.exe and talking-bridge.exe
