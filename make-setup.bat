@echo off
rem Makes Interust-Setup.exe, the file other people install Interust with.
setlocal
cd /d "%~dp0"
title Making Interust-Setup.exe
rem "make-setup.bat ci" asks nothing and waits for nobody

set "NSIS=%ProgramFiles(x86)%\NSIS\makensis.exe"
if not exist "%NSIS%" set "NSIS=%ProgramFiles%\NSIS\makensis.exe"
if exist "%NSIS%" goto build
if /i "%~1"=="ci" exit /b 1
echo This needs NSIS, a free program that makes setup files (about 2 MB).
choice /c YN /m "Install it now"
if errorlevel 2 goto nonsis
winget install --id NSIS.NSIS -e
set "NSIS=%ProgramFiles(x86)%\NSIS\makensis.exe"
if not exist "%NSIS%" goto nonsis

:build
echo.
echo 1 of 3: building Interust. The first time takes several minutes...
rem the Microsoft C library goes inside the program, so people do not need VCRUNTIME140.dll
set "RUSTFLAGS=-C target-feature=+crt-static"
call cargo build --release --locked --target-dir target\setup
if errorlevel 1 goto failed
set "RUSTFLAGS="

echo.
echo 2 of 3: collecting the files...
if not exist installer\files mkdir installer\files
del /q installer\files\* 2>nul
copy /y target\setup\release\interust.exe installer\files\ >nul
if errorlevel 1 goto failed
if exist target\setup\release\WebView2Loader.dll copy /y target\setup\release\WebView2Loader.dll installer\files\ >nul
copy /y LICENSE installer\files\LICENSE.txt >nul
"%SystemRoot%\System32\tar.exe" -a -c -f "%TEMP%\interust-source.zip" --exclude=installer/files Cargo.toml Cargo.lock build.rs make-setup.bat check-graphics.bat check-graphics.ps1 publish.bat publish.ps1 update-page.bat README.md HANDOFF.md WHATSNEW.txt LICENSE .github .gitignore .gitattributes src assets vendor installer
if errorlevel 1 goto failed
move /y "%TEMP%\interust-source.zip" installer\files\interust-source.zip >nul
if errorlevel 1 goto failed

echo.
echo 3 of 3: making the setup file...
set "V="
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version" Cargo.toml') do if not defined V set "V=%%~v"
"%NSIS%" -V2 -DVERSION=%V% installer\interust.nsi
if errorlevel 1 goto failed
move /y installer\Interust-Setup.exe Interust-Setup.exe >nul
if errorlevel 1 goto failed

echo.
echo Done: Interust-Setup.exe, version %V%, is in this folder.
findstr /m /c:"VCRUNTIME140" target\setup\release\interust.exe >nul && echo Note: this build still needs VCRUNTIME140.dll. Tell Claude.
if /i "%~1"=="ci" exit /b 0
if exist "%SystemRoot%\explorer.exe" start "" explorer /select,"%~dp0Interust-Setup.exe"
pause
exit /b 0

:nonsis
echo.
echo NSIS is not installed. You can get it from https://nsis.sourceforge.io/Download
echo Then open this file again.
pause
exit /b 1

:failed
if /i "%~1"=="ci" exit /b 1
echo.
echo It did not work. Take a screenshot of this window and send it to Claude.
pause
exit /b 1
