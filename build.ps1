<#
.SYNOPSIS
    Builds Aether GUI for Windows without Visual Studio.

.DESCRIPTION
    Uses the Rust GNU toolchain (x86_64-pc-windows-gnu) and MinGW-w64 to
    compile the Tauri application. No Visual Studio or Build Tools required.

    Prerequisites (installed automatically if missing):
    - Rust (via rustup)
    - MinGW-w64 (via MSYS2 or standalone)

.PARAMETER Release
    Build in release mode (default: true for tauri build, false for tauri dev).

.PARAMETER Dev
    Run in development mode instead of building a release binary.

.PARAMETER Clean
    Remove build artifacts before building.

.EXAMPLE
    .\build.ps1              # Release build
    .\build.ps1 -Dev         # Development mode
    .\build.ps1 -Clean       # Clean + release build
#>

param(
    [switch]$Dev,
    [switch]$Clean,
    [switch]$SkipFrontend
)

$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$SrcTauri = Join-Path $RootDir "src-tauri"

# ── Helpers ──────────────────────────────────────────────────────────────────

function Write-Step($msg) { Write-Host "`n>> $msg" -ForegroundColor Cyan }
function Write-Ok($msg)   { Write-Host "   OK: $msg" -ForegroundColor Green }
function Write-Warn($msg) { Write-Host "   WARN: $msg" -ForegroundColor Yellow }
function Write-Fail($msg) { Write-Host "   FAIL: $msg" -ForegroundColor Red; exit 1 }

function Test-Command($cmd) {
    $null -ne (Get-Command $cmd -ErrorAction SilentlyContinue)
}

# ── 1. Check / Install Rust ──────────────────────────────────────────────────

Write-Step "Checking Rust installation"

if (-not (Test-Command "rustup")) {
    Write-Warn "rustup not found. Installing Rust..."
    Invoke-RestMethod -Uri "https://win.rustup.rs/x86_64" -OutFile "$env:TEMP\rustup-init.exe"
    & "$env:TEMP\rustup-init.exe" -y --default-toolchain stable
    if ($LASTEXITCODE -ne 0) { Write-Fail "Rust installation failed." }
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

# Install GNU toolchain if not present
$gnuTarget = "x86_64-pc-windows-gnu"
$installed = rustup target list --installed 2>$null
if ($installed -notcontains $gnuTarget) {
    Write-Step "Installing GNU toolchain ($gnuTarget)"
    rustup target add $gnuTarget
    if ($LASTEXITCODE -ne 0) { Write-Fail "Failed to add GNU target." }
}

# Install the MinGW component for the GNU toolchain
$gnuComponents = rustup component list --installed --toolchain stable 2>$null
if ($gnuComponents -notmatch "llvm-tools") {
    Write-Step "Installing llvm-tools component"
    rustup component add llvm-tools 2>$null
}

Write-Ok "Rust stable + GNU toolchain ready"

# ── 2. Check / Install MinGW-w64 ────────────────────────────────────────────

Write-Step "Checking MinGW-w64 (C compiler for GNU toolchain)"

$mingwFound = $false

# Check if x86_64-w64-mingw32-gcc is on PATH
if (Test-Command "x86_64-w64-mingw32-gcc") {
    $mingwFound = $true
    Write-Ok "MinGW-w64 found on PATH"
}

# Check common MSYS2 location
if (-not $mingwFound) {
    $msys2gcc = "C:\msys64\mingw64\bin\x86_64-w64-mingw32-gcc.exe"
    if (Test-Path $msys2gcc) {
        $env:PATH = "C:\msys64\mingw64\bin;$env:PATH"
        $mingwFound = $true
        Write-Ok "MinGW-w64 found at MSYS2"
    }
}

# Check Git for Windows bundled MinGW
if (-not $mingwFound) {
    $gitMingw = Get-ChildItem "C:\Program Files\Git\mingw64\bin\x86_64-w64-mingw32-gcc.exe" -ErrorAction SilentlyContinue
    if ($gitMingw) {
        $env:PATH = "C:\Program Files\Git\mingw64\bin;$env:PATH"
        $mingwFound = $true
        Write-Ok "MinGW-w64 found via Git for Windows"
    }
}

# Auto-install via winget if still missing
if (-not $mingwFound) {
    Write-Warn "MinGW-w64 not found. Attempting install via winget..."
    if (Test-Command "winget") {
        winget install -e --id MSYS2.MSYS2 --accept-package-agreements --accept-source-agreements 2>$null
        if (Test-Path "C:\msys64\mingw64\bin\x86_64-w64-mingw32-gcc.exe") {
            $env:PATH = "C:\msys64\mingw64\bin;$env:PATH"
            $mingwFound = $true
            Write-Ok "MinGW-w64 installed via MSYS2"
        }
    }
}

if (-not $mingwFound) {
    Write-Host ""
    Write-Host "MinGW-w64 is required but not found." -ForegroundColor Red
    Write-Host ""
    Write-Host "Install options:" -ForegroundColor Yellow
    Write-Host "  1. MSYS2 (recommended): https://www.msys2.org/" -ForegroundColor White
    Write-Host "     Then run: pacman -S mingw-w64-x86_64-gcc" -ForegroundColor White
    Write-Host ""
    Write-Host "  2. Git for Windows: https://git-scm.com/download/win" -ForegroundColor White
    Write-Host "     (includes MinGW-w64 in mingw64/bin)" -ForegroundColor White
    Write-Host ""
    exit 1
}

# ── 3. Clean (optional) ─────────────────────────────────────────────────────

if ($Clean) {
    Write-Step "Cleaning build artifacts"
    Push-Location $SrcTauri
    cargo clean 2>$null
    Pop-Location
    Write-Ok "Cleaned"
}

# ── 4. Install npm dependencies ─────────────────────────────────────────────

Write-Step "Installing npm dependencies"
Push-Location $RootDir
npm install --silent
if ($LASTEXITCODE -ne 0) { Write-Fail "npm install failed." }
Pop-Location
Write-Ok "npm dependencies ready"

# ── 5. Build ─────────────────────────────────────────────────────────────────

Push-Location $RootDir

if ($Dev) {
    Write-Step "Starting Tauri dev mode"
    npx tauri dev
} else {
    Write-Step "Building Tauri release binary"
    npx tauri build
    if ($LASTEXITCODE -eq 0) {
        Write-Ok "Build complete!"
        Write-Host ""
        Write-Host "Output locations:" -ForegroundColor Cyan
        Write-Host "  Installer:  src-tauri\target\release\bundle\msi\" -ForegroundColor White
        Write-Host "  Executable: src-tauri\target\release\aether-gui.exe" -ForegroundColor White
    } else {
        Write-Fail "Build failed."
    }
}

Pop-Location
