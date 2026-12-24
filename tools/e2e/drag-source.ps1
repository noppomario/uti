# drag-source.js for Windows: a window with one row per item to drag, offered
# as Explorer and browsers offer them.
param([Parameter(Mandatory)] [string] $ItemsJson, [Parameter(Mandatory)] [string] $Probe)
$ErrorActionPreference = "Stop"
. "$PSScriptRoot/retry.ps1"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
public static class Shell {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHParseDisplayName(string name, IntPtr context, out IntPtr list, uint wanted, out uint found);
    [DllImport("shell32.dll")] static extern uint ILGetSize(IntPtr list);

    // "Shell IDList Array" of files, as Explorer offers them: here the
    // folder they are in is the desktop, an empty list.
    public static MemoryStream Items(string[] paths) {
        var lists = new MemoryStream();
        var data = new BinaryWriter(new MemoryStream());
        int start = 4 * (paths.Length + 2);
        data.Write(paths.Length);
        data.Write(start);
        lists.Write(new byte[2], 0, 2);
        foreach (var path in paths) {
            IntPtr list;
            uint found;
            SHParseDisplayName(path, IntPtr.Zero, out list, 0, out found);
            var bytes = new byte[ILGetSize(list)];
            Marshal.Copy(list, bytes, 0, bytes.Length);
            data.Write(start + (int)lists.Length);
            lists.Write(bytes, 0, bytes.Length);
        }
        data.Write(lists.ToArray());
        return (MemoryStream)data.BaseStream;
    }
}
'@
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
        # The folder without: then its name (FileNameW) is all there is.
        if (-not (Test-Path -PathType Container $files[0])) { $data.SetData("Shell IDList Array", [Shell]::Items($files)) }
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
        param($row, $mouse)
        Retry { [IO.File]::WriteAllText($Probe, "[$($mouse.X), $($row.Top + $mouse.Y)]") }
        if ($mouse.Button -ne "Left") { return }
        Write-Host "drag-begin"
        $effect = $row.DoDragDrop((Get-Data $row.Tag), "Copy, Move")
        Write-Host "drag-end delete=$(($effect -eq 'Move').ToString().ToLower())"
    })
    $form.Controls.Add($row)
    $top += 48
}
$form.Height = $top
[Windows.Forms.Application]::Run($form)
