# Temporary: the chosen UI font without and with Noto Sans JP installed.
param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Shots
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force $Shots | Out-Null
$exe = Resolve-Path "$App\uti.exe"
$data = Join-Path $App "data"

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

function Run([string] $name) {
    Get-ChildItem -Path "$data\*" -Exclude README.txt | Remove-Item -Recurse -Force
    Set-Content -Encoding utf8 (Join-Path $data "config.json") '{"language": "ja"}'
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

Run "without-noto"
$userFonts = "$env:LOCALAPPDATA\Microsoft\Windows\Fonts"
New-Item -ItemType Directory -Force $userFonts | Out-Null
$noto = Join-Path $userFonts "NotoSansJP-VF.ttf"
Invoke-WebRequest "https://github.com/google/fonts/raw/main/ofl/notosansjp/NotoSansJP%5Bwght%5D.ttf" -OutFile $noto
New-ItemProperty -Path "HKCU:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts" -Name "Noto Sans JP (TrueType)" -Value $noto -Force | Out-Null
Run "with-noto"
