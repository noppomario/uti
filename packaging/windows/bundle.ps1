# Builds the folder and zips of the Windows app from a gvsbuild GTK.
#
# Usage: packaging/windows/bundle.ps1 -Gtk C:\gtk -Exe target\x86_64-pc-windows-msvc\release\uti.exe -Out dist
#
# Layout (GLib and gdk-pixbuf find share\ and lib\ next to the exe):
#   uti\uti.exe, *.dll            the app and the GTK DLLs it imports
#   uti\lib\gdk-pixbuf-2.0\       image loaders
#   uti\share\icons\              Adwaita (symbolic) and hicolor with the app icon
#   uti\share\glib-2.0\schemas\   compiled GSettings schemas
#   uti\share\locale\ja\          GTK and libadwaita translations
#   uti\data\                     settings and history (makes the copy portable;
#                                 only in the -portable zip)
param(
    [Parameter(Mandatory)] [string] $Gtk,
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Out,
    [string] $Version = "dev"
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\..\.."
$app = Join-Path $Out "uti"
if (Test-Path $app) { Remove-Item -Recurse -Force $app }
New-Item -ItemType Directory -Force "$app\lib", "$app\share\icons", "$app\share\glib-2.0\schemas", "$app\data" | Out-Null

Copy-Item $Exe $app
Copy-Item -Recurse "$Gtk\lib\gdk-pixbuf-2.0" "$app\lib\"
# GTK renders symbolic SVG icons itself; the SVG loader would add librsvg
# (about 30 MB) for nothing the app shows.
Get-ChildItem -Recurse "$app\lib\gdk-pixbuf-2.0" -Filter "*svg*.dll" | Remove-Item

# DLLs: walk the import tables of the exe and the pixbuf loaders until no new
# GTK DLL appears (system DLLs are not in $Gtk\bin and are skipped).
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
$dumpbin = (Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe" | Select-Object -First 1).FullName
$queue = [System.Collections.Generic.Queue[string]]::new()
$queue.Enqueue("$app\uti.exe")
Get-ChildItem -Recurse "$app\lib" -Filter *.dll | ForEach-Object { $queue.Enqueue($_.FullName) }
$seen = @{}
while ($queue.Count -gt 0) {
    $file = $queue.Dequeue()
    $deps = & $dumpbin /dependents $file | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim() }
    foreach ($dll in $deps) {
        $src = Join-Path "$Gtk\bin" $dll
        if (-not $seen.ContainsKey($dll) -and (Test-Path $src)) {
            $seen[$dll] = $true
            Copy-Item $src $app
            $queue.Enqueue($src)
        }
    }
}
Write-Host "DLLs: $($seen.Count)"

Copy-Item "$Gtk\share\glib-2.0\schemas\gschemas.compiled" "$app\share\glib-2.0\schemas\"

# Icons: hicolor with the app icon, Adwaita without cursors (GTK draws the
# pointer from the system theme on Windows).
Copy-Item -Recurse "$Gtk\share\icons\hicolor" "$app\share\icons\"
Copy-Item -Recurse "$root\app\packaging\icons\hicolor\*" "$app\share\icons\hicolor\" -Force
if (Test-Path "$Gtk\share\icons\Adwaita") {
    Copy-Item -Recurse "$Gtk\share\icons\Adwaita" "$app\share\icons\"
    Remove-Item -Recurse -Force "$app\share\icons\Adwaita\cursors" -ErrorAction SilentlyContinue
} else {
    Write-Warning "No Adwaita icon theme in ${Gtk}: symbolic icons will be missing"
}
foreach ($theme in Get-ChildItem "$app\share\icons" -Directory) {
    & "$Gtk\bin\gtk4-update-icon-cache.exe" -q -t -f $theme.FullName
}

foreach ($domain in "gtk40", "libadwaita", "glib20") {
    $mo = "$Gtk\share\locale\ja\LC_MESSAGES\$domain.mo"
    if (Test-Path $mo) {
        New-Item -ItemType Directory -Force "$app\share\locale\ja\LC_MESSAGES" | Out-Null
        Copy-Item $mo "$app\share\locale\ja\LC_MESSAGES\"
    }
}

Set-Content -Encoding ascii "$app\data\README.txt" @"
uti keeps its settings and clipboard history in this folder, so this copy of
uti is portable. Delete the folder to keep them in %APPDATA%\uti instead.
"@
Copy-Item "$root\LICENSE" "$app\LICENSE.txt"

$base = (Resolve-Path $app).Path
Get-ChildItem $app -File | Where-Object Length -gt 1MB | Sort-Object Length -Descending |
    ForEach-Object { Write-Host ("{0,8:N1} MB  {1}" -f ($_.Length / 1MB), $_.Name) }
foreach ($dir in Get-ChildItem -Recurse -Depth 2 -Directory $app) {
    $size = (Get-ChildItem -Recurse $dir.FullName -File | Measure-Object Length -Sum).Sum
    if ($size -gt 1MB) { Write-Host ("{0,8:N1} MB  {1}" -f ($size / 1MB), $dir.FullName.Substring($base.Length)) }
}
$total = (Get-ChildItem -Recurse $app -File | Measure-Object Length -Sum).Sum
Write-Host ("Folder: {0:N1} MB" -f ($total / 1MB))
# Two zips of the same folder: "-portable" keeps data\ (settings next to the
# exe); the other leaves it out so package managers (Scoop, winget), which
# replace the folder on upgrade, keep settings in %APPDATA%\uti.
function New-Zip([string] $Name) {
    $zip = Join-Path $Out $Name
    if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive -Path $app -DestinationPath $zip -CompressionLevel Optimal
    $hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
    Set-Content -Encoding ascii -NoNewline "$zip.sha256" $hash
    Write-Host ("Zip: {0} ({1:N1} MB) sha256 {2}" -f $zip, ((Get-Item $zip).Length / 1MB), $hash)
}
New-Zip "uti-$Version-windows-x64-portable.zip"
$parked = Join-Path $Out "data.parked"
Move-Item "$app\data" $parked
New-Zip "uti-$Version-windows-x64.zip"
Move-Item $parked "$app\data"
