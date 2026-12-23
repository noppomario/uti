# Installs or updates uti for the current user (no admin rights): the latest
# release into %LOCALAPPDATA%\Programs\uti and a Start menu entry. Settings and
# history are in %APPDATA%\uti.
#
# Env: UTI_MANIFEST (URL of the release's uti.json).

# A function, so that an incomplete download runs nothing. Errors are thrown:
# `exit` would close the terminal that runs this through iex.
function Install-Uti {
    $ErrorActionPreference = "Stop"
    $ProgressPreference = "SilentlyContinue" # its progress bar slows Windows PowerShell down
    if (-not [Environment]::Is64BitOperatingSystem) { throw "uti needs 64-bit Windows" }
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $manifestUrl = $env:UTI_MANIFEST
    if (-not $manifestUrl) { $manifestUrl = "https://github.com/noppomario/uti/releases/latest/download/uti.json" }
    $dir = Join-Path $env:LOCALAPPDATA "Programs\uti"
    $exe = Join-Path $dir "uti.exe"
    $old = "$dir.old"
    if ((Test-Path $dir) -and -not (Test-Path $exe)) { throw "$dir exists, but is not uti: move it away first" }

    # Next to the target, so that moving it there is only a rename.
    $temp = "$dir.new"
    if (Test-Path $temp) { Remove-Item -Recurse -Force $temp }
    New-Item -ItemType Directory -Force $temp | Out-Null
    try {
        Invoke-WebRequest -UseBasicParsing $manifestUrl -OutFile "$temp\uti.json"
        $manifest = Get-Content -Raw "$temp\uti.json" | ConvertFrom-Json
        $package = $manifest.architecture."64bit"
        Write-Host "Downloading uti $($manifest.version)."
        Invoke-WebRequest -UseBasicParsing $package.url -OutFile "$temp\uti.zip"
        if ((Get-FileHash -Algorithm SHA256 "$temp\uti.zip").Hash -ne $package.hash) {
            throw "the download is damaged (wrong SHA-256): try again"
        }
        Expand-Archive "$temp\uti.zip" $temp

        Write-Host "Installing into $dir."
        $running = @(Get-Process uti -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe })
        if ($running) {
            $running | Stop-Process -Force
            $running | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
        }
        if (Test-Path $old) { Remove-Item -Recurse -Force $old }
        if (Test-Path $dir) { Move-Item $dir $old }
        try {
            Move-Item "$temp\uti" $dir
            # Settings next to the exe, if the user keeps them there.
            if (Test-Path "$old\data") { Copy-Item -Recurse "$old\data" $dir }
        } catch {
            if (Test-Path $old) {
                if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
                Move-Item $old $dir
            }
            throw
        }
        if (Test-Path $old) { Remove-Item -Recurse -Force $old }
    } finally {
        Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    }

    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath("Programs")) "uti.lnk"))
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $dir
    $shortcut.Save()

    Start-Process $exe
    Write-Host "Done. uti $($manifest.version) is running and in the Start menu: press Ctrl twice."
}

Install-Uti
