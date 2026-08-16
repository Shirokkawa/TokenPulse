<#
.SYNOPSIS
  One-click MSVC build helper for DeepSeek Monitor.
  Locates the Visual Studio Build Tools environment (vcvars64.bat),
  imports its variables and runs `cargo build --release` for src-tauri.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\build-msvc.ps1

  Optional arguments:
    -Tauri     also run the full `npm run tauri build` (bundles NSIS/MSI)
    -Check     run `cargo check` instead of a release build (faster)
#>
param(
    [switch]$Tauri,
    [switch]$Check
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$srcTauri = Join-Path $root "src-tauri"

function Find-VsWhere {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe",
        "$env:ProgramFiles\Microsoft Visual Studio\Installer\vswhere.exe"
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    return $null
}

function Import-VsDevEnv {
    $vswhere = Find-VsWhere
    if (-not $vswhere) {
        throw "vswhere not found. Install 'Visual Studio Build Tools' with the 'Desktop development with C++' workload."
    }
    $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $installPath) {
        throw "MSVC C++ tools not found. Install 'Desktop development with C++' workload in Visual Studio Build Tools."
    }
    $vcvars = Join-Path $installPath "VC\Auxiliary\Build\vcvars64.bat"
    if (-not (Test-Path $vcvars)) {
        throw "vcvars64.bat not found at $vcvars"
    }

    # Capture the environment produced by vcvars64.bat
    $envOutput = cmd /c "`"$vcvars`" >nul 2>&1 && set"
    foreach ($line in $envOutput) {
        if ($line -match '^([^=]+)=(.*)$') {
            [System.Environment]::SetEnvironmentVariable($matches[1], $matches[2], "Process")
        }
    }
    Write-Host "MSVC environment imported from: $vcvars"
}

Import-VsDevEnv

if ($Check) {
    Push-Location $srcTauri
    try { cargo check } finally { Pop-Location }
}
elseif ($Tauri) {
    Push-Location $root
    try { npm run tauri build } finally { Pop-Location }
}
else {
    Push-Location $srcTauri
    try { cargo build --release } finally { Pop-Location }
}

Write-Host "Build finished."
