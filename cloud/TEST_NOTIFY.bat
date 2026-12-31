@echo off
rem Calendar Callofdragons cloud: send a test message to Telegram and a test Embed to Discord (Admin code).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy.ps1" -Mode notify
if errorlevel 1 pause
