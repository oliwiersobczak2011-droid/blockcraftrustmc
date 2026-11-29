@echo off
cd /d "%~dp0"
cargo build --release
if errorlevel 1 (
    echo Build failed. Copy the first error shown above.
    pause
    exit /b 1
)
if not exist dist mkdir dist
copy /y target\release\blockcraft.exe dist\ >nul
if errorlevel 1 (
    echo Could not copy the exe. Close the game and try again.
    pause
    exit /b 1
)
rem Copy textures that are missing. Files you changed in dist are never replaced.
robocopy data\textures dist\data\textures /e /xc /xn /xo >nul
if errorlevel 8 (
    echo Could not copy the textures.
    pause
    exit /b 1
)
rem The same for sounds. An .ogg of your own is used instead of the .wav.
robocopy data\sounds dist\data\sounds /e /xc /xn /xo >nul
if errorlevel 8 (
    echo Could not copy the sounds.
    pause
    exit /b 1
)
copy /y Launcher.bat dist\ >nul
copy /y launcher.ps1 dist\ >nul
rem This exe was built here, so forget which downloaded build was installed.
if exist dist\version.txt del dist\version.txt
echo Done. Your game is in the dist folder: blockcraft.exe and data
pause
