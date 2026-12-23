@echo off
setlocal
cd /d "%~dp0"
if not exist "native\target\release\talking.exe" (
  call "native\build.cmd"
  if errorlevel 1 (
    pause
    exit /b 1
  )
)
start "" /D "%~dp0." "%~dp0native\target\release\talking.exe"
