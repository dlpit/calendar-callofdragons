@echo off
rem Calendar Callofdragons cloud: deploy Worker 0.5.0 on D1 moc-sync, rotate to a new ADMIN_SECRET (old SYNC_SECRET stops working),
rem hand the new Admin code to this PC only. Log in deploy-log.txt, current step in deploy-status.txt.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy.ps1" -Mode cloud
if errorlevel 1 pause
