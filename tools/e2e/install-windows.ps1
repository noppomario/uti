# Checks install.ps1 with a zip of this commit from a local web server: a new
# installation, an update of a running uti, and a damaged download.
# Changes the user's own installation: for CI.
#
# Usage: tools/e2e/install-windows.ps1 -Dist dist (bundle.ps1's -Out)
param([Parameter(Mandatory)] [string] $Dist)
$ErrorActionPreference = "Stop"
$installer = Resolve-Path "$PSScriptRoot\..\..\install.ps1"
$app = "$env:LOCALAPPDATA\Programs\uti"
$link = Join-Path ([Environment]::GetFolderPath("Programs")) "uti.lnk"

function Assert($What, $Condition) {
    if (-not $Condition) { throw "FAIL $What" }
    Write-Host "ok   $What"
}
function Get-Uti { Get-Process uti -ErrorAction SilentlyContinue | Where-Object Path -eq "$app\uti.exe" }
# As the README has it, in the PowerShell $Shell.
function Install($Shell, $Manifest) {
    $env:UTI_MANIFEST = "http://localhost:8123/$Manifest"
    & $Shell -NoProfile -Command "irm http://localhost:8123/install.ps1 | iex"
    $script:code = $LASTEXITCODE
}

$web = New-Item -ItemType Directory -Force (Join-Path ([IO.Path]::GetTempPath()) "uti-web")
Copy-Item $installer $web
$zip = Get-ChildItem $Dist -Filter "uti-*-windows-x64.zip" | Select-Object -First 1
Copy-Item $zip.FullName "$web\uti.zip"
$manifest = Get-Content -Raw "$Dist\uti.json" | ConvertFrom-Json
$manifest.architecture."64bit".url = "http://localhost:8123/uti.zip"
$manifest | ConvertTo-Json -Depth 5 | Set-Content "$web\uti.json"
$manifest.architecture."64bit".hash = "0" * 64
$manifest | ConvertTo-Json -Depth 5 | Set-Content "$web\damaged.json"
$server = Start-Process python -ArgumentList "-m", "http.server", "8123", "--bind", "127.0.0.1", "--directory", $web -PassThru -WindowStyle Hidden
try {
    foreach ($try in 1..40) {
        try { Invoke-WebRequest http://localhost:8123/uti.json | Out-Null; break } catch { Start-Sleep -Milliseconds 250 }
    }
    Install powershell uti.json
    Assert "Windows PowerShell installs uti" ($code -eq 0 -and (Test-Path "$app\uti.exe"))
    Assert "it is in the Start menu" ((New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq "$app\uti.exe")
    Start-Sleep 3
    $first = Get-Uti
    Assert "uti runs" $first
    Assert "settings are not in the program folder" (-not (Test-Path "$app\data"))

    New-Item -ItemType Directory "$app\data" | Out-Null
    Set-Content "$app\data\mine.txt" "mine"
    Set-Content "$app\stale.dll" ""
    Install pwsh uti.json
    Assert "PowerShell 7 updates it" ($code -eq 0 -and -not (Test-Path "$app\stale.dll"))
    Assert "a data folder is kept" ((Get-Content "$app\data\mine.txt") -eq "mine")
    Start-Sleep 3
    $second = Get-Uti
    Assert "the new uti runs instead" ($second -and $second.Id -ne $first.Id)

    Install powershell damaged.json 2>$null
    Assert "a damaged download is refused" ($code -ne 0)
    Assert "and leaves uti as it was" ((Get-Uti).Id -eq $second.Id -and (Test-Path "$app\data\mine.txt"))
    Assert "nothing is left behind" (-not (Test-Path "$app.new") -and -not (Test-Path "$app.old"))
} finally {
    Get-Uti | Stop-Process -Force
    Stop-Process $server
}
# Not the exit code of the refused installation.
exit 0
