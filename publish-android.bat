@echo off
rem Lets GitHub build the Android app. The Windows version stays as it is, and nobody gets an update from this.
title Interust for Android
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0publish.ps1" -Android
echo.
pause
