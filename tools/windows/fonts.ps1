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

Write-Host "== OS"
(Get-CimInstance Win32_OperatingSystem) | Format-List Caption, Version, BuildNumber, OSLanguage, MUILanguages
Write-Host "== Japanese-capable fonts (registry)"
foreach ($key in "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts", "HKCU:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts") {
    if (Test-Path $key) {
        (Get-ItemProperty $key).PSObject.Properties |
            Where-Object { $_.Name -match "Yu Goth|Meiryo|Noto|Gothic|Mincho|BIZ|UD |YaHei|Segoe UI Var" } |
            ForEach-Object { Write-Host ("{0} = {1}" -f $_.Name, $_.Value) }
    }
}
Write-Host "== Font files"
Get-ChildItem C:\Windows\Fonts | Where-Object Name -match "yu|meiryo|noto|biz|msgothic|msyh|segui" | ForEach-Object { Write-Host $_.Name }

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

$fonts = [ordered]@{
    "current"  = ""
    "yugothic" = "Segoe UI Variable Text,Yu Gothic UI 10.5"
    "meiryoui" = "Segoe UI Variable Text,Meiryo UI 10.5"
    "meiryo"   = "Segoe UI Variable Text,Meiryo 10.5"
    "notojp"   = "Segoe UI Variable Text,Noto Sans JP 10.5"
    "bizud"    = "Segoe UI Variable Text,BIZ UDPGothic 10.5"
    "yahei"    = "Segoe UI Variable Text,Microsoft YaHei UI 10.5"
    "onlysegoe" = "Segoe UI Variable Text 10.5"
}
foreach ($name in $fonts.Keys) {
    Get-ChildItem -Path "$data\*" -Exclude README.txt | Remove-Item -Recurse -Force
    Set-Content -Encoding utf8 (Join-Path $data "config.json") '{"language": "ja"}'
    if ($fonts[$name]) { $env:UTI_FONT = $fonts[$name] } else { Remove-Item Env:UTI_FONT -ErrorAction SilentlyContinue }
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
    Start-Process -FilePath $exe -ArgumentList "--settings" -Wait
    Start-Sleep 4
    Shot "font-$name-settings"
    Stop-Process $uti
    Start-Sleep 1
}
