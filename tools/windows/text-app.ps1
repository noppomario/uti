# Another app to paste into in smoke.ps1: a window with one text box that has
# the focus. Writes its text to -Out (UTF-8) on every change.
param([Parameter(Mandatory)] [string] $Out)
Add-Type -AssemblyName System.Windows.Forms
$form = [System.Windows.Forms.Form]@{ Text = "uti text app"; StartPosition = "Manual"; Left = 600; Top = 200; Width = 400; Height = 200; TopMost = $true }
$box = [System.Windows.Forms.TextBox]@{ Dock = "Fill"; Multiline = $true }
$box.add_TextChanged({ [IO.File]::WriteAllText($Out, $box.Text) })
$form.Controls.Add($box)
$form.add_Shown({ $form.Activate(); $box.Select(); [IO.File]::WriteAllText($Out, "") })
[System.Windows.Forms.Application]::Run($form)
