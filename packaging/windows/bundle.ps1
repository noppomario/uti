# Builds uti.exe, the folder and zips of the Windows app from a gvsbuild GTK,
# their .sha256 files and the Scoop manifest uti.json.
#
# Usage: packaging/windows/bundle.ps1 -Gtk C:\gtk -Out dist -Version X.Y.Z
#
# Layout (GLib and gdk-pixbuf find share\ and lib\ next to the exe):
#   uti\uti.exe, *.dll            the app, the GTK DLLs it imports and the Visual
#                                 C++ runtime, which Windows does not contain
#   uti\gspawn-win64-helper*.exe  GLib starts every other program through them
#   uti\lib\gdk-pixbuf-2.0\       image loaders
#   uti\share\icons\hicolor\      the app icon
#   uti\share\uti\icons.gresource  uti's own icons, Adwaita's symbolic and 16 px ones (sys/icons)
#   uti\share\glib-2.0\schemas\   compiled GSettings schemas
#   uti\share\locale\ja\          GTK and libadwaita translations
#   uti\LICENSES-libraries.txt    the licenses of those libraries and icons
#   uti\data\                     settings and history (makes the copy portable;
#                                 only in the -portable zip)
param(
    [Parameter(Mandatory)] [string] $Gtk,
    [Parameter(Mandatory)] [string] $Out,
    [Parameter(Mandatory)] [string] $Version
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\..\.."
$app = Join-Path $Out "uti"
if (Test-Path $app) { Remove-Item -Recurse -Force $app }
cargo build --release -p uti --locked --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
New-Item -ItemType Directory -Force "$app\lib", "$app\share\icons", "$app\share\glib-2.0\schemas", "$app\data" | Out-Null

Copy-Item "$root\target\release\uti.exe" $app
Copy-Item -Recurse "$Gtk\lib\gdk-pixbuf-2.0" "$app\lib\"
# GTK renders symbolic SVG icons itself; the SVG loader would add librsvg
# (about 30 MB) for nothing the app shows.
Get-ChildItem -Recurse "$app\lib\gdk-pixbuf-2.0" -Filter "*svg*.dll" | Remove-Item

# DLLs: walk the import tables of the exe and the pixbuf loaders until no new
# GTK or Visual C++ DLL appears (system DLLs are in neither folder: skipped).
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
$dumpbin = (Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe" | Select-Object -First 1).FullName
$crt = (Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" | Select-Object -Last 1).FullName
if (-not $crt) { throw "No Visual C++ runtime in $vs" }
$queue = [System.Collections.Generic.Queue[string]]::new()
$queue.Enqueue("$app\uti.exe")
Get-ChildItem -Recurse "$app\lib" -Filter *.dll | ForEach-Object { $queue.Enqueue($_.FullName) }
$seen = @{}
while ($queue.Count -gt 0) {
    $file = $queue.Dequeue()
    $deps = & $dumpbin /dependents $file | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim() }
    foreach ($dll in $deps) {
        $src = "$Gtk\bin\$dll", "$crt\$dll" | Where-Object { Test-Path $_ } | Select-Object -First 1
        if ($src -and -not $seen.ContainsKey($dll)) {
            $seen[$dll] = $true
            Copy-Item $src $app
            $queue.Enqueue($src)
        }
    }
}
Write-Host "DLLs: $($seen.Count)"
if (-not $seen.ContainsKey("VCRUNTIME140.dll")) { throw "The Visual C++ runtime is not in the bundle" }

# No import table names them. -console is for a uti that was started in a console.
foreach ($helper in "gspawn-win64-helper.exe", "gspawn-win64-helper-console.exe") {
    Copy-Item "$Gtk\bin\$helper" $app
}

Copy-Item "$Gtk\share\glib-2.0\schemas\gschemas.compiled" "$app\share\glib-2.0\schemas\"

# Icons: the app icon in hicolor; uti's own, Adwaita's symbolic and 16 px ones as one
# resource file (sys/icons) instead of hundreds of small files, which unpack
# slowly under security software. Adwaita's full-color SVGs would need the
# SVG loader, which is left out. GTK looks in a resource only for the folders
# that the theme hicolor has, and "legacy" is none of them.
New-Item -ItemType Directory -Force "$app\share\icons\hicolor", "$app\share\uti" | Out-Null
Copy-Item "$Gtk\share\icons\hicolor\index.theme" "$app\share\icons\hicolor\"
$own = "$root\app\packaging\icons\hicolor"
Copy-Item -Recurse "$own\*" "$app\share\icons\hicolor\" -Exclude "scalable" -Force
& "$Gtk\bin\gtk4-update-icon-cache.exe" -q -t -f "$app\share\icons\hicolor"
$adwaita = "$Gtk\share\icons\Adwaita"
if (-not (Test-Path "$adwaita\symbolic")) { throw "No Adwaita symbolic icons in $adwaita" }
$entries = foreach ($set in @{ dir = "symbolic"; as = "scalable"; filter = "*.svg" }, @{ dir = "16x16"; as = "16x16"; filter = "*.png" }) {
    $from = Join-Path $adwaita $set.dir
    if (Test-Path $from) {
        Get-ChildItem -Recurse $from -Filter $set.filter | ForEach-Object {
            $rel = $_.FullName.Substring($from.Length + 1).Replace('\', '/')
            $as = $rel -replace '^legacy/', 'apps/'
            "    <file alias=""$($set.as)/$as"">$($set.dir)/$rel</file>"
        }
    }
}
$entries += Get-ChildItem "$own\scalable\actions" -Filter *.svg | ForEach-Object {
    "    <file>scalable/actions/$($_.Name)</file>"
}
$xml = Join-Path ([IO.Path]::GetTempPath()) "uti-icons.gresource.xml"
Set-Content -Encoding utf8 $xml @"
<?xml version="1.0" encoding="UTF-8"?>
<gresources>
  <gresource prefix="/io/github/noppomario/uti/icons">
$($entries -join "`n")
  </gresource>
</gresources>
"@
& "$Gtk\bin\glib-compile-resources.exe" "--sourcedir=$adwaita" "--sourcedir=$own" "--target=$app\share\uti\icons.gresource" $xml
if ($LASTEXITCODE -ne 0) { throw "glib-compile-resources failed" }
Write-Host "Icons in the resource: $($entries.Count)"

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

# The license of every DLL: in the build of GTK, or in licenses\ here where
# that has none.
$licenses = [ordered]@{
    "adwaita-icon-theme" = @(), "$Gtk\share\licenses\adwaita-icon-theme\COPYING*"
    "cairo"         = @("cairo-*"), "$Gtk\share\doc\cairo\COPYING", "$Gtk\share\doc\pycairo\COPYING-*"
    "expat"         = @("libexpat"), "$Gtk\share\doc\expat\COPYING"
    "fontconfig"    = @("fontconfig-*"), "$Gtk\share\doc\fontconfig\COPYING"
    "freetype"      = @("freetype-*"), "$PSScriptRoot\licenses\freetype\*"
    "fribidi"       = @("fribidi-*"), "$Gtk\share\doc\fribidi\COPYING"
    "gdk-pixbuf"    = @("gdk_pixbuf-*"), "$Gtk\share\doc\gdk-pixbuf\COPYING"
    "gettext"       = @("intl"), "$Gtk\share\doc\glib\LGPL-2.1-or-later.txt"
    "glib"          = @("gio-*", "glib-*", "gmodule-*", "gobject-*", "gthread-*"), "$Gtk\share\doc\glib\*.txt"
    "graphene"      = @("graphene-*"), "$PSScriptRoot\licenses\graphene\*"
    "gtk4"          = @("gtk-4-*"), "$Gtk\share\doc\gtk4\COPYING"
    "harfbuzz"      = @("harfbuzz*"), "$Gtk\share\doc\harfbuzz\COPYING"
    "libadwaita"    = @("adwaita-*"), "$Gtk\share\doc\libadwaita\COPYING"
    "libepoxy"      = @("epoxy-*"), "$Gtk\share\doc\libepoxy\COPYING"
    "libffi"        = @("ffi-*"), "$Gtk\share\doc\libffi\LICENSE"
    "libjpeg-turbo" = @("jpeg*"), "$Gtk\share\doc\libjpeg-turbo\LICENSE.md", "$Gtk\share\doc\libjpeg-turbo\README.ijg"
    "libpng"        = @("libpng*"), "$Gtk\share\doc\libpng\LICENSE"
    "ministream"    = @("ministream-*"), "$Gtk\share\doc\ministream\COPYING"
    "pango"         = @("pango*"), "$Gtk\share\doc\pango\COPYING"
    "pcre2"         = @("pcre2-*"), "$PSScriptRoot\licenses\pcre2\*"
    "pixman"        = @("pixman-*"), "$Gtk\share\doc\pixman\COPYING"
    "tiff"          = @("tiff"), "$Gtk\share\doc\tiff\manual\html\_sources\project\license.rst.txt"
    "win-iconv"     = @("iconv"), "$Gtk\share\doc\win-iconv\COPYING"
    "zlib"          = @("zlib*"), "$Gtk\share\doc\zlib\README"
}
$covered = @("vcruntime*", "msvcp*", "concrt*", "vccorlib*") # Visual C++: Microsoft lets apps ship them
$texts = @("uti contains these libraries and icons, each under its own license.")
foreach ($library in $licenses.Keys) {
    $dlls, $files = $licenses[$library]
    $covered += $dlls
    foreach ($file in $files) {
        if (-not (Test-Path $file)) { throw "No license of $library at $file" }
        foreach ($text in Get-Item $file) {
            $texts += "", ("=" * 78), "$library ($($text.Name))", ("=" * 78), "", (Get-Content -Raw $text).Trim()
        }
    }
}
Set-Content -Encoding utf8 "$app\LICENSES-libraries.txt" $texts
foreach ($dll in Get-ChildItem $app -Filter *.dll) {
    if (-not ($covered | Where-Object { $dll.BaseName -like $_ })) { throw "No license for $($dll.Name) in bundle.ps1" }
}

$base = (Resolve-Path $app).Path
Get-ChildItem $app -File | Where-Object Length -gt 1MB | Sort-Object Length -Descending |
    ForEach-Object { Write-Host ("{0,8:N1} MB  {1}" -f ($_.Length / 1MB), $_.Name) }
foreach ($dir in Get-ChildItem -Recurse -Depth 2 -Directory $app) {
    $size = (Get-ChildItem -Recurse $dir.FullName -File | Measure-Object Length -Sum).Sum
    if ($size -gt 1MB) { Write-Host ("{0,8:N1} MB  {1}" -f ($size / 1MB), $dir.FullName.Substring($base.Length)) }
}
foreach ($dir in Get-ChildItem -Recurse -Depth 3 -Directory $app) {
    $count = (Get-ChildItem -Recurse $dir.FullName -File).Count
    if ($count -gt 50) { Write-Host ("{0,8} files  {1}" -f $count, $dir.FullName.Substring($base.Length)) }
}
# Many small files unpack slowly where security software looks at each of them.
$count = (Get-ChildItem -Recurse $app -File).Count
Write-Host "Files: $count"
if ($count -gt 60) { throw "$count files in the bundle: put small ones together, as the icons and licenses" }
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
    # Named: with -NoNewline first, PowerShell takes the hash for the path.
    Set-Content -Path "$zip.sha256" -Value $hash -Encoding ascii -NoNewline
    Write-Host ("Zip: {0} ({1:N1} MB) sha256 {2}" -f $zip, ((Get-Item $zip).Length / 1MB), $hash)
}
New-Zip "uti-$Version-windows-x64-portable.zip"
$parked = Join-Path $Out "data.parked"
Move-Item "$app\data" $parked
New-Zip "uti-$Version-windows-x64.zip"
Move-Item $parked "$app\data"

# The Scoop manifest for the zip without data\.
$hash = Get-Content "$(Join-Path $Out "uti-$Version-windows-x64.zip").sha256"
$manifest = (Get-Content -Raw "$root\packaging\scoop\uti.json").Replace('@VERSION@', $Version).Replace('@SHA256@', $hash)
Set-Content -Path (Join-Path $Out "uti.json") -Value $manifest -Encoding utf8NoBOM -NoNewline
