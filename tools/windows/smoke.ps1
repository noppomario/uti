# Smoke check of the portable Windows app on a CI desktop: starts it hidden,
# copies texts (the clipboard listener must record them), shows it through a
# second start (single instance) and takes screenshots; then the same with
# Japanese and the dark theme, and with the hotkey instead of double Ctrl
# (synthetic input reaches RegisterHotKey, not the double Ctrl hook).
#
# Usage: tools/windows/smoke.ps1 -App dist\uti -Shots dist\shots
param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Shots
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Keys {
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string title);
    public static bool Exists(string cls) { return FindWindow(cls, null) != IntPtr.Zero; }
}
"@
New-Item -ItemType Directory -Force $Shots | Out-Null
$exe = Resolve-Path "$App\uti.exe"
$data = Join-Path $App "data"
$failed = $false

function Shot([string] $name) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save((Join-Path $Shots "$name.png"))
    # Also a JPEG in the log, for reviewers who cannot download artifacts.
    $jpeg = Join-Path $Shots "$name.jpg"
    $bitmap.Save($jpeg, [System.Drawing.Imaging.ImageFormat]::Jpeg)
    Write-Host "::group::$name.jpg (base64)"
    Write-Host ([Convert]::ToBase64String([IO.File]::ReadAllBytes($jpeg)))
    Write-Host "::endgroup::"
    $g.Dispose(); $bitmap.Dispose()
}

function Start-Uti([string] $log, [string[]] $arguments) {
    $p = @{ FilePath = $exe; PassThru = $true; RedirectStandardError = (Join-Path $Shots "$log.log") }
    if ($arguments) { $p.ArgumentList = $arguments }
    Start-Process @p
}

function Check([bool] $ok, [string] $what) {
    if ($ok) { Write-Host "ok   $what" } else { Write-Host "FAIL $what"; $script:failed = $true }
}

function Run([string] $name, [string] $config, [scriptblock] $show) {
    Get-ChildItem -Path "$data\*" -Exclude README.txt | Remove-Item -Recurse -Force
    if ($config) { Set-Content -Encoding utf8 (Join-Path $data "config.json") $config }
    $started = [DateTime]::Now
    $uti = Start-Uti $name @("--minimized")
    # The hidden window a second start looks for; a cold runner can need long.
    while (-not $uti.HasExited -and ([DateTime]::Now - $started).TotalSeconds -lt 60 -and
        -not [Keys]::Exists("io.github.noppomario.uti.Desktop")) { Start-Sleep -Milliseconds 200 }
    Check (-not $uti.HasExited -and [Keys]::Exists("io.github.noppomario.uti.Desktop")) "$name`: running after start"
    Write-Host ("     first start took about {0:N1} s" -f ([DateTime]::Now - $started).TotalSeconds)
    Start-Sleep 2 # the clipboard listener and the hotkey follow the window
    foreach ($text in "https://github.com/noppomario/uti", "日本語のテキスト（クリップボード）", "cargo build --release") {
        Set-Clipboard -Value $text
        Start-Sleep -Milliseconds 700
    }
    [System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new(240, 160)
    & $show
    Start-Sleep 3
    Shot $name
    $history = Join-Path $data "clipboard.json"
    $saved = if (Test-Path $history) { Get-Content -Raw -Encoding utf8 $history } else { "" }
    Check ($saved -match "cargo build --release" -and $saved -match "日本語") "$name`: clipboard listener recorded the copies"
    Check (-not $uti.HasExited) "$name`: still running"
    if (-not $uti.HasExited) { Stop-Process $uti }
    Start-Sleep 1
}

# Default settings; a second start shows the running uti.
Run "uti-default" "" {
    $second = Start-Uti "uti-default-second" @()
    $second.WaitForExit(10000) | Out-Null
    Check ($second.HasExited) "uti-default: second start exits"
}

# Japanese, dark; the configured hotkey (Ctrl+Alt+U) shows it.
Run "uti-ja-dark-hotkey" '{"language": "ja", "theme": {"color": "dark"}, "hotkey": "Ctrl+Alt+U"}' {
    $down = 0; $up = 2
    foreach ($vk in 0x11, 0x12, 0x55) { [Keys]::keybd_event($vk, 0, $down, [UIntPtr]::Zero) }
    foreach ($vk in 0x55, 0x12, 0x11) { [Keys]::keybd_event($vk, 0, $up, [UIntPtr]::Zero) }
}

Get-ChildItem $Shots -Filter *.log | ForEach-Object {
    Write-Host "== $($_.Name)"
    Get-Content $_.FullName | Select-Object -First 40
}
if ($failed) { exit 1 }
