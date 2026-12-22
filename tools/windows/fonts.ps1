# Temporary: Japanese font candidates side by side in the popup and Settings.
param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Shots
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force $Shots | Out-Null
$exe = Resolve-Path "$App\uti.exe"
$data = Join-Path $App "data"

Write-Host "== Installing Noto Sans JP (per user) and the Japanese supplemental fonts"
$userFonts = "$env:LOCALAPPDATA\Microsoft\Windows\Fonts"
New-Item -ItemType Directory -Force $userFonts | Out-Null
$noto = Join-Path $userFonts "NotoSansJP-VF.ttf"
Invoke-WebRequest "https://github.com/google/fonts/raw/main/ofl/notosansjp/NotoSansJP%5Bwght%5D.ttf" -OutFile $noto
New-ItemProperty -Path "HKCU:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts" -Name "Noto Sans JP (TrueType)" -Value $noto -Force | Out-Null
$job = Start-Job { Add-WindowsCapability -Online -Name "Language.Fonts.Jpan~~~und-JPAN~0.0.1.0" }
if (Wait-Job $job -Timeout 600) { Receive-Job $job | Format-List } else { Write-Host "capability install timed out" }

Write-Host "== OS"
(Get-CimInstance Win32_OperatingSystem) | Format-List Caption, Version, BuildNumber, OSLanguage, MUILanguages
Write-Host "== Japanese-capable fonts (registry)"
foreach ($key in "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts", "HKCU:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts") {
    if (Test-Path $key) {
        (Get-ItemProperty $key).PSObject.Properties |
            Where-Object { $_.Name -match "Yu Goth|Meiryo|Noto|BIZ|YaHei" } |
            ForEach-Object { Write-Host ("{0} = {1}" -f $_.Name, $_.Value) }
    }
}

function Shot([string] $name) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $png = Join-Path $Shots "$name.png"
    $bitmap.Save($png)
    Write-Host "::group::$name.png (base64)"
    Write-Host ([Convert]::ToBase64String([IO.File]::ReadAllBytes($png)))
    Write-Host "::endgroup::"
    $g.Dispose(); $bitmap.Dispose()
}

# name = font|environment variable
$fonts = [ordered]@{
    "current"     = "|"
    "langja"      = "|LANG=ja_JP"
    "pangoja"     = "|PANGO_LANGUAGE=ja"
    "yugothic"    = "Yu Gothic UI 10.5|"
    "yahei"       = "Microsoft YaHei UI 10.5|"
    "meiryoui"    = "Meiryo UI 10.5|"
    "bizud"       = "BIZ UDPGothic 10.5|"
    "notojp"      = "Noto Sans JP 10.5|"
    "segoe-noto"  = "Segoe UI Variable Text,Noto Sans JP 10.5|"
}
foreach ($name in $fonts.Keys) {
    Get-ChildItem -Path "$data\*" -Exclude README.txt | Remove-Item -Recurse -Force
    Set-Content -Encoding utf8 (Join-Path $data "config.json") '{"language": "ja"}'
    $font, $envvar = $fonts[$name] -split "\|"
    foreach ($v in "UTI_FONT", "LANG", "PANGO_LANGUAGE") { Remove-Item "Env:$v" -ErrorAction SilentlyContinue }
    if ($font) { $env:UTI_FONT = $font }
    if ($envvar) { $k, $v = $envvar -split "="; Set-Item "Env:$k" $v }
    $uti = Start-Process -FilePath $exe -ArgumentList "--minimized" -PassThru
    Start-Sleep 6
    foreach ($text in "履歴・スニペット・ランチャー ABC xyz 123", "今日は良い天気です。設定を保存しました。", "直角 骨 写真 化粧 次 海 (字形)") {
        Set-Clipboard -Value $text
        Start-Sleep -Milliseconds 600
    }
    [System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new(240, 160)
    Start-Process -FilePath $exe -Wait
    Start-Sleep 3
    Shot "font-$name"
    if ($name -in "current", "yugothic", "meiryoui", "bizud", "notojp") {
        Start-Process -FilePath $exe -ArgumentList "--settings" -Wait
        Start-Sleep 4
        Shot "font-$name-settings"
    }
    Stop-Process $uti
    Start-Sleep 1
}
