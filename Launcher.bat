@echo off
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -STA -File "%~dp0launcher.ps1" -HideConsole
if not "%errorlevel%"=="0" (
    echo The launcher failed. Copy the first error shown above.
    pause
)
