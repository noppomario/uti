# Makes the package for the Microsoft Store from the folder that
# packaging/windows/bundle.ps1 built. Not signed: the Store does that.
#
# Usage: packaging/msix/pack.ps1 -App dist\uti -Out dist -Version X.Y.Z
param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Out,
    [Parameter(Mandatory)] [string] $Version
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\..\.."
$sdk = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Select-Object -Last 1).DirectoryName
if (-not $sdk) { throw "No makeappx.exe: install the Windows SDK" }

function Invoke-Checked([string] $Command) {
    $output = & $Command @args
    if ($LASTEXITCODE -ne 0) { throw "$Command failed: $($output -join "`n")" }
}

$package = Join-Path $Out "msix"
if (Test-Path $package) { Remove-Item -Recurse -Force $package }
Copy-Item -Recurse $App $package
# A package cannot write next to its exe: uti would find this folder and fail.
Remove-Item -Recurse -Force "$package\data" -ErrorAction SilentlyContinue

# The Store takes no version that starts with 0 and keeps the last number.
$major, $minor, $patch = $Version.Split(".")
$storeVersion = "$([int] $major + 1).$minor.$patch.0"
(Get-Content -Raw "$PSScriptRoot\AppxManifest.xml").Replace("@VERSION@", $storeVersion) |
    Set-Content -NoNewline -Encoding utf8NoBOM "$package\AppxManifest.xml"

# The icon in the sizes that Windows asks for, by what their names say.
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory "$package\Assets" | Out-Null
$icon = [Drawing.Image]::FromFile("$root\app\packaging\icons\hicolor\512x512\apps\io.github.noppomario.uti.png")
function Add-Logo([string] $Name, [int] $Size) {
    $logo = [Drawing.Bitmap]::new($Size, $Size)
    $canvas = [Drawing.Graphics]::FromImage($logo)
    $canvas.InterpolationMode = "HighQualityBicubic"
    $canvas.DrawImage($icon, 0, 0, $Size, $Size)
    $canvas.Dispose()
    $logo.Save((Join-Path (Resolve-Path "$package\Assets") "$Name.png"))
    $logo.Dispose()
}
foreach ($scale in 100, 200, 400) {
    Add-Logo "StoreLogo.scale-$scale" (50 * $scale / 100)
    Add-Logo "Square150x150Logo.scale-$scale" (150 * $scale / 100)
    Add-Logo "Square44x44Logo.scale-$scale" (44 * $scale / 100)
}
foreach ($size in 16, 24, 32, 48, 256) {
    Add-Logo "Square44x44Logo.targetsize-${size}_altform-unplated" $size
}
$icon.Dispose()
$config = Join-Path $Out "priconfig.xml"
Invoke-Checked "$sdk\makepri.exe" createconfig /cf $config /dq en-US /o
Invoke-Checked "$sdk\makepri.exe" new /pr $package /cf $config /of "$package\resources.pri" /o

$msix = Join-Path $Out "uti-$Version-store.msix"
Invoke-Checked "$sdk\makeappx.exe" pack /o /d $package /p $msix
Write-Host ("{0}: version {1}, {2:N1} MB" -f $msix, $storeVersion, ((Get-Item $msix).Length / 1MB))
