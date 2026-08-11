# MedFlow Pharmacy Packaging & Deployment

This document covers how to build, test, and release MedFlow Pharmacy installers.

## Prerequisites
Ensure your build environment has:
- **Node.js** (v18+) and npm
- **Rust** (stable, v1.80+) and Cargo
- **Tauri CLI** (`npm i -D @tauri-apps/cli`)
- **Visual Studio Build Tools** (C++ workload) for Windows targeting

## Quick Start
To build the default (NSIS) installer for production:
```powershell
./scripts/build-installer.ps1
```

## Build Targets
The application is configured to build for two Windows package formats:
- **NSIS** (`.exe`): The default. Highly compressed, offers per-user or per-machine installation.
- **WiX/MSI** (`.msi`): Recommended for enterprise deployments requiring Group Policy rollouts.

### Using npm scripts directly
```bash
# Build NSIS installer
npm run build:nsis

# Build MSI installer
npm run build:msi

# Build both installers
npm run build:installer

# Build without optimization (for debugging installer issues)
npm run build:debug
```

### Using the PowerShell automation script
```powershell
# Build only MSI
./scripts/build-installer.ps1 -Target msi

# Build all formats
./scripts/build-installer.ps1 -Target all

# Perform a clean build
./scripts/build-installer.ps1 -Clean

# Skip frontend build if no React changes were made
./scripts/build-installer.ps1 -SkipFrontend
```

## Output Locations
Generated installers are placed in:
- **NSIS**: `src-tauri/target/release/bundle/nsis/`
- **MSI**: `src-tauri/target/release/bundle/msi/`
*(Replace `release` with `debug` if using the `-Debug` switch)*

## Code Signing
To avoid SmartScreen warnings, production binaries must be signed with a valid Authenticode certificate.

1. Obtain a `.pfx` code signing certificate.
2. Run the signing script:
```powershell
./scripts/sign-installer.ps1 -InstallerPath "src-tauri/target/release/bundle/nsis/MedFlow Pharmacy_0.1.0_x64-setup.exe" -CertPath "C:\path\to\cert.pfx" -CertPassword "YourSecurePassword"
```

## Custom Branding
- **App Icon**: Replace `src-tauri/icons/icon.ico`. (PNGs can also be dropped into the `icons` directory and processed via Tauri's icon generator).
- **Installer Images**: (NSIS only) 
  - **Header Image**: `src-tauri/nsis/header.bmp` (150x57)
  - **Sidebar Image**: `src-tauri/nsis/sidebar.bmp` (164x314)
  *(Uncomment these paths in `tauri.conf.json` under `bundle.windows.nsis` when images are ready).*

## Version Bumping
Before creating a new release:
1. Update `"version"` in `package.json`
2. Update `"version"` in `src-tauri/tauri.conf.json`
3. Commit and tag the release (`git tag vX.Y.Z`).

## CI/CD Integration
A GitHub Actions workflow is provided in `.github/workflows/build-installer.yml`. It automatically builds both NSIS and MSI packages and attaches them to GitHub Releases when a new `v*` tag is pushed.

## Troubleshooting
- **Missing WiX Toolset error**: If building MSI fails, Tauri will attempt to automatically download WiX. If it fails, install [WiX Toolset v3](https://wixtoolset.org/) manually.
- **WebView2 errors**: The NSIS installer is configured to automatically download the WebView2 bootstrapper if the client machine does not have it. Ensure you test on a clean VM.
