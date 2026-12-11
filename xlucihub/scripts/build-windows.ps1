#requires -Version 5.1
<#
.SYNOPSIS
    Builds the Windows release package for XLuciHub.

.DESCRIPTION
    The Windows build is a self-contained single executable: the frontend (HTML/CSS/JS,
    icons) is embedded in the exe, which depends only on system DLLs and the WebView2 runtime.
    No MSI/NSIS installer is needed: the exe is zipped and runs from any folder.

    The artifact goes to target, named after version, platform and architecture:

        src-tauri\target\xlucihub-<version>-windows-<arch>.zip

    Files sit at the zip's root (no outer folder), so unpacking gives xlucihub.exe directly.
    A copy is also left in src-tauri\target\package so it can be run without unpacking.

    The build uses `tauri build --no-bundle`: it produces the exe and nothing else.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1

.EXAMPLE
    # Package the existing target\release\xlucihub.exe without rebuilding.
    powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -NoBuild
#>
[CmdletBinding()]
param(
    # Skip `tauri build` and package the existing target\release\xlucihub.exe.
    [switch]$NoBuild
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$repoRoot = Split-Path -Parent $PSScriptRoot
$tauriConf = Join-Path $repoRoot 'src-tauri\tauri.conf.json'
$exeName = 'xlucihub.exe'
$sourceExe = Join-Path $repoRoot "src-tauri\target\release\$exeName"

# ---------------------------------------------------------------- build
if (-not $NoBuild) {
    Write-Step 'Building the release binary (tauri build --no-bundle)'
    # A running instance locks the exe and breaks the rename, so stop it before building.
    Stop-RunningApp
    Push-Location $repoRoot
    try {
        npm run tauri build -- --no-bundle
        if ($LASTEXITCODE -ne 0) { throw "tauri build failed with exit code $LASTEXITCODE" }
    }
    finally {
        Pop-Location
    }
}

if (-not (Test-Path $sourceExe)) {
    throw "Binary not found: $sourceExe. Run without -NoBuild first."
}

# ---------------------------------------------------------------- stage
$version = Get-AppVersion -Manifest $tauriConf
$arch = Get-HostArch
$targetDir = Join-Path $repoRoot 'src-tauri\target'
$stage = Join-Path $targetDir 'package'
$zip = Join-Path $targetDir "xlucihub-$version-windows-$arch.zip"

Write-Step "Collecting the runtime into $stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item -Path $sourceExe -Destination (Join-Path $stage $exeName) -Force
Write-Host "    $exeName"
# WebView2Loader and the VC runtime are statically linked, so no extra DLLs are needed; the one
# system-level dependency (WebView2 Runtime) ships with Windows and is not packaged.

# ---------------------------------------------------------------- zip
Write-Step "Packing $zip"
# Archive the staging folder's children so the zip has no version folder inside it:
# the package is meant to be unpacked and run, not browsed.
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force

$size = [Math]::Round((Get-Item $zip).Length / 1MB, 1)
Write-Host ''
Write-Step 'Done'
Write-Host "    package : $zip ($size MB)"
Write-Host "    staged  : $stage"
