#requires -Version 5.1
<#
.SYNOPSIS
    Builds and archives the Android release package (universal APK) for XLuciHub.

.DESCRIPTION
    Gradle does the signing; this script only builds, renames, verifies and archives:

      src-tauri\gen\android\xlucihub-release.jks   release key, committed with the repository
      src-tauri\gen\android\keystore.properties    its location and passwords (created on the first build)
      src-tauri\gen\android\app\build.gradle.kts   reads that file and attaches signingConfig to release

    `tauri android build --apk` produces one universal APK (arm64-v8a /
    armeabi-v7a / x86 / x86_64), already signed by Gradle (the file name carries no -unsigned):

        app\build\outputs\apk\universal\release\app-universal-release.apk

    The script renames it into target:

        src-tauri\target\xlucihub-<version>-android-universal.apk

    One APK for every device - phones, cheap 32-bit Android boxes, x86 emulators - so there is
    nothing to choose between at download time. The cost is size (~21 MB versus 5-6 MB per ABI).

    The toolchain is located in this order:
      1. the JAVA_HOME / ANDROID_HOME (or ANDROID_SDK_ROOT) / ANDROID_NDK_HOME environment variables;
      2. otherwise under XLUCIHUB_ANDROID_ROOT (default C:\Android):
         <root>\jdk\<any JDK>, <root>\sdk, <root>\ndk\<any NDK>.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\build-android.ps1

.EXAMPLE
    # Reuse the last Gradle output: rename, verify and archive only
    powershell -ExecutionPolicy Bypass -File scripts\build-android.ps1 -NoBuild
#>
[CmdletBinding()]
param(
    # Skip the build and only archive existing output.
    [switch]$NoBuild
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$repoRoot = Split-Path -Parent $PSScriptRoot
$tauriConf = Join-Path $repoRoot 'src-tauri\tauri.conf.json'
$androidRoot = if ($env:XLUCIHUB_ANDROID_ROOT) { $env:XLUCIHUB_ANDROID_ROOT } else { 'C:\Android' }

function Resolve-FirstDir {
    param([string[]]$Candidates, [string]$Tool)
    foreach ($p in $Candidates) {
        if ($p -and (Test-Path $p)) { return (Resolve-Path $p).Path }
    }
    throw "toolchain not found: $Tool. Set XLUCIHUB_ANDROID_ROOT (default C:\Android), or JAVA_HOME / ANDROID_HOME / ANDROID_NDK_HOME."
}

# ---------------------------------------------------------------- toolchain
$jdkCandidates = @($env:JAVA_HOME)
if (Test-Path (Join-Path $androidRoot 'jdk')) {
    $jdkCandidates += (Get-ChildItem (Join-Path $androidRoot 'jdk') -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | ForEach-Object { $_.FullName })
}
$jdk = Resolve-FirstDir -Candidates $jdkCandidates -Tool 'JDK (java)'

$sdkCandidates = @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, (Join-Path $androidRoot 'sdk'))
$sdk = Resolve-FirstDir -Candidates $sdkCandidates -Tool 'Android SDK'

$ndkCandidates = @($env:ANDROID_NDK_HOME, $env:NDK_HOME)
if (Test-Path (Join-Path $androidRoot 'ndk')) {
    $ndkCandidates += (Get-ChildItem (Join-Path $androidRoot 'ndk') -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | ForEach-Object { $_.FullName })
}
$ndk = Resolve-FirstDir -Candidates $ndkCandidates -Tool 'Android NDK'

$env:JAVA_HOME = $jdk
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:ANDROID_NDK_HOME = $ndk
$env:NDK_HOME = $ndk
$env:PATH = (Join-Path $jdk 'bin') + ';' + $env:PATH

Write-Step "Using JDK  $jdk"
Write-Step "Using SDK  $sdk"
Write-Step "Using NDK  $ndk"

# ---------------------------------------------------------------- signing
# Same approach as xgview: the release key and keystore.properties live in gen/android,
# committed with the repository; both are generated on the first build with a random password.
# They are what lets an APK upgrade in place; a different key means uninstall and reinstall.
$keystoreDir = Join-Path $repoRoot 'src-tauri\gen\android'
$keystore = Join-Path $keystoreDir 'xlucihub-release.jks'
$keystoreProperties = Join-Path $keystoreDir 'keystore.properties'
$hasKeystore = Test-Path $keystore
$hasProperties = Test-Path $keystoreProperties
if ($hasKeystore -ne $hasProperties) {
    throw "release signing is half set up: keep both, or neither, of $keystore and $keystoreProperties"
}
if (-not $hasKeystore) {
    Write-Step 'Creating the release keystore (src-tauri\gen\android\xlucihub-release.jks)'
    $alphabet = 'abcdefghijklmnopqrstuvwxyz0123456789'
    $password = -join (1..32 | ForEach-Object { $alphabet[(Get-Random -Maximum $alphabet.Length)] })
    $keytool = Join-Path $jdk 'bin\keytool.exe'
    if (-not (Test-Path $keytool)) { throw "keytool not found: $keytool" }
    & $keytool -genkeypair -v -keystore $keystore -storetype PKCS12 -alias xlucihub `
        -keyalg RSA -keysize 2048 -validity 10000 `
        -storepass $password -keypass $password `
        -dname 'CN=XLuciHub, OU=XLuciHub, O=XLuciHub, C=CN'
    if ($LASTEXITCODE -ne 0) { throw "keytool failed (exit $LASTEXITCODE)" }
    # storeFile is relative to the Gradle project root (gen/android), next to the key.
    @(
        'storeFile=xlucihub-release.jks'
        "storePassword=$password"
        'keyAlias=xlucihub'
        "keyPassword=$password"
    ) | Set-Content -Path $keystoreProperties -Encoding ASCII
    Write-Host "    $keystoreProperties"
}

# ---------------------------------------------------------------- build
if (-not $NoBuild) {
    Write-Step 'Building the universal APK (tauri android build --apk)'
    Push-Location $repoRoot
    try {
        npm run tauri android build -- --apk
        if ($LASTEXITCODE -ne 0) { throw "tauri android build failed with exit code $LASTEXITCODE" }
    }
    finally {
        Pop-Location
    }
}

# ---------------------------------------------------------------- collect
$version = Get-AppVersion -Manifest $tauriConf
$targetDir = Join-Path $repoRoot 'src-tauri\target'
$apkRoot = Join-Path $repoRoot 'src-tauri\gen\android\app\build\outputs\apk'

$buildTools = Get-ChildItem (Join-Path $sdk 'build-tools') -Directory -ErrorAction SilentlyContinue |
    Sort-Object { [version]($_.Name -replace '[^0-9.]', '') } -Descending |
    Select-Object -First 1
if (-not $buildTools) { throw "no build-tools under $sdk\build-tools" }
$apksigner = Join-Path $buildTools.FullName 'apksigner.bat'
if (-not (Test-Path $apksigner)) { throw "apksigner not found: $apksigner" }

$relDir = Join-Path (Join-Path $apkRoot 'universal') 'release'
$built = Get-ChildItem $relDir -Filter '*.apk' -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -notlike '*-debug*' } |
    Select-Object -First 1
if (-not $built) { throw "APK not found under $relDir" }

$outApk = Join-Path $targetDir "xlucihub-$version-android-universal.apk"
Remove-Item $outApk -Force -ErrorAction SilentlyContinue

if ($built.Name -like '*-unsigned*') {
    # Only reached when keystore.properties is missing or ignored by Gradle: sign by hand.
    Write-Step "Signing $($built.Name) (Gradle left it unsigned)"
    & $apksigner sign `
        --ks $keystore `
        --ks-key-alias xlucihub `
        --ks-pass pass:xlucihub `
        --key-pass pass:xlucihub `
        --v4-signing-enabled false `
        --out $outApk `
        $built.FullName
    if ($LASTEXITCODE -ne 0) { throw "apksigner failed (exit $LASTEXITCODE)" }
}
else {
    Copy-Item $built.FullName $outApk -Force
}

# Verify and print the signer: an in-place upgrade requires this certificate to stay the same.
$certs = & $apksigner verify --print-certs $outApk 2>&1
if ($LASTEXITCODE -ne 0) { throw "signature verification failed for $outApk`n$certs" }
$dn = ($certs | Select-String 'certificate DN').Line -replace '.*DN:\s*', ''

$size = [Math]::Round((Get-Item $outApk).Length / 1MB, 1)
Write-Host ''
Write-Step 'Done'
Write-Host "    package : $(Split-Path -Leaf $outApk) ($size MB)"
Write-Host "    signer  : $dn"
