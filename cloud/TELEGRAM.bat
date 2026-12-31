@echo off
rem Calendar Callofdragons cloud: bot token from clipboard, chat id, bot name + photo, test message. Log in deploy-log.txt, current step in deploy-status.txt.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy.ps1" -Mode telegram
if errorlevel 1 pause
