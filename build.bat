@echo off
REM ─────────────────────────────────────────────────────────────────────────────
REM  Aether GUI — Build Script (Windows, no Visual Studio required)
REM
REM  Usage:
REM    build.bat              Release build
REM    build.bat dev          Development mode
REM    build.bat clean        Clean + release build
REM
REM  Requirements:
REM    - Rust (via rustup)    — auto-installed if missing
REM    - MinGW-w64            — auto-installed if possible, or see instructions
REM ─────────────────────────────────────────────────────────────────────────────

setlocal

set "ROOT_DIR=%~dp0"

REM Pass arguments to PowerShell script
if "%1"=="dev" (
    echo Starting development mode...
    powershell -ExecutionPolicy Bypass -File "%ROOT_DIR%build.ps1" -Dev
) else if "%1"=="clean" (
    echo Cleaning and building...
    powershell -ExecutionPolicy Bypass -File "%ROOT_DIR%build.ps1" -Clean
) else if "%1"=="clean-dev" (
    echo Cleaning and starting dev mode...
    powershell -ExecutionPolicy Bypass -File "%ROOT_DIR%build.ps1" -Clean -Dev
) else (
    echo Building release binary...
    powershell -ExecutionPolicy Bypass -File "%ROOT_DIR%build.ps1"
)

endlocal
