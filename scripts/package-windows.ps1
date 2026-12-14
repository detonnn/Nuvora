<#
.SYNOPSIS
    Builds Nuvora Windows x64 release executable, Inno Setup installer, Portable ZIP, and SHA-256 checksums.

.PARAMETER ReleaseTag
    Optional git tag (e.g., "v1.0.0"). When specified, validates that Cargo.toml matches the tag version.

.PARAMETER SkipBuild
    Skip running Vite frontend build and `cargo build --release` (useful in CI when already built in prior steps).

.PARAMETER SkipInstaller
    Skip Inno Setup compilation and only build the release binary + portable ZIP.
#>
[CmdletBinding()]
param(
    [string]$ReleaseTag = "",
    [switch]$SkipBuild,
    [switch]$SkipInstaller
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
Set-StrictMode -Version Latest
Add-Type -AssemblyName System.IO.Compression.FileSystem

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$CargoTomlPath = Join-Path $RepoRoot "Cargo.toml"
$FrontendDir = Join-Path $RepoRoot "frontend"
$DistDir = Join-Path $RepoRoot "dist"
$ReleaseAssetDir = Join-Path $DistDir "release"

function Get-CargoPackageVersion {
    param([string]$Path)
    $content = Get-Content -LiteralPath $Path -Raw
    if ($content -match '(?m)^version\s*=\s*"([^"]+)"') {
        return $Matches[1].Trim()
    }
    throw "Could not parse package version from $Path"
}

function Find-IsccPath {
    $cmd = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
    if ($cmd) {
        return $cmd.Source
    }
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
        "C:\ProgramData\chocolatey\bin\ISCC.exe"
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) {
            return $candidate
        }
    }
    return $null
}

function Initialize-MsvcEnvironment {
    if (Get-Command "cl.exe" -ErrorAction SilentlyContinue) {
        return
    }
    $vsRoots = @(
        (Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio"),
        (Join-Path $env:ProgramFiles "Microsoft Visual Studio")
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }

    $msvcDir = $null
    $vcRoot = $null
    foreach ($root in $vsRoots) {
        $found = Get-ChildItem -Path $root -Directory -ErrorAction SilentlyContinue |
            ForEach-Object { Get-ChildItem -Path $_.FullName -Directory -ErrorAction SilentlyContinue } |
            ForEach-Object {
                $toolsDir = Join-Path $_.FullName "VC\Tools\MSVC"
                if (Test-Path -LiteralPath $toolsDir) {
                    Get-ChildItem -Path $toolsDir -Directory -ErrorAction SilentlyContinue
                }
            } |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName "bin\Hostx64\x64\cl.exe") } |
            Sort-Object Name |
            Select-Object -Last 1
        if ($found) {
            $msvcDir = $found.FullName
            $vcRoot = (Resolve-Path (Join-Path $msvcDir "..\..\..")).Path
            break
        }
    }

    $sdkRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10"
    if ($msvcDir -and (Test-Path -LiteralPath (Join-Path $sdkRoot "Lib"))) {
        $sdkVer = Get-ChildItem -Path (Join-Path $sdkRoot "Lib") -Directory -ErrorAction SilentlyContinue |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName "um\x64\kernel32.lib") } |
            Sort-Object Name |
            Select-Object -Last 1 -ExpandProperty Name
        if ($sdkVer) {
            $env:VCINSTALLDIR = "$vcRoot\"
            $env:VCToolsInstallDir = "$msvcDir\"
            $env:INCLUDE = "$msvcDir\include;$sdkRoot\Include\$sdkVer\ucrt;$sdkRoot\Include\$sdkVer\shared;$sdkRoot\Include\$sdkVer\um;$sdkRoot\Include\$sdkVer\winrt"
            $env:LIB = "$msvcDir\lib\x64;$sdkRoot\Lib\$sdkVer\ucrt\x64;$sdkRoot\Lib\$sdkVer\um\x64"
            $env:PATH = "$msvcDir\bin\Hostx64\x64;$sdkRoot\bin\$sdkVer\x64;$env:PATH"
        }
    }
}

$CargoVersion = Get-CargoPackageVersion -Path $CargoTomlPath
if ($ReleaseTag) {
    $NormalizedTagVersion = $ReleaseTag.Trim().TrimStart('v')
    if ($NormalizedTagVersion -ne $CargoVersion) {
        throw "Version mismatch: ReleaseTag '$ReleaseTag' ($NormalizedTagVersion) does not match Cargo.toml version '$CargoVersion'."
    }
}
$Version = $CargoVersion
$VersionTag = "v$Version"

Write-Host "==> Packaging Nuvora $VersionTag (Windows x64)" -ForegroundColor Cyan

if (-not $SkipBuild) {
    Write-Host "==> [1/4] Building React + TypeScript frontend (Vite production mode)..." -ForegroundColor Cyan
    Push-Location $FrontendDir
    try {
        if (-not (Test-Path -LiteralPath (Join-Path $FrontendDir "node_modules"))) {
            if (Test-Path -LiteralPath (Join-Path $FrontendDir "package-lock.json")) {
                & npm.cmd ci --no-audit --no-fund
            } else {
                & npm.cmd install --no-audit --no-fund
            }
            if ($LASTEXITCODE -ne 0) { throw "npm dependency installation failed." }
        }
        & npm.cmd run build
        if ($LASTEXITCODE -ne 0) { throw "Frontend production build failed." }
    } finally {
        Pop-Location
    }

    foreach ($asset in @("dist\index.html", "dist\assets\app.js", "dist\assets\app.css")) {
        $assetPath = Join-Path $FrontendDir $asset
        if (-not (Test-Path -LiteralPath $assetPath)) {
            throw "Required frontend production asset missing: $assetPath"
        }
    }

    Write-Host "==> [2/4] Compiling Nuvora.exe (cargo build --release)..." -ForegroundColor Cyan
    Initialize-MsvcEnvironment
    Push-Location $RepoRoot
    try {
        $prevSkip = $env:NUVORA_SKIP_FRONTEND_BUILD
        $prevVer = $env:NUVORA_RELEASE_VERSION
        $env:NUVORA_SKIP_FRONTEND_BUILD = "1"
        $env:NUVORA_RELEASE_VERSION = $Version
        try {
            & cargo build --release --bin Nuvora
            if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed." }
        } finally {
            $env:NUVORA_SKIP_FRONTEND_BUILD = $prevSkip
            $env:NUVORA_RELEASE_VERSION = $prevVer
        }
    } finally {
        Pop-Location
    }
}

$ExePath = Join-Path $RepoRoot "target\release\Nuvora.exe"
if (-not (Test-Path -LiteralPath $ExePath)) {
    throw "Release binary not found at $ExePath"
}

if (Test-Path -LiteralPath $DistDir) {
    Remove-Item -LiteralPath $DistDir -Recurse -Force
}
New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
New-Item -ItemType Directory -Path $ReleaseAssetDir -Force | Out-Null

# ---------------------------------------------------------------------------
# Portable Package: Nuvora-Portable-x64.zip & versioned release asset
# ---------------------------------------------------------------------------
Write-Host "==> [3/4] Creating Portable ZIP package..." -ForegroundColor Cyan
$PortableStage = Join-Path $DistDir "_portable_stage"
New-Item -ItemType Directory -Path $PortableStage -Force | Out-Null

Copy-Item -LiteralPath $ExePath -Destination (Join-Path $PortableStage "Nuvora.exe") -Force
Copy-Item -LiteralPath (Join-Path $RepoRoot "LICENSE") -Destination (Join-Path $PortableStage "LICENSE") -Force

$ReadmeTemplate = Get-Content -LiteralPath (Join-Path $RepoRoot "installer\PORTABLE_README.txt") -Raw
$ReadmeRendered = $ReadmeTemplate.Replace("{{VERSION}}", $Version)
Set-Content -LiteralPath (Join-Path $PortableStage "README.txt") -Value $ReadmeRendered -Encoding UTF8

$CheckScript = @"
@echo off
setlocal
echo Checking Microsoft Edge WebView2 Runtime availability for Nuvora v$Version...
start "" /wait "%~dp0Nuvora.exe" --check-webview2
if %ERRORLEVEL% EQU 0 (
    echo.
    echo [OK] Microsoft Edge WebView2 Runtime is installed. You can launch Nuvora.exe.
) else (
    echo.
    echo [MISSING] Microsoft Edge WebView2 Runtime was not detected.
    echo Download Microsoft's official WebView2 Evergreen Runtime from:
    echo https://developer.microsoft.com/microsoft-edge/webview2/
)
echo.
pause
"@
Set-Content -LiteralPath (Join-Path $PortableStage "Check-WebView2.cmd") -Value $CheckScript -Encoding ASCII

$PortableZipCanonical = Join-Path $DistDir "Nuvora-Portable-x64.zip"
$PortableZipVersioned = Join-Path $ReleaseAssetDir "Nuvora-Portable-x64-$VersionTag.zip"

if (Test-Path -LiteralPath $PortableZipCanonical) {
    Remove-Item -LiteralPath $PortableZipCanonical -Force
}
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $PortableStage,
    $PortableZipCanonical,
    [System.IO.Compression.CompressionLevel]::Optimal,
    $false
)
Copy-Item -LiteralPath $PortableZipCanonical -Destination $PortableZipVersioned -Force
Remove-Item -LiteralPath $PortableStage -Recurse -Force

# ---------------------------------------------------------------------------
# Windows Installer: Nuvora-Setup-x64.exe & versioned release asset
# ---------------------------------------------------------------------------
$InstallerCanonical = Join-Path $DistDir "Nuvora-Setup-x64.exe"
$InstallerVersioned = Join-Path $ReleaseAssetDir "Nuvora-Setup-x64-$VersionTag.exe"

if (-not $SkipInstaller) {
    Write-Host "==> [4/4] Compiling Windows Installer with Inno Setup..." -ForegroundColor Cyan
    $IsccPath = Find-IsccPath
    if (-not $IsccPath) {
        throw "Inno Setup Compiler (ISCC.exe) not found. Install Inno Setup 6 (e.g., 'winget install --id JRSoftware.InnoSetup') and re-run."
    }
    $IssPath = Join-Path $RepoRoot "installer\nuvora.iss"
    $NumericVersion = ($Version -split '[-+]')[0]
    & $IsccPath "/Q" "/DMyAppVersion=$Version" "/DMyAppNumericVersion=$NumericVersion" "/DOutputDir=$DistDir" "/DOutputFilename=Nuvora-Setup-x64" "/DRepoRoot=$RepoRoot" $IssPath
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $InstallerCanonical)) {
        throw "Inno Setup compilation failed."
    }
    Copy-Item -LiteralPath $InstallerCanonical -Destination $InstallerVersioned -Force
}

# ---------------------------------------------------------------------------
# SHA-256 Checksums
# ---------------------------------------------------------------------------
$DistChecksums = [System.Collections.Generic.List[string]]::new()
foreach ($file in @($InstallerCanonical, $PortableZipCanonical)) {
    if (Test-Path -LiteralPath $file) {
        $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $name = Split-Path -Leaf $file
        $DistChecksums.Add("$hash  $name")
    }
}
Set-Content -LiteralPath (Join-Path $DistDir "SHA256SUMS.txt") -Value ($DistChecksums -join "`n") -Encoding ASCII

$ReleaseChecksums = [System.Collections.Generic.List[string]]::new()
foreach ($file in @($InstallerVersioned, $PortableZipVersioned)) {
    if (Test-Path -LiteralPath $file) {
        $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $name = Split-Path -Leaf $file
        $ReleaseChecksums.Add("$hash  $name")
    }
}
$ReleaseSumsPath = Join-Path $ReleaseAssetDir "SHA256SUMS.txt"
Set-Content -LiteralPath $ReleaseSumsPath -Value ($ReleaseChecksums -join "`n") -Encoding ASCII

Write-Host ""
Write-Host "Nuvora $VersionTag packaging complete!" -ForegroundColor Green
Write-Host "  Binary:             $ExePath"
if (Test-Path -LiteralPath $InstallerCanonical) {
    Write-Host "  Installer:          $InstallerCanonical"
    Write-Host "  Release Installer:  $InstallerVersioned"
}
Write-Host "  Portable ZIP:       $PortableZipCanonical"
Write-Host "  Release Portable:   $PortableZipVersioned"
Write-Host "  Release Checksums:  $ReleaseSumsPath"
