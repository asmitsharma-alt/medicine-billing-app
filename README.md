# 🏥 MedFlow Pharmacy — Medical Billing & Inventory Management Desktop App

**MedFlow Pharmacy** is a high-performance, offline-first, desktop Point of Sale (POS) and inventory management system specifically built for retail pharmacies, medical stores, wholesale distributors, and clinics. 

Built using **React 19**, **Tauri v2**, **Rust**, and **SQLite3**, MedFlow offers lightning-fast billing, batch-level inventory tracking with expiry monitoring, customer credit ledgers, supplier purchase tracking, and GST/Tax-compliant invoice generation.

---

## 🌟 Key Features

### ⚡ Point of Sale (POS) & Fast Billing
- **Instant Search:** Search medicines by Name, Brand, Generic Name, SKU, or direct Barcode scanning.
- **Multi-Channel Billing:** Toggle seamlessly between **Retail** and **Wholesale** pricing/tax rules.
- **Held Bills:** Hold incomplete transactions and resume them anytime without losing active cart items.
- **Flexible Payments:** Support for single or split payments across **Cash**, **UPI**, **Card**, and **Customer Credit**.
- **Invoice Printing:** Instant generation of **80mm Thermal Receipts** and **A4 Detailed Invoices** complete with Drug License details (20B/21B) and tax breakdowns.

### 📦 Inventory & Expiry Management
- **Batch-Wise Stock:** Track individual batches with distinct expiry dates, MRP, and selling prices.
- **Expiry Alerts:** Automated dashboard highlights for medicines expiring within 30, 60, or 90 days.
- **Low Stock Warnings:** Notifications when inventory drops below configured safety levels.
- **Paise Precision:** Financial calculations stored in integer Paise to guarantee zero floating-point rounding errors.

### 🤝 Supplier & Purchase Inwarding
- **Supplier Ledger:** Record supplier GSTIN, Drug License credentials, and track unpaid balances.
- **Inward Stocking:** Purchase entry workflow supporting free scheme quantities, batch creation, and purchase rates.

### 👤 Customer Credit Ledger & CRM
- **Credit Limit Enforcement:** Prevent sales beyond defined customer credit caps.
- **Ledger Tracking:** History of customer payments, bill credits, and outstanding dues.
- **Wholesale Support:** Store customer Drug License 20B/21B numbers and State GST codes for B2B billing.

### 🔄 Sales Returns & Refunds
- **Itemized Returns:** Process partial or complete invoice returns with resalable vs. damaged stock inspection.
- **Automated Restocking:** Resalable returned items automatically update batch inventory levels.

### 🔒 Security & Role-Based Access Control (RBAC)
- **Roles:** Administrator, Pharmacist, and Cashier permissions.
- **Audit Logs:** Full logging of sensitive actions (returns, bill edits, stock adjustments) with user attribution.

### 💾 Backup & Data Privacy
- **100% Offline-First:** Runs locally on your machine with no external internet requirement or monthly cloud subscriptions.
- **SQLite Database:** Fast, local, single-file database with built-in backup and restore functionality.

---

## 🛠️ Tech Stack & Architecture

- **Frontend:** React 19, TypeScript, Vite, Custom CSS Design System, Lucide Icons
- **Desktop Framework:** Tauri v2 (Rust-powered lightweight webview wrapper)
- **Database:** SQLite3 (embedded via Tauri Rust native commands)
- **Installers:** NSIS (`.exe`) and WiX Toolset (`.msi`)

---

## 🚀 How to Build & Run from Scratch

Follow these instructions to set up the development environment, run the app locally, and build installer packages from scratch.

### 📋 Prerequisites

Ensure your development environment has the following installed:

1. **Node.js** (v18.0.0 or higher) & **npm**
   - Verify: `node -v` and `npm -v`
2. **Rust Toolchain** (stable version 1.80+)
   - Install from [rustup.rs](https://rustup.rs/)
   - Verify: `rustc --version` and `cargo --version`
3. **C++ Build Tools** (Windows)
   - Install **Visual Studio Build Tools 2022** with the **"Desktop development with C++"** workload selected.
4. **WebView2 Runtime** (Pre-installed on Windows 10 & 11)

---

### Step 1: Clone the Repository

```bash
git clone https://github.com/asmitsharma-alt/medicine-billing-app.git
cd medicine-billing-app
```

---

### Step 2: Install Node Dependencies

```bash
npm install
```

---

### Step 3: Run in Development Mode

To launch the desktop application in live development mode (with Hot Module Replacement):

```bash
npm run dev
```

*In a separate terminal (or run Tauri CLI directly):*
```bash
npm run tauri dev
```
*(Tauri will automatically start Vite and launch the native desktop application window).*

---

### Step 4: Build Production Installers from Scratch

You can build production-ready Windows installers using `npm` scripts or the included PowerShell automation script.

#### Using npm Scripts:
```bash
# Build default NSIS setup (.exe)
npm run build:nsis

# Build WiX Enterprise installer (.msi)
npm run build:msi

# Build both NSIS and MSI installers
npm run build:installer

# Build debug binaries (un-optimized for troubleshooting)
npm run build:debug
```

#### Using the PowerShell Automation Script:
```powershell
# Build NSIS installer
./scripts/build-installer.ps1

# Build all formats (NSIS + MSI)
./scripts/build-installer.ps1 -Target all

# Perform a clean build (removes build cache first)
./scripts/build-installer.ps1 -Clean
```

---

### Step 5: Locate Built Installers

Once the build completes successfully, installer packages are generated in:

- **NSIS Setup Installer (`.exe`):**
  `src-tauri/target/release/bundle/nsis/MedFlow Pharmacy_0.1.0_x64-setup.exe`
- **WiX Installer (`.msi`):**
  `src-tauri/target/release/bundle/msi/MedFlow Pharmacy_0.1.0_x64_en-US.msi`

---

## 📁 Project Structure

```
medicine-billing-app/
├── .github/workflows/       # GitHub Actions CI/CD workflow for automated releases
├── scripts/                 # Automation & helper scripts (installer, migration, signing)
├── src/                     # React 19 Frontend App
│   ├── App.tsx              # Main UI layout & routing component
│   ├── api.ts               # IPC Bridge connecting React to Rust backend
│   ├── types.ts             # TypeScript interface definitions
│   ├── ErrorBoundary.tsx    # React error boundary UI component
│   └── styles.css           # Custom CSS design system tokens & styling
├── src-tauri/               # Tauri Rust Backend Application
│   ├── src/                 # Rust application entry point & IPC command handlers
│   ├── capabilities/        # Tauri security capabilities & permissions
│   ├── icons/               # Application desktop icons (.ico, .png)
│   ├── Cargo.toml           # Rust dependencies & crate settings
│   └── tauri.conf.json      # Tauri app metadata, window settings, and bundle configuration
├── package.json             # Node.js dependencies and script definitions
├── PACKAGING.md             # In-depth guide on packaging and code signing
└── README.md                # Project documentation
```

---

## 🏷️ GitHub Releases & CI/CD

This repository includes a GitHub Actions workflow `.github/workflows/build-installer.yml`. When a new tag (e.g., `v0.1.0`) is pushed to GitHub, the workflow automatically builds both `.exe` and `.msi` installers on a Windows runner and attaches them directly to the GitHub Release page.

Download pre-built setup files from the [Releases Page](https://github.com/asmitsharma-alt/medicine-billing-app/releases).

---

## 📄 License

This project is licensed under the [MIT License](LICENSE).
