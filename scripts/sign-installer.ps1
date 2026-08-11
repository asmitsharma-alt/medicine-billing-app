param (
    [Parameter(Mandatory=$true)]
    [string]$InstallerPath,
    [Parameter(Mandatory=$true)]
    [string]$CertPath,
    [Parameter(Mandatory=$true)]
    [string]$CertPassword
)

$ErrorActionPreference = "Stop"

function Write-Color ($text, $color) {
    Write-Host $text -ForegroundColor $color
}

Write-Color "MedFlow Pharmacy - Code Signing Script" "Cyan"

if (-not (Test-Path $InstallerPath)) {
    Write-Color "ERROR: Installer not found at '$InstallerPath'" "Red"
    exit 1
}

if (-not (Test-Path $CertPath)) {
    Write-Color "ERROR: Certificate not found at '$CertPath'" "Red"
    Write-Color "Code signing requires a valid PFX certificate." "Yellow"
    exit 1
}

# Locate signtool.exe (typically in Windows SDK)
$signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object -Descending | Select-Object -First 1
if (-not $signtool) {
    Write-Color "ERROR: signtool.exe not found." "Red"
    Write-Color "Please install the Windows 10/11 SDK." "Yellow"
    exit 1
}

Write-Color "Signing $InstallerPath..." "Yellow"

$timestampServer = "http://timestamp.digicert.com"

# The command to sign
$signtoolArgs = @(
    "sign",
    "/f", $CertPath,
    "/p", $CertPassword,
    "/tr", $timestampServer,
    "/td", "sha256",
    "/fd", "sha256",
    $InstallerPath
)

& $signtool.FullName $signtoolArgs

if ($LASTEXITCODE -eq 0) {
    Write-Color "Successfully signed '$InstallerPath'." "Green"
} else {
    Write-Color "Signing failed with exit code $LASTEXITCODE." "Red"
    exit $LASTEXITCODE
}
