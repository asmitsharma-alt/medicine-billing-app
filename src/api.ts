import { invoke } from "@tauri-apps/api/core";
import type {
  AuditEntry,
  AuthUser,
  BackupRecord,
  BusinessProfile,
  CartLine,
  Customer,
  CustomerLedgerEntry,
  DashboardData,
  EditableSale,
  ExpiryBatch,
  HeldBill,
  NewCustomer,
  NewProduct,
  NewSupplier,
  NewUser,
  PaymentInput,
  Product,
  PurchaseRequest,
  PurchaseResult,
  ReceiptData,
  ReportData,
  ReturnableSale,
  SaleResult,
  SaleReturnRequest,
  SaleReturnResult,
  Supplier,
  UserSummary,
} from "./types";

const runningInTauri = "__TAURI_INTERNALS__" in window;
let sessionToken = "browser-demo-session";

// Browser preview has no backend to ask, so the demo identity mirrors the ADMINISTRATOR grant
// and every page renders. The real gate only runs under `npm run tauri dev` — test the login
// and permission flow there, never in a plain browser.
const demoPermissions = [
  "audit.view",
  "backup.manage",
  "billing.mode",
  "customers.manage",
  "customers.payment",
  "customers.view",
  "dashboard.view",
  "inventory.adjust",
  "products.manage",
  "products.view",
  "purchases.create",
  "reports.view",
  "sales.create",
  "sales.edit",
  "sales.return",
  "settings.manage",
  "suppliers.manage",
  "suppliers.view",
  "users.manage",
];

// The backend expires idle sessions after 30 minutes (lib.rs session_is_expired). Re-signing in
// silently would defeat the login screen, so expiry is surfaced to the shell instead: it locks
// the UI over the running app, preserving the open cart and any half-filled form, and the
// operator unlocks with their password.
//
// The failed command is deliberately NOT replayed. `finalize_sale` carries a unique
// operation_id and would be rejected rather than duplicated, but the other write paths have not
// been audited for replay safety and a silently re-fired sale is not worth the risk.
const sessionExpired = (error: unknown) => /session .*expired/i.test(String(error));

let onSessionExpired: (() => void) | null = null;
export function setSessionExpiredHandler(handler: (() => void) | null) {
  onSessionExpired = handler;
}

const secureInvoke = async <T>(
  command: string,
  args: Record<string, unknown> = {},
): Promise<T> => {
  try {
    return await invoke<T>(command, { sessionToken, ...args });
  } catch (error) {
    if (sessionExpired(error)) onSessionExpired?.();
    throw error;
  }
};

export async function getAuthStatus(): Promise<{
  setupRequired: boolean;
  hasExistingData: boolean;
}> {
  if (runningInTauri) return invoke("auth_status");
  return { setupRequired: false, hasExistingData: true };
}

export async function setupAdmin(
  username: string,
  displayName: string,
  password: string,
): Promise<AuthUser> {
  const user = runningInTauri
    ? await invoke<AuthUser>("setup_admin", { username, displayName, password })
    : {
        token: "browser-demo-session",
        userId: 1,
        username,
        displayName,
        role: "ADMINISTRATOR",
        permissions: demoPermissions,
      };
  sessionToken = user.token;
  return user;
}

export async function loginByCredentials(username: string, password: string): Promise<AuthUser> {
  const user = runningInTauri
    ? await invoke<AuthUser>("login_by_credentials", { username, password })
    : {
        token: sessionToken,
        userId: 1,
        username: "admin",
        displayName: "Administrator",
        role: "ADMINISTRATOR",
        permissions: demoPermissions,
      };
  sessionToken = user.token;
  return user;
}

export async function logout(): Promise<void> {
  if (runningInTauri) await invoke("logout", { sessionToken });
  sessionToken = "";
}

export async function listUsers(): Promise<UserSummary[]> {
  if (runningInTauri) return secureInvoke("list_users");
  return [
    {
      id: 1,
      username: "admin",
      displayName: "Demo Admin",
      role: "ADMINISTRATOR",
      isActive: true,
    },
  ];
}

export async function createUser(user: NewUser): Promise<number> {
  if (runningInTauri) return secureInvoke("create_user", { user });
  return Date.now();
}

export async function setUserActive(
  userId: number,
  active: boolean,
): Promise<void> {
  if (runningInTauri)
    return secureInvoke("set_user_active", { userId, active });
}

export async function resetUserPassword(
  userId: number,
  newPassword: string,
): Promise<void> {
  if (runningInTauri)
    return secureInvoke("reset_user_password", { userId, newPassword });
}

export async function listAuditLogs(query = ""): Promise<AuditEntry[]> {
  if (runningInTauri) return secureInvoke("list_audit_logs", { query });
  return [];
}

export async function getBusinessProfile(): Promise<BusinessProfile> {
  if (runningInTauri) return secureInvoke("get_business_profile");
  return {
    pharmacyName: "BAMBHOLA MEDICAL",
    legalName: "SUBODH KUMAR SHARMA",
    address:
      "MACHHLI BHAWAN, YASHODA NAGAR, PO-SANHULI, PS-CHITRAGUPAT NAGAR, KHAGARIA, Bihar - 851205",
    phone: "9973727697",
    email: "BAMBHOLAMEDICAL@GMAIL.COM",
    drugLicense: "BR-KHA-191583/84",
    drugLicenseRetail: "BR-KHA-191583/84",
    drugLicenseWholesale: "BR-KHA-191585/86",
    invoicePrefix: "BMB",
    receiptFooter: "Thank you. Get well soon!",
    paperSize: "A4",
  };
}

export async function saveBusinessProfile(
  profile: BusinessProfile,
): Promise<void> {
  if (runningInTauri) return secureInvoke("save_business_profile", { profile });
}

export async function createBackup(): Promise<BackupRecord> {
  if (runningInTauri) return secureInvoke("create_backup");
  return {
    id: Date.now(),
    fileName: "demo-backup.sqlite3",
    filePath: "Demo",
    sizeBytes: 102400,
    status: "VERIFIED",
    createdAt: new Date().toISOString(),
  };
}

export async function listBackups(): Promise<BackupRecord[]> {
  if (runningInTauri) return secureInvoke("list_backups");
  return [];
}

export async function checkDatabaseHealth(): Promise<string> {
  if (runningInTauri) return secureInvoke("database_health");
  return "ok";
}

export async function restoreBackup(backupId: number): Promise<void> {
  if (runningInTauri) return secureInvoke("restore_backup", { backupId });
}

export async function getSalesReport(
  startDate: string,
  endDate: string,
): Promise<ReportData> {
  if (runningInTauri)
    return secureInvoke("get_sales_report", { startDate, endDate });
  return {
    grossSalesPaise: 0,
    returnsPaise: 0,
    netSalesPaise: 0,
    invoiceCount: 0,
    averageBillPaise: 0,
    dailySales: [],
    topProducts: [],
    paymentBreakdown: [],
    invoices: [],
  };
}

export async function listExpiryBatches(days: number): Promise<ExpiryBatch[]> {
  if (runningInTauri) return secureInvoke("list_expiry_batches", { days });
  return [];
}

export async function adjustStock(
  batchId: number,
  delta: number,
  reason: string,
): Promise<void> {
  if (runningInTauri)
    return secureInvoke("adjust_stock", { batchId, delta, reason });
}

export async function exportSalesCsv(
  startDate: string,
  endDate: string,
): Promise<string> {
  if (runningInTauri)
    return secureInvoke("export_sales_csv", { startDate, endDate });
  return "Browser preview does not write files";
}

const demoProducts: Product[] = [
  {
    id: 1,
    sku: "MED-001",
    name: "Dolo 650",
    genericName: "Paracetamol 650mg",
    manufacturer: "Micro Labs",
    barcode: "8901234567001",
    hsnCode: "3004",
    taxRate: 5,
    unit: "STRIP",
    prescriptionRequired: false,
    minStock: 5,
    totalStock: 42,
    currentStock: 42,
    batchStatus: "ACTIVE",
    batchId: 1,
    batchNumber: "DL2408",
    expiryDate: "2027-08-31",
    mrpPaise: 3500,
    sellingPricePaise: 3200,
    channel: "RETAIL",
  },
  {
    id: 2,
    sku: "MED-002",
    name: "Azithral 500",
    genericName: "Azithromycin 500mg",
    manufacturer: "Alembic",
    barcode: "8901234567002",
    hsnCode: "3004",
    taxRate: 12,
    unit: "STRIP",
    prescriptionRequired: true,
    minStock: 5,
    totalStock: 18,
    currentStock: 18,
    batchStatus: "ACTIVE",
    batchId: 2,
    batchNumber: "AZ2502",
    expiryDate: "2027-02-28",
    mrpPaise: 13200,
    sellingPricePaise: 12500,
    channel: "RETAIL",
  },
  {
    id: 3,
    sku: "MED-003",
    name: "Pantocid 40",
    genericName: "Pantoprazole 40mg",
    manufacturer: "Sun Pharma",
    barcode: "8901234567003",
    hsnCode: "3004",
    taxRate: 12,
    unit: "STRIP",
    prescriptionRequired: true,
    minStock: 10,
    totalStock: 7,
    currentStock: 7,
    batchStatus: "ACTIVE",
    batchId: 3,
    batchNumber: "PN2501",
    expiryDate: "2026-12-31",
    mrpPaise: 18200,
    sellingPricePaise: 17000,
    channel: "RETAIL",
  },
];

export async function getDashboard(): Promise<DashboardData> {
  if (runningInTauri) return secureInvoke("get_dashboard");
  return {
    todaySalesPaise: 184250,
    invoiceCount: 12,
    lowStockCount: 1,
    expiringCount: 1,
    totalProducts: demoProducts.length,
    recentSales: [],
  };
}

export async function searchProducts(query: string, channel: "RETAIL" | "WHOLESALE" = "RETAIL"): Promise<Product[]> {
  if (runningInTauri) return secureInvoke("search_products", { query, channel });
  const normalized = query.toLowerCase();
  return demoProducts
    .filter((item) =>
      [item.name, item.genericName, item.barcode ?? "", item.sku].some((value) =>
        value.toLowerCase().includes(normalized),
      ),
    )
    .map((item) => ({ ...item, channel }));
}

export async function listProductBatches(productId: number, channel: "RETAIL" | "WHOLESALE" = "RETAIL"): Promise<Product[]> {
  if (runningInTauri) return secureInvoke("list_product_batches", { productId, channel });
  return demoProducts.filter((item) => item.id === productId).map((item) => ({ ...item, channel }));
}

export async function listProducts(channel?: "RETAIL" | "WHOLESALE"): Promise<Product[]> {
  if (runningInTauri) {
    try {
      return await secureInvoke("list_inventory_products", { channel: channel ?? null });
    } catch (error) {
      const message = String(error).toLowerCase();
      if (!message.includes("list_inventory_products") || !message.includes("not found")) {
        throw error;
      }
      const legacy = await secureInvoke<
        Array<Omit<Product, "minStock" | "totalStock" | "batchStatus" | "channel">>
      >("search_products", { query: "", channel: channel ?? "RETAIL" });
      return legacy.map((product) => ({
        ...product,
        minStock: 5,
        totalStock: product.currentStock,
        batchStatus: product.currentStock > 0 ? "ACTIVE" : "EXHAUSTED",
        channel: channel ?? "RETAIL",
      }));
    }
  }
  return demoProducts.map((item) => ({ ...item, channel: channel ?? "RETAIL" }));
}

export async function createProduct(product: NewProduct): Promise<number> {
  if (runningInTauri) return secureInvoke("create_product", { product });
  return Date.now();
}

export async function updateProduct(
  productId: number,
  batchId: number,
  product: NewProduct,
  expectedStock: number,
): Promise<void> {
  if (runningInTauri)
    return secureInvoke("update_product", {
      productId,
      batchId,
      expectedStock,
      product,
    });
}

export async function finalizeSale(
  lines: CartLine[],
  payments: PaymentInput[],
  customerName: string,
  customerId: number | null,
  channel: "RETAIL" | "WHOLESALE" = "RETAIL",
): Promise<SaleResult> {
  const request = {
    customerName,
    customerId,
    channel,
    payments,
    items: lines.map((line) => ({
      productId: line.id,
      batchId: line.batchId,
      quantity: line.quantity,
      unitPricePaise: line.sellingPricePaise,
      discountPaise: line.discountPaise,
    })),
  };
  if (runningInTauri) return secureInvoke("finalize_sale", { request });
  const subtotalPaise = lines.reduce(
    (sum, line) => sum + line.sellingPricePaise * line.quantity,
    0,
  );
  const discountPaise = lines.reduce(
    (sum, line) => sum + line.discountPaise,
    0,
  );
  const taxPaise = lines.reduce(
    (sum, line) =>
      sum +
      Math.round(
        ((line.sellingPricePaise * line.quantity - line.discountPaise) *
          line.taxRate) /
          (100 + line.taxRate),
      ),
    0,
  );
  return {
    saleId: Date.now(),
    invoiceNumber: `DEMO-${Date.now().toString().slice(-6)}`,
    subtotalPaise,
    discountPaise,
    taxPaise,
    totalPaise: subtotalPaise - discountPaise,
  };
}

export async function getSaleForEdit(saleId: number): Promise<EditableSale> {
  if (runningInTauri) return secureInvoke("get_sale_for_edit", { saleId });
  throw new Error("Previous bill editing is available in the desktop app.");
}

export async function updateSale(
  saleId: number,
  lines: CartLine[],
  payments: PaymentInput[],
  customerName: string,
  customerId: number | null,
): Promise<SaleResult> {
  // channel is read from the invoice itself in update_sale_inner, not sent by the client
  const request = {
    customerName,
    customerId,
    channel: "RETAIL" as const, // placeholder; backend overwrites with sales.channel
    payments,
    items: lines.map((line) => ({
      productId: line.id,
      batchId: line.batchId,
      quantity: line.quantity,
      unitPricePaise: line.sellingPricePaise,
      discountPaise: line.discountPaise,
    })),
  };
  if (runningInTauri) return secureInvoke("update_sale", { saleId, request });
  throw new Error("Previous bill editing is available in the desktop app.");
}

export async function holdSale(
  reference: string,
  customerId: number | null,
  customerName: string,
  items: CartLine[],
  channel: "RETAIL" | "WHOLESALE",
): Promise<number> {
  if (runningInTauri)
    return secureInvoke("hold_sale", {
      reference,
      customerId,
      customerName,
      items,
      channel,
    });
  return Date.now();
}

export async function listHeldSales(): Promise<HeldBill[]> {
  if (runningInTauri) return secureInvoke("list_held_sales");
  return [];
}

export async function deleteHeldSale(heldId: number): Promise<void> {
  if (runningInTauri) return secureInvoke("delete_held_sale", { heldId });
}

export async function getSaleReceipt(saleId: number): Promise<ReceiptData> {
  if (runningInTauri) return secureInvoke("get_sale_receipt", { saleId });
  throw new Error("Receipt reprint is available in the desktop app.");
}

export async function getBillingMode(): Promise<{
  mode: "RETAIL" | "WHOLESALE";
  retailLicense: string;
  wholesaleLicense: string;
}> {
  if (runningInTauri) return secureInvoke("get_billing_mode");
  return { mode: "RETAIL", retailLicense: "BR-KHA-191583/84", wholesaleLicense: "BR-KHA-191585/86" };
}

export async function setBillingMode(mode: "RETAIL" | "WHOLESALE"): Promise<void> {
  if (runningInTauri) return secureInvoke("set_billing_mode", { mode });
}

export async function listCustomers(): Promise<Customer[]> {
  if (runningInTauri) return secureInvoke("list_customers");
  return [
    {
      id: 1,
      code: "CUS-001",
      name: "Anita Sharma",
      phone: "9876501234",
      address: "",
      creditLimitPaise: 500000,
      outstandingPaise: 12500,
      customerType: "RETAIL",
      legalName: "",
      drugLicense20b: "",
      drugLicense21b: "",
      state: "",
      stateCode: "",
    },
  ];
}

export async function createCustomer(customer: NewCustomer): Promise<number> {
  if (runningInTauri) return secureInvoke("create_customer", { customer });
  return Date.now();
}

export async function updateCustomer(customerId: number, customer: NewCustomer): Promise<void> {
  if (runningInTauri) return secureInvoke("update_customer", { customerId, customer });
}

export async function getCustomerLedger(
  customerId: number,
): Promise<CustomerLedgerEntry[]> {
  if (runningInTauri)
    return secureInvoke("get_customer_ledger", { customerId });
  return [];
}

export async function recordCustomerPayment(
  customerId: number,
  amountPaise: number,
  method: string,
  reference: string,
): Promise<void> {
  if (runningInTauri)
    return secureInvoke("record_customer_payment", {
      customerId,
      amountPaise,
      method,
      reference,
    });
}

export async function listReturnableSales(
  query: string,
): Promise<ReturnableSale[]> {
  if (runningInTauri) return secureInvoke("list_returnable_sales", { query });
  return [];
}

export async function processSaleReturn(
  request: SaleReturnRequest,
): Promise<SaleReturnResult> {
  if (runningInTauri) return secureInvoke("process_sale_return", { request });
  return {
    returnId: Date.now(),
    returnNumber: `DEMO-R-${Date.now().toString().slice(-6)}`,
    refundPaise: 0,
  };
}

export async function listSuppliers(): Promise<Supplier[]> {
  if (runningInTauri) return secureInvoke("list_suppliers");
  return [
    {
      id: 1,
      code: "SUP-001",
      name: "Wellness Distributors",
      contactPerson: "Raj Mehta",
      phone: "9876543210",
      gstin: "27AAAAA0000A1Z5",
      drugLicense: "MH-DL-12345",
      outstandingPaise: 0,
    },
  ];
}

export async function createSupplier(supplier: NewSupplier): Promise<number> {
  if (runningInTauri) return secureInvoke("create_supplier", { supplier });
  return Date.now();
}

export async function postPurchase(
  request: PurchaseRequest,
): Promise<PurchaseResult> {
  if (runningInTauri) return secureInvoke("post_purchase", { request });
  const subtotalPaise = request.items.reduce(
    (sum, item) => sum + Math.round(item.purchaseRatePaise * item.quantity),
    0,
  );
  const discountPaise = request.items.reduce(
    (sum, item) => sum + item.discountPaise,
    0,
  );
  const taxPaise = request.items.reduce(
    (sum, item) =>
      sum +
      Math.round(
        ((item.purchaseRatePaise * item.quantity - item.discountPaise) *
          item.taxRate) /
          100,
      ),
    0,
  );
  return {
    purchaseId: Date.now(),
    purchaseNumber: `DEMO-P-${Date.now().toString().slice(-6)}`,
    subtotalPaise,
    discountPaise,
    taxPaise,
    totalPaise: subtotalPaise - discountPaise + taxPaise,
  };
}

export async function transferStock(
  batchId: number,
  quantity: number,
  toChannel: "RETAIL" | "WHOLESALE",
  reason: string,
): Promise<void> {
  if (runningInTauri)
    return secureInvoke("transfer_stock", { batchId, quantity, toChannel, reason });
}
