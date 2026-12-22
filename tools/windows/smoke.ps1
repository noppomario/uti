# Smoke check of the portable Windows app on a CI desktop: starts it hidden,
# copies texts (the clipboard listener must record them), shows it through a
# second start (single instance) and takes screenshots; then the same with
# Japanese and the dark theme, and with the hotkey instead of double Ctrl
# (synthetic input reaches RegisterHotKey, not the double Ctrl hook).
#
# The default run also clicks outside the shown window (it must hide) and
# opens Settings through a second start with --settings. Last, a pick is pasted
# into another app (text-app.ps1).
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
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, System.Text.StringBuilder text, int max);
    // Title of the window with the focus.
    public static string Foreground() {
        var title = new System.Text.StringBuilder(200);
        GetWindowText(GetForegroundWindow(), title, title.Capacity);
        return title.ToString();
    }
    // Visible top-level windows of process `pid`.
    public static int VisibleWindows(int pid) {
        int count = 0;
        EnumWindows((h, l) => {
            uint owner;
            GetWindowThreadProcessId(h, out owner);
            if (owner == pid && IsWindowVisible(h)) count++;
            return true;
        }, IntPtr.Zero);
        return count;
    }
}
"@
New-Item -ItemType Directory -Force $Shots | Out-Null
$exe = Resolve-Path "$App\uti.exe"
$data = Join-Path $App "data"
$failed = $false
$env:UTI_DEBUG_KEYS = "1" # the app count, checked below
$env:UTI_DRY_POWER = "1" # a stray Enter must not shut the runner down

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

function Click([int] $x, [int] $y) {
    [System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new($x, $y)
    [Keys]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero)
    [Keys]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
}

# Presses the virtual keys together.
function Press([byte[]] $keys) {
    foreach ($vk in $keys) { [Keys]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($keys)
    foreach ($vk in $keys) { [Keys]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
    Start-Sleep -Milliseconds 300
}

function Settings([string] $name, $uti) {
    $settings = Start-Uti "$name-settings" @("--settings")
    $settings.WaitForExit(10000) | Out-Null
    Start-Sleep 4
    Check ([Keys]::VisibleWindows($uti.Id) -ge 1) "$name`: --settings opens Settings"
    Shot "$name-settings"
}

function Run([string] $name, [string] $config, [scriptblock] $show, [scriptblock] $after) {
    Get-ChildItem -Path "$data\*" -Exclude README.txt | Remove-Item -Recurse -Force
    if ($config) { Set-Content -Encoding utf8 (Join-Path $data "config.json") $config }
    $started = [DateTime]::Now
    $env:UTI_DEBUG_KEYS = if ($name -eq "uti-default") { "1" } else { $null }
    $uti = Start-Uti $name @("--minimized")
    # Ready once its hidden window (clipboard listener, hotkey) exists.
    while (-not $uti.HasExited -and [Keys]::FindWindow("io.github.noppomario.uti.Desktop", "uti") -eq [IntPtr]::Zero -and ([DateTime]::Now - $started).TotalSeconds -lt 60) {
        Start-Sleep -Milliseconds 100
    }
    Write-Host ("     ready after {0:N1} s" -f ([DateTime]::Now - $started).TotalSeconds)
    Start-Sleep 2
    Check (-not $uti.HasExited) "$name`: running after start"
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
    Check ([Keys]::VisibleWindows($uti.Id) -ge 1) "$name`: window shown (in front: $([Keys]::Foreground()))"
    if ($after) { & $after $uti }
    Check (-not $uti.HasExited) "$name`: still running"
    if (-not $uti.HasExited) { Stop-Process $uti }
    Start-Sleep 1
}

# Default settings; a second start shows the running uti.
Run "uti-default" "" {
    $second = Start-Uti "uti-default-second" @()
    $second.WaitForExit(10000) | Out-Null
    Check ($second.HasExited) "uti-default: second start exits"
} {
    param($uti)
    # A click on another window (the runner's console, right of the popup).
    Click 900 400
    Start-Sleep 2
    Check ([Keys]::VisibleWindows($uti.Id) -eq 0) "uti-default: click outside hides the window"
    Settings "uti-default" $uti
    # Launcher tab (two tabs right of Clipboard).
    Write-Host "     launcher: showing"
    $again = Start-Uti "uti-default-third" @()
    $again.WaitForExit(10000) | Out-Null
    Start-Sleep 2
    foreach ($i in 1, 2) {
        [Keys]::keybd_event(0x27, 0, 0, [UIntPtr]::Zero); [Keys]::keybd_event(0x27, 0, 2, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 500
    }
    Start-Sleep 2
    Shot "uti-default-launcher"
    # Never Enter here: a selected power action would act on the runner.
    function Key([byte] $vk) {
        [Keys]::keybd_event($vk, 0, 0, [UIntPtr]::Zero); [Keys]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 300
    }
    foreach ($i in 1..5) { Key 0x26 }  # Up from "Power Off" to "Applications"
    Key 0x27                            # Right opens it
    Start-Sleep 2
    Shot "uti-default-launcher-apps"
    Key 0x27                            # into the first category
    foreach ($i in 1..4) {
        Start-Sleep -Milliseconds 400
        Shot "uti-default-launcher-apps-2-$i"
    }
    Key 0x1B; Key 0x1B; Key 0x1B
    [System.Windows.Forms.SendKeys]::SendWait("note")
    Start-Sleep 2
    Shot "uti-default-launcher-search"
}

# Japanese, dark; the configured hotkey (Ctrl+Alt+U) shows it.
Run "uti-ja-dark-hotkey" '{"language": "ja", "theme": {"color": "dark"}, "hotkey": "Ctrl+Alt+U"}' {
    $down = 0; $up = 2
    foreach ($vk in 0x11, 0x12, 0x55) { [Keys]::keybd_event($vk, 0, $down, [UIntPtr]::Zero) }
    foreach ($vk in 0x55, 0x12, 0x11) { [Keys]::keybd_event($vk, 0, $up, [UIntPtr]::Zero) }
} {
    param($uti)
    Settings "uti-ja-dark-hotkey" $uti
}

# Pick the older copy with the keyboard and paste it into another app.
$pasted = Join-Path $Shots "text-app.txt.tmp"
$textApp = Start-Process pwsh -PassThru -ArgumentList "-NoProfile", "-File", "$PSScriptRoot\text-app.ps1", "-Out", $pasted
Run "uti-paste" "" {
    for ($i = 0; $i -lt 100 -and -not (Test-Path $pasted); $i++) { Start-Sleep -Milliseconds 200 }
    # Its text box, for the focus uti gives back.
    Click 800 300
    [System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new(240, 160)
    Start-Sleep 1
    Write-Host "     in front: $([Keys]::Foreground())"
    (Start-Uti "uti-paste-second" @()).WaitForExit(10000) | Out-Null
} {
    param($uti)
    Press 0x28 # Down
    Press 0x0D # Enter
    Start-Sleep 1
    Check ([Keys]::VisibleWindows($uti.Id) -eq 0) "uti-paste: Enter picks and hides"
    Press 0x11, 0x56 # Ctrl+V
    Start-Sleep 1
    $text = if (Test-Path $pasted) { Get-Content -Raw -Encoding utf8 $pasted } else { "" }
    Check ($text -match "日本語のテキスト") "uti-paste: the pick is pasted in the other app: $text"
    Shot "uti-paste"
}
if (-not $textApp.HasExited) { Stop-Process $textApp }
Remove-Item -ErrorAction SilentlyContinue $pasted

$apps = Select-String -Path (Join-Path $Shots "uti-default.log") -Pattern "^DEBUG apps=(\d+)" | Select-Object -Last 1
$count = if ($apps) { [int] $apps.Matches[0].Groups[1].Value } else { 0 }
Check ($count -gt 0) "the Launcher has the Start menu's apps: $count"

Get-ChildItem $Shots -Filter *.log | ForEach-Object {
    Write-Host "== $($_.Name)"
    Get-Content $_.FullName | Select-Object -First 400
}
if ($failed) { exit 1 }
