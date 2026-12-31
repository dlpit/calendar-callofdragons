@echo off
rem Calendar Callofdragons cloud: webhook URL from clipboard, webhook name + avatar, test embed. Log in deploy-log.txt, current step in deploy-status.txt.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy.ps1" -Mode discord
if errorlevel 1 pause
