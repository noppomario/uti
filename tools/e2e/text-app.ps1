# text-app.js for Windows: a maximized window with one text box that has the
# focus; writes its text, and whether it has the keyboard, to $Out and does what $Out.do asks.
param([Parameter(Mandatory)] [string] $Out)
$ErrorActionPreference = "Stop"
. "$PSScriptRoot/retry.ps1"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Input {
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
}
'@
$form = [Windows.Forms.Form]@{ Text = "text app"; WindowState = "Maximized" }
$box = [Windows.Forms.TextBox]@{ Dock = "Fill"; Multiline = $true; MaxLength = 0 }
$form.Controls.Add($box)
function Save {
    $json = ConvertTo-Json -Compress -InputObject @{ text = $box.Text.Replace("`r`n", "`n"); active = $box.Focused }
    Retry { [IO.File]::WriteAllText($Out, $json) }
}
$box.add_TextChanged({ Save })
$box.add_GotFocus({ Save })
$box.add_LostFocus({ Save })
# The .NET Framework's text box has no Ctrl+A.
$box.add_KeyDown({ if ($_.Control -and $_.KeyCode -eq "A") { $box.SelectAll(); $_.SuppressKeyPress = $true } })
$form.add_Shown({
    # Only who sent the last input may come to the front.
    [Input]::mouse_event(1, 0, 0, 0, [UIntPtr]::Zero)
    $form.Activate()
    $box.Select()
    Save
})
$timer = [Windows.Forms.Timer]@{ Interval = 50 }
$timer.add_Tick({
    if (-not (Test-Path "$Out.do")) { return }
    $ask = Retry { [IO.File]::ReadAllText("$Out.do") } | ConvertFrom-Json
    $has = $ask.PSObject.Properties.Name
    if ($has -contains "text") { $box.Text = $ask.text.Replace("`n", "`r`n") }
    if ($has -contains "secret") {
        $data = [Windows.Forms.DataObject]::new([Windows.Forms.DataFormats]::UnicodeText, $ask.secret)
        $data.SetData("ExcludeClipboardContentFromMonitorProcessing", [IO.MemoryStream]::new([byte[]] (1, 0, 0, 0)))
        [Windows.Forms.Clipboard]::SetDataObject($data, $true)
    }
    if ($has -contains "clear") { [Windows.Forms.Clipboard]::Clear() }
    if ($has -contains "fullscreen") {
        $form.WindowState = "Normal"
        $form.FormBorderStyle = if ($ask.fullscreen) { "None" } else { "Sizable" }
        # Maximized without a border it covers the taskbar.
        $form.WindowState = "Maximized"
    }
    if ($has -contains "stripes") {
        $stripes = [Drawing.Bitmap]::new(20, 20)
        $pen = [Drawing.Graphics]::FromImage($stripes)
        $pen.Clear([Drawing.Color]::White)
        $pen.FillRectangle([Drawing.Brushes]::Black, 0, 0, 20, 10)
        $form.BackgroundImage = $stripes
        $box.Visible = $false
    }
    if ($has -contains "show") {
        $w = $form.ClientSize.Width; $h = $form.ClientSize.Height
        $picture = [Drawing.Bitmap]::new($w, $h)
        $pen = [Drawing.Graphics]::FromImage($picture)
        $x = -300
        foreach ($c in "#1a5fb4", "#62a0ea", "#f6d32d", "#ff7800", "#c01c28", "#813d9c", "#33d17a", "#f6f5f4") {
            $brush = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($c))
            $points = [Drawing.Point[]] @([Drawing.Point]::new($x, 0), [Drawing.Point]::new($x + 300, 0), [Drawing.Point]::new($x + 600, $h), [Drawing.Point]::new($x + 300, $h))
            $pen.FillPolygon($brush, $points)
            $x += 230
        }
        $form.BackgroundImage = $picture
    }
    Retry { [IO.File]::Delete("$Out.do") }
})
$timer.Start()
[Windows.Forms.Application]::Run($form)
