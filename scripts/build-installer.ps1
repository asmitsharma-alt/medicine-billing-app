param (
    [ValidateSet("nsis", "msi", "all")]
    [string]$Target = "nsis",
    [switch]$Debug,
    [switch]$SkipFrontend,
    [switch]$Clean
)

$ErrorActionPreference = "Stop"

function Write-Color ($text, $color) {
    Write-Host $text -ForegroundColor $color
}

Write-Color "Starting MedFlow Pharmacy Installer Build..." "Cyan"
$startTime = Get-Date

# Prerequisites Check
Write-Color "`nChecking prerequisites..." "Yellow"
$reqs = @("node", "npm", "cargo")
foreach ($req in $reqs) {
    if (-not (Get-Command $req -ErrorAction SilentlyContinue)) {
        Write-Color "ERROR: Required tool '$req' is not installed or not in PATH." "Red"
        exit 1
    }
}
Write-Color "Prerequisites met." "Green"

if ($Clean) {
    Write-Color "`nCleaning previous builds..." "Yellow"
    if (Test-Path "node_modules") { Remove-Item -Recurse -Force "node_modules" }
    if (Test-Path "dist") { Remove-Item -Recurse -Force "dist" }
    if (Test-Path "src-tauri/target") { Remove-Item -Recurse -Force "src-tauri/target" }
    Write-Color "Clean complete." "Green"
}

if (-not $SkipFrontend) {
    Write-Color "`nInstalling npm dependencies..." "Yellow"
    npm install

    Write-Color "`nBuilding frontend..." "Yellow"
    npm run build
} else {
    Write-Color "`nSkipping frontend build (-SkipFrontend specified)..." "Yellow"
}

# Build Tauri App
$tauriArgs = @("tauri", "build")

if ($Target -ne "all") {
    $tauriArgs += "--bundles", $Target
}

if ($Debug) {
    $tauriArgs += "--debug"
}

Write-Color "`nBuilding Tauri installers ($Target)..." "Yellow"
Write-Color "Running: npx $($tauriArgs -join ' ')" "DarkGray"

npx $tauriArgs

if ($LASTEXITCODE -ne 0) {
    Write-Color "ERROR: Tauri build failed." "Red"
    exit $LASTEXITCODE
}

# Display outputs
Write-Color "`nBuild Complete! Analyzing output..." "Green"
$buildType = if ($Debug) { "debug" } else { "release" }
$targetDir = "src-tauri/target/$buildType/bundle"

if (Test-Path $targetDir) {
    if ($Target -in @("nsis", "all")) {
        $nsisPath = Get-ChildItem -Path "$targetDir/nsis/*.exe" -ErrorAction SilentlyContinue
        if ($nsisPath) {
            $size = [math]::Round($nsisPath.Length / 1MB, 2)
            Write-Color "-> NSIS Installer: $($nsisPath.FullName) ($size MB)" "Cyan"
        }
    }
    
    if ($Target -in @("msi", "all")) {
        $msiPath = Get-ChildItem -Path "$targetDir/msi/*.msi" -ErrorAction SilentlyContinue
        if ($msiPath) {
            $size = [math]::Round($msiPath.Length / 1MB, 2)
            Write-Color "-> MSI Installer: $($msiPath.FullName) ($size MB)" "Cyan"
        }
    }
}

$endTime = Get-Date
$duration = $endTime - $startTime
Write-Color "`nTotal build time: $($duration.Minutes)m $($duration.Seconds)s" "Green"
