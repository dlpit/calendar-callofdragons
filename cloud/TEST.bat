@echo off
rem Calendar Callofdragons cloud: live role test. Creates the view-only code "Chia se thu nghiem", checks it, then revokes it.
rem Results in test-result.txt (no secrets). Current step in deploy-status.txt.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy.ps1" -Mode test
if errorlevel 1 pause
