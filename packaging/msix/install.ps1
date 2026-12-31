# Installs a package of pack.ps1 as the Store would, signed with a certificate
# made for this machine alone, and prints its family name. For CI and to try a
# package (as administrator).
#
# Usage: packaging/msix/install.ps1 dist\uti-X.Y.Z-store.msix
param([Parameter(Mandatory)] [string] $Msix)
$ErrorActionPreference = "Stop"
$signtool = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Select-Object -Last 1).FullName
if (-not $signtool) { throw "No signtool.exe: install the Windows SDK" }
[xml] $manifest = Get-Content -Raw "$PSScriptRoot\AppxManifest.xml"
$signed = Join-Path ([IO.Path]::GetTempPath()) "uti-signed.msix"
Copy-Item $Msix $signed

# For signing code, and no authority for other certificates.
$certificate = New-SelfSignedCertificate -Type Custom -Subject $manifest.Package.Identity.Publisher `
    -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
    -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"
$file = Export-Certificate -Cert $certificate -FilePath "$signed.cer"
Import-Certificate $file.FullName -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$output = & $signtool sign /fd SHA256 /sha1 $certificate.Thumbprint $signed
$failed = $LASTEXITCODE -ne 0
# Nobody can sign with it again.
Remove-Item "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -DeleteKey
if ($failed) { throw "signtool failed: $output" }

# PowerShell 7 has these commands only through Windows PowerShell.
Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
Add-AppxPackage $signed
(Get-AppxPackage $manifest.Package.Identity.Name).PackageFamilyName
