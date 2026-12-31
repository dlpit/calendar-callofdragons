@echo off
rem Install missing tools (Rust MSVC, VS Build Tools C++, Windows SDK), run all tests and build the
rem Calendar Callofdragons NSIS installer.
rem Log: build-log.txt, current step: build-status.txt (both in this folder).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup-and-build.ps1"
exit /b %ERRORLEVEL%
