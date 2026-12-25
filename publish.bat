@echo off
rem Puts this version of Interust on GitHub, where people download it and Interust finds its updates.
title Publishing Interust
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0publish.ps1"
echo.
pause
