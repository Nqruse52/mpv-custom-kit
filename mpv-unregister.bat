@echo off
setlocal

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo Requesting administrator privileges...
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)

"%~dp0/mpv" --unregister
if %errorlevel% neq 0 (
    echo Deregistration failed. Make sure mpv is in the same folder as this script.
    pause
    exit /b %errorlevel%
)

echo Deregistration completed successfully.
pause
endlocal
