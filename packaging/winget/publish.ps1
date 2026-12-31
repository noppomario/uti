# Usage: packaging/winget/publish.ps1 VERSION [-Check]
#
# Fills in the version and the checksum of the released zip. Default: opens the
# pull request in microsoft/winget-pkgs with the token in $env:GITHUB_TOKEN
# (release.yml), unless the first one of uti is still open there. -Check: installs, starts, upgrades and uninstalls the package
# on this machine instead (ci.yml; needs admin rights).
param(
    [Parameter(Mandatory)] [string] $Version,
    [switch] $Check
)
$ErrorActionPreference = "Stop"

$release = "https://github.com/noppomario/uti/releases/download/v$Version"
$hash = (Invoke-RestMethod "$release/uti-$Version-windows-x64.zip.sha256").Trim().ToUpper()

function New-Manifest([string] $PackageVersion) {
    $dir = Join-Path ([IO.Path]::GetTempPath()) "winget-uti-$PackageVersion"
    New-Item -ItemType Directory -Force $dir | Out-Null
    foreach ($file in Get-ChildItem $PSScriptRoot -Filter *.yaml) {
        (Get-Content -Raw $file).
            Replace('PackageVersion: "@VERSION@"', "PackageVersion: `"$PackageVersion`"").
            Replace('@VERSION@', $Version).Replace('@SHA256@', $hash) |
            Set-Content -NoNewline -Encoding utf8NoBOM (Join-Path $dir $file.Name)
    }
    $dir
}

function Invoke-Checked([string] $Command) {
    & $Command @args | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$Command $args failed ($LASTEXITCODE)" }
}

$agree = "--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"
$manifest = New-Manifest $Version
Invoke-Checked winget validate $manifest --disable-interactivity

# Also for -Check, so that CI notices when it cannot be installed.
if (-not (Get-Command komac -ErrorAction SilentlyContinue)) {
    Invoke-Checked winget install --id RussellBanks.Komac --version 2.17.2 --exact @agree
    $env:Path = [Environment]::GetEnvironmentVariable("Path", "User") + ";" +
        [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + $env:Path
}

if (-not $Check) {
    # A new package waits there for weeks, oldest first: another request would only
    # start from the end of the line. Updates of a known one take hours to days.
    $query = [uri]::EscapeDataString('repo:microsoft/winget-pkgs is:pr is:open in:title "noppomario.uti"')
    $found = Invoke-RestMethod "https://api.github.com/search/issues?q=$query" -Headers @{ Authorization = "Bearer $env:GITHUB_TOKEN" }
    $open = @($found.items | Where-Object { $_.title -match "^New package|version $([regex]::Escape($Version))$" })
    if ($open) {
        Write-Host "::warning::winget was not updated: $($open[0].html_url) is still open"
        return
    }
    Invoke-Checked komac sync-fork
    Invoke-Checked komac submit $manifest --yes
    return
}

function Test-Start {
    $env:Path = [Environment]::GetEnvironmentVariable("Path", "User") + ";" + $env:Path
    $exe = (Get-Command uti).Source
    # As typed in a terminal. Start-Process would wait at Windows' warning: files
    # from a local manifest are marked as downloaded, those from winget are not.
    & $exe
    Start-Sleep 5
    $running = @(Get-Process uti -ErrorAction SilentlyContinue | Where-Object Path -eq $exe)
    if (-not $running) { throw "uti does not run after 'uti'" }
    Write-Host "Runs: $exe"
    $running | Stop-Process -Force
    $running | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
}

Invoke-Checked winget settings --enable LocalManifestFiles
Invoke-Checked winget install --manifest (New-Manifest "0.0.1") @agree
Test-Start
Invoke-Checked winget install --manifest $manifest @agree
Test-Start
Invoke-Checked winget uninstall --manifest $manifest --accept-source-agreements --disable-interactivity
if (Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Recurse -Filter uti.exe) {
    throw "uti.exe is still there after uninstalling"
}
