@echo off
title Avello Browser Setup
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -WindowStyle Hidden -File "%~dp0AvelloSetup.ps1"
endlocal
