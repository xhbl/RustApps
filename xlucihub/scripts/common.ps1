# Shared helpers for the XLuciHub packaging scripts (Windows).
#
# Dot-source at the top of a script:
#     . (Join-Path $PSScriptRoot 'common.ps1')

<#
.SYNOPSIS
    Reads the app version from tauri.conf.json.

.DESCRIPTION
    The version lives in tauri.conf.json only (the bundler uses the same value), so scripts read it
    instead of repeating it and drifting from the binary.
#>
function Get-AppVersion {
    param([Parameter(Mandatory)][string]$Manifest)

    $json = Get-Content -Raw -Path $Manifest -Encoding UTF8 | ConvertFrom-Json
    if (-not $json.version) { throw "no version found in $Manifest" }
    return [string]$json.version
}

<#
.SYNOPSIS
    Architecture of the build host (used in artifact names).

.DESCRIPTION
    A plain build has no --target, so the binary lands in the host's target/release;
    the name therefore comes from rustc's host triple: x86_64 / i686 / arm64.
#>
function Get-HostArch {
    $hostLine = (& rustc -vV) | Where-Object { $_ -like 'host:*' } | Select-Object -First 1
    if (-not $hostLine -or $hostLine -notmatch 'host:\s*(\S+)') {
        throw 'cannot read the host target from `rustc -vV`'
    }
    switch -Wildcard ($matches[1]) {
        'x86_64*' { return 'x86_64' }
        'i686*'   { return 'i686' }
        'aarch64*' { return 'arm64' }
        default   { throw "unsupported host architecture: $($matches[1])" }
    }
}

<#
.SYNOPSIS
    Stops a running XLuciHub so the exe is not locked.
#>
function Stop-RunningApp {
    param([string]$ProcessName = 'xlucihub')

    Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | ForEach-Object {
        Write-Host "    stopping running $ProcessName (PID $($_.Id)) to free the exe" -ForegroundColor Yellow
        Stop-Process -Id $_.Id -Force
    }
}

<#
.SYNOPSIS
    Prints a step heading.
#>
function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}
