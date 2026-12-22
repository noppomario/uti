# drag-source.js for Windows: a window with one row per item to drag, offered
# as Explorer and browsers offer them.
param([Parameter(Mandatory)] [string] $ItemsJson, [Parameter(Mandatory)] [string] $Probe)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = [Windows.Forms.Form]@{
    Text = "drag source"; FormBorderStyle = "None"; StartPosition = "Manual"; Left = 1000; Top = 200; Width = 260
}

function Get-Data($formats) {
    $data = [Windows.Forms.DataObject]::new()
    $uris = @("$($formats.'text/uri-list')" -split "`r`n" | Where-Object { $_ })
    $files = @($uris | Where-Object { $_ -like "file:*" } | ForEach-Object { ([Uri] $_).LocalPath })
    if ($files) {
        $list = [Collections.Specialized.StringCollection]::new()
        $list.AddRange([string[]] $files)
        $data.SetFileDropList($list)
    } elseif ($uris) {
        $bytes = [Text.Encoding]::Unicode.GetBytes("$($uris[0])`0")
        $data.SetData("UniformResourceLocatorW", [IO.MemoryStream]::new($bytes))
    }
    $text = $formats.'text/plain;charset=utf-8'
    if ($text) { $data.SetText($text) }
    $data
}

$top = 0
foreach ($item in (ConvertFrom-Json $ItemsJson)) {
    $row = [Windows.Forms.Label]@{ Text = $item.label; Top = $top; Width = 260; Height = 48; TextAlign = "MiddleCenter"; Tag = $item.formats }
    $row.add_MouseMove({
        param($row, $event)
        [IO.File]::WriteAllText($Probe, "[$($event.X), $($row.Top + $event.Y)]")
        if ($event.Button -ne "Left") { return }
        $effect = $row.DoDragDrop((Get-Data $row.Tag), "Copy, Move")
        Write-Host "drag-end delete=$(($effect -eq 'Move').ToString().ToLower())"
    })
    $form.Controls.Add($row)
    $top += 48
}
$form.Height = $top
[Windows.Forms.Application]::Run($form)
