@echo off
setlocal
rem ============================================================
rem  Quick RAM/CPU check for a running Calendar Callofdragons (calendar-callofdragons.exe + its WebView2 processes).
rem    MEASURE_RAM_CPU.bat          30 seconds, 1 sample per second
rem    MEASURE_RAM_CPU.bat 120 2    120 seconds, 1 sample every 2 seconds
rem  Results are also saved as CSV in scripts\measure-results.
rem ============================================================
cd /d "%~dp0"
set "SECS=%~1"
set "STEP=%~2"
if "%SECS%"=="" set "SECS=30"
if "%STEP%"=="" set "STEP=1"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\measure.ps1" -Seconds %SECS% -Interval %STEP%
echo.
pause
