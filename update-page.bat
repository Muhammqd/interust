@echo off
rem Changes only the text and the pictures of the GitHub page (README.md and .github\images).
title Interust GitHub page
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0publish.ps1" -Page
echo.
pause
