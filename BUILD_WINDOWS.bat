@echo off
setlocal
rem ============================================================
rem  Build the Calendar Callofdragons installer (NSIS setup .exe) on Windows.
rem    BUILD_WINDOWS.bat                     build with the default icon
rem    BUILD_WINDOWS.bat "C:\path\image.png"  use an image as app + tray icon, then build
rem    BUILD_WINDOWS.bat pick-icon           pick an image from
rem                                          %USERPROFILE%\Pictures
rem    BUILD_WINDOWS.bat reset-icon          restore the default icon, then build
rem  Needs: Node.js 20.19+, Rust (stable-msvc) 1.97+, VS Build Tools (C++).
rem  The script checks them and prints the winget command if one is missing.
rem ============================================================
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\build-windows.ps1" %*
set "ERR=%ERRORLEVEL%"
echo.
if not "%ERR%"=="0" echo Build stopped with code %ERR%. Read the message above.
pause
exit /b %ERR%
