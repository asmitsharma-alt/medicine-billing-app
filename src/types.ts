export type Product = {
  id: number;
  sku: string;
  name: string;
  genericName: string;
  manufacturer: string;
  barcode: string | null;
  hsnCode: string;
  taxRate: number;
  unit: string;
  prescriptionRequired: boolean;
  minStock: number;
  totalStock: number;
  currentStock: number;
  batchStatus: string | null;
  batchId: number | null;
  batchNumber: string | null;
  expiryDate: string | null;
  mrpPaise: number;
  sellingPricePaise: number;
  channel: "RETAIL" | "WHOLESALE";
};

export type CartLine = Product & {
  quantity: number;
  discountPaise: number;
};

export type DashboardData = {
  todaySalesPaise: number;
  invoiceCount: number;
  lowStockCount: number;
  expiringCount: number;
  totalProducts: number;
  recentSales: SaleSummary[];
};

export type SaleSummary = {
  id: number;
  invoiceNumber: string;
  createdAt: string;
  customerName: string;
  totalPaise: number;
  paymentMethod: string;
};

export type SaleResult = {
  saleId: number;
  invoiceNumber: string;
  subtotalPaise: number;
  discountPaise: number;
  taxPaise: number;
  totalPaise: number;
};

export type PaymentInput = {
  method: "CASH" | "UPI" | "CARD" | "CREDIT";
  amountPaise: number;
  reference: string;
};

export type ReceiptData = SaleResult & {
  pharmacyName: string;
  legalName: string;
  businessAddress: string;
  businessPhone: string;
  businessEmail: string;
  drugLicense: string;
  receiptFooter: string;
  paperSize: "80MM" | "A4";
  channel: "RETAIL" | "WHOLESALE";
  customerName: string;
  customerAddress: string;
  customerPhone: string;
  customerLegalName: string;
  customerDrugLicense20b: string;
  customerDrugLicense21b: string;
  customerState: string;
  customerStateCode: string;
  createdAt: string;
  items: {
    productName: string;
    brand: string;
    batchNumber: string;
    expiryDate: string;
    mrpPaise: number;
    quantity: number;
    unitPricePaise: number;
    discountPaise: number;
    lineTotalPaise: number;
  }[];
  payments: PaymentInput[];
};

export type HeldBill = {
  id: number;
  reference: string;
  customerId: number | null;
  customerName: string;
  items: CartLine[];
  createdAt: string;
  channel: "RETAIL" | "WHOLESALE";
};

export type EditableSale = {
  saleId: number;
  invoiceNumber: string;
  customerId: number | null;
  customerName: string;
  channel: "RETAIL" | "WHOLESALE";
  items: CartLine[];
  payments: PaymentInput[];
};

export type Customer = {
  id: number;
  code: string;
  name: string;
  phone: string;
  address: string;
  creditLimitPaise: number;
  outstandingPaise: number;
  customerType: "RETAIL" | "WHOLESALE";
  legalName: string;
  drugLicense20b: string;
  drugLicense21b: string;
  state: string;
  stateCode: string;
};

export type NewCustomer = Omit<Customer, "id" | "outstandingPaise">;

export type CustomerLedgerEntry = {
  id: number;
  entryType: string;
  amountPaise: number;
  reference: string;
  notes: string;
  createdAt: string;
};

export type ReturnableSaleItem = {
  saleItemId: number;
  productName: string;
  batchNumber: string;
  quantity: number;
  returnedQuantity: number;
  unitPricePaise: number;
};

export type ReturnableSale = {
  saleId: number;
  invoiceNumber: string;
  customerName: string;
  createdAt: string;
  totalPaise: number;
  paymentStatus: string;
  items: ReturnableSaleItem[];
};

export type SaleReturnRequest = {
  saleId: number;
  reason: string;
  refundMethod: string;
  items: { saleItemId: number; quantity: number; resalable: boolean }[];
};

export type SaleReturnResult = {
  returnId: number;
  returnNumber: string;
  refundPaise: number;
};

export type AuthUser = {
  token: string;
  userId: number;
  username: string;
  displayName: string;
  role: string;
  permissions: string[];
};

export type UserSummary = {
  id: number;
  username: string;
  displayName: string;
  role: string;
  isActive: boolean;
};

export type AuditEntry = {
  id: number;
  action: string;
  entityType: string;
  entityId: string;
  details: string;
  correlationId: string | null;
  createdAt: string;
};

export type NewUser = {
  username: string;
  displayName: string;
  password: string;
  role: "ADMINISTRATOR" | "PHARMACIST" | "CASHIER";
};

export type BusinessProfile = {
  pharmacyName: string;
  legalName: string;
  address: string;
  phone: string;
  email: string;
  drugLicense: string;
  drugLicenseRetail: string;
  drugLicenseWholesale: string;
  invoicePrefix: string;
  receiptFooter: string;
  paperSize: "80MM" | "A4";
};

export type BackupRecord = {
  id: number;
  fileName: string;
  filePath: string;
  sizeBytes: number;
  status: string;
  createdAt: string;
};

export type ReportData = {
  grossSalesPaise: number;
  returnsPaise: number;
  netSalesPaise: number;
  invoiceCount: number;
  averageBillPaise: number;
  dailySales: { date: string; totalPaise: number; invoices: number }[];
  topProducts: { name: string; quantity: number; totalPaise: number }[];
  paymentBreakdown: { method: string; totalPaise: number }[];
  invoices: SaleSummary[];
};

export type ExpiryBatch = {
  batchId: number;
  productId: number;
  productName: string;
  batchNumber: string;
  expiryDate: string;
  currentStock: number;
  status: string;
  sellingPricePaise: number;
};

export type NewProduct = {
  sku: string;
  name: string;
  genericName: string;
  manufacturer: string;
  barcode: string;
  hsnCode: string;
  taxRate: number;
  unit: string;
  batchNumber: string;
  expiryDate: string;
  quantity: number;
  mrpPaise: number;
  sellingPricePaise: number;
  minStock: number;
  channel: "RETAIL" | "WHOLESALE";
};

export type PurchaseItem = {
  productId: number;
  batchId: number | null;
  batchNumber: string;
  expiryDate: string;
  quantity: number;
  mrpPaise: number;
  purchaseRatePaise: number;
  sellingPricePaise: number;
  discountPaise: number;
  taxRate: number;
  channel: "RETAIL" | "WHOLESALE";
};

export type Supplier = {
  id: number;
  code: string;
  name: string;
  contactPerson: string;
  phone: string;
  gstin: string;
  drugLicense: string;
  outstandingPaise: number;
};

export type NewSupplier = Omit<Supplier, "id" | "outstandingPaise"> & {
  address: string;
};

export type PurchaseLine = {
  productId: number;
  productName: string;
  batchNumber: string;
  expiryDate: string;
  quantity: number;
  freeQuantity: number;
  purchaseRatePaise: number;
  mrpPaise: number;
  sellingPricePaise: number;
  taxRate: number;
  discountPaise: number;
  channel: "RETAIL" | "WHOLESALE";
};

export type PurchaseRequest = {
  supplierId: number;
  supplierInvoiceNumber: string;
  supplierInvoiceDate: string;
  paymentStatus: "PAID" | "CREDIT";
  items: PurchaseLine[];
};

export type PurchaseResult = {
  purchaseId: number;
  purchaseNumber: string;
  subtotalPaise: number;
  discountPaise: number;
  taxPaise: number;
  totalPaise: number;
};

export type TransferStockRequest = {
  fromBatchId: number;
  toBatchId: number;
  quantity: number;
};
