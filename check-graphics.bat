@echo off
rem Collects what Windows knows about graphics problems. It only reads and changes nothing.
title Checking graphics
echo Looking for graphics errors. This can take a minute...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0check-graphics.ps1"
if errorlevel 1 pause
