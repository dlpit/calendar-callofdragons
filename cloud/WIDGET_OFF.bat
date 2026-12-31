@echo off
rem Calendar Callofdragons cloud: turn off the phone widget feed right away.
rem The Admin code is read from the DPAPI file in memory only; it is never printed. Result: widget-result.txt
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy.ps1" -Mode widget-off
if errorlevel 1 pause
