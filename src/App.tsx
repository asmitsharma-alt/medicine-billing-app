import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowLeftRight,
  BarChart3,
  Boxes,
  ChevronRight,
  CircleDollarSign,
  ClipboardPlus,
  Database,
  LayoutDashboard,
  Menu,
  PackagePlus,
  Pencil,
  Pill,
  Plus,
  ReceiptIndianRupee,
  Search,
  Download,
  FileDown,
  LockKeyhole,
  LogOut,
  Save,
  Settings,
  ShieldCheck,
  ShoppingCart,
  SlidersHorizontal,
  Trash2,
  Truck,
  Users,
  X,
} from "lucide-react";
import {
  adjustStock,
  checkDatabaseHealth,
  createBackup,
  createCustomer,
  createProduct,
  createSupplier,
  createUser,
  deleteHeldSale,
  exportSalesCsv,
  finalizeSale,
  getAuthStatus,
  setSessionExpiredHandler,
  getBillingMode,
  setBillingMode,
  getBusinessProfile,
  getCustomerLedger,
  getDashboard,
  getSaleForEdit,
  getSaleReceipt,
  getSalesReport,
  holdSale,
  listAuditLogs,
  listBackups,
  listCustomers,
  listExpiryBatches,
  listHeldSales,
  listProductBatches,
  listProducts,
  listReturnableSales,
  listSuppliers,
  listUsers,
  loginByCredentials,
  logout,
  postPurchase,
  processSaleReturn,
  recordCustomerPayment,
  resetUserPassword,
  restoreBackup,
  saveBusinessProfile,
  searchProducts,
  setUserActive,
  setupAdmin,
  transferStock,
  updateCustomer,
  updateProduct,
  updateSale,
} from "./api";
import type {
  AuditEntry,
  AuthUser,
  BackupRecord,
  BusinessProfile,
  CartLine,
  Customer,
  CustomerLedgerEntry,
  DashboardData,
  ExpiryBatch,
  HeldBill,
  NewCustomer,
  NewProduct,
  NewSupplier,
  NewUser,
  PaymentInput,
  Product,
  PurchaseLine,
  PurchaseResult,
  ReceiptData,
  ReportData,
  ReturnableSale,
  SaleReturnResult,
  Supplier,
  UserSummary,
} from "./types";
import {
  expiryTone,
  isoDate,
  money,
  rupeesToPaise,
  shortDate,
  toQuantity,
  toRate,
} from "./utils";
import ErrorBoundary from "./ErrorBoundary";

type Page =
  | "dashboard"
  | "pos"
  | "inventory"
  | "purchases"
  | "stock-transfer"
  | "customers"
  | "reports"
  | "settings";

// Each page names the permission its own commands demand, so the sidebar and the backend read
// from one list instead of two that drift apart.
const nav = [
  { id: "dashboard" as const, label: "Dashboard", icon: LayoutDashboard, perm: "dashboard.view" },
  { id: "pos" as const, label: "New sale", icon: ShoppingCart, perm: "sales.create" },
  { id: "inventory" as const, label: "Inventory", icon: Boxes, perm: "products.view" },
  { id: "purchases" as const, label: "Purchases", icon: Truck, perm: "purchases.create" },
  { id: "stock-transfer" as const, label: "Stock Transfer", icon: ArrowLeftRight, perm: "purchases.create" },
  { id: "customers" as const, label: "Customers", icon: Users, perm: "customers.view" },
  { id: "reports" as const, label: "Reports", icon: BarChart3, perm: "reports.view" },
  { id: "settings" as const, label: "Settings", icon: Settings, perm: "settings.manage" },
];

const emptyProduct: NewProduct = {
  sku: "",
  name: "",
  genericName: "",
  manufacturer: "",
  barcode: "",
  hsnCode: "3004",
  taxRate: 12,
  unit: "STRIP",
  batchNumber: "",
  expiryDate: "",
  quantity: 0,
  mrpPaise: 0,
  sellingPricePaise: 0,
  minStock: 5,
  channel: "RETAIL",
};

function PharmacyApp({
  user,
  onLock,
  onSignOut,
}: {
  user: AuthUser;
  onLock: () => void;
  onSignOut: () => void;
}) {
  const [page, setPage] = useState<Page>("dashboard");
  const [mobileNav, setMobileNav] = useState(false);
  const [dashboard, setDashboard] = useState<DashboardData | null>(null);
  const [products, setProducts] = useState<Product[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [editSaleId, setEditSaleId] = useState<number | null>(null);
  const todayLabel = useMemo(
    () =>
      new Intl.DateTimeFormat("en-IN", {
        weekday: "long",
        day: "numeric",
        month: "long",
        year: "numeric",
      }).format(new Date()),
    [],
  );
  // role_permissions is the boundary the backend actually enforces. Gating here on the caller's
  // real grants instead of a role string removes the second, drifting copy of that table.
  const visibleNav = nav.filter((item) => user.permissions.includes(item.perm));
  const visiblePages = visibleNav.map((item) => item.id);
  const canEditSale = user.permissions.includes("sales.edit");

  const refresh = async () => {
    try {
      setError(null);
      const [dashboardData, productData] = await Promise.all([
        getDashboard(),
        listProducts(),
      ]);
      setDashboard(dashboardData);
      setProducts(productData);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  useEffect(() => {
    void refresh();
  }, []);
  // Overlays are plain divs, so the tab order still runs through the counter controls
  // hidden behind them and closing one drops focus to <body>. Driven off the shared
  // .modal-backdrop wrapper rather than threaded through every dialog as props.
  useEffect(() => {
    let opener: HTMLElement | null = null;
    let current: HTMLElement | null = null;
    const topLayer = () => {
      const layers = document.querySelectorAll<HTMLElement>(".modal-backdrop");
      return layers.length ? layers[layers.length - 1] : null;
    };
    const stopsIn = (root: HTMLElement) =>
      Array.from(
        root.querySelectorAll<HTMLElement>(
          'a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])',
        ),
      ).filter((node) => node.getClientRects().length > 0);
    // Recorded before the overlay mounts: by the time the observer runs React has already
    // applied autoFocus, so reading activeElement there would capture a node inside the
    // dialog and restore focus to something detached.
    const trackOpener = (event: FocusEvent) => {
      const node = event.target as HTMLElement | null;
      if (node && !node.closest(".modal-backdrop")) opener = node;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      const root = topLayer();
      if (!root) return;
      if (event.key === "Escape") {
        // Left unmarked, a dialog keeps whatever Escape handling it already has.
        const closer = root.querySelector<HTMLElement>("[data-modal-close]");
        if (closer) {
          event.preventDefault();
          event.stopPropagation();
          closer.click();
        }
        return;
      }
      if (event.key !== "Tab") return;
      const stops = stopsIn(root);
      if (!stops.length) return;
      const first = stops[0];
      const last = stops[stops.length - 1];
      const active = document.activeElement as HTMLElement | null;
      if (event.shiftKey && (active === first || !root.contains(active))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (active === last || !root.contains(active))) {
        event.preventDefault();
        first.focus();
      }
    };
    const observer = new MutationObserver(() => {
      const root = topLayer();
      if (root === current) return;
      current = root;
      if (root) {
        if (!root.contains(document.activeElement)) stopsIn(root)[0]?.focus();
        return;
      }
      // Only reclaim focus if nothing else already took it, so a close handler that
      // deliberately focuses the search box afterwards is not fought over.
      if (opener?.isConnected && document.activeElement === document.body)
        opener.focus();
      opener = null;
    });
    observer.observe(document.body, { childList: true, subtree: true });
    document.addEventListener("focusin", trackOpener, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      observer.disconnect();
      document.removeEventListener("focusin", trackOpener, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, []);

  return (
    <div className="app-shell">
      <aside className={`sidebar ${mobileNav ? "open" : ""}`}>
        <div className="brand">
          <span className="brand-mark">
            <Pill size={22} />
          </span>
          <span>
            <b>MedFlow</b>
            <small>Pharmacy OS</small>
          </span>
        </div>
        <button
          className="mobile-close"
          onClick={() => setMobileNav(false)}
          aria-label="Close menu"
        >
          <X />
        </button>
        <nav>
          <p className="nav-label">Workspace</p>
          {visibleNav.map((item) => (
            <button
              key={item.id}
              className={page === item.id ? "active" : ""}
              onClick={() => {
                setPage(item.id);
                setMobileNav(false);
              }}
            >
              <item.icon size={19} />
              <span>{item.label}</span>
              {page === item.id && (
                <ChevronRight size={15} className="nav-arrow" />
              )}
            </button>
          ))}
        </nav>
        <div className="sidebar-foot">
          <span className="status-dot" />
          <div>
            <b>Local database</b>
            <small>Offline & protected</small>
          </div>
        </div>
      </aside>
      {mobileNav && (
        <button
          className="nav-scrim"
          onClick={() => setMobileNav(false)}
          aria-label="Close navigation"
        />
      )}
      <main>
        <header className="topbar">
          <button
            className="menu-button"
            onClick={() => setMobileNav(true)}
            aria-label="Open navigation"
          >
            <Menu />
          </button>
          <div className="top-title">
            <b>{visibleNav.find((item) => item.id === page)?.label}</b>
            <span>{todayLabel}</span>
          </div>
          <div className="top-actions">
            <div className="user-avatar">
              {user.displayName.slice(0, 2).toUpperCase()}
            </div>
            <div className="user-copy">
              <b>{user.displayName}</b>
              <span>{user.role.replaceAll("_", " ")}</span>
            </div>
            {/* Lock is what someone actually uses when stepping away: it covers the screen
                without unmounting the app, so the open bill survives. Sign out ends the
                session so the next person is recorded as themselves. */}
            <button
              className="session-action"
              onClick={onLock}
              title="Lock the screen and keep the open bill"
            >
              <LockKeyhole size={15} /> Lock
            </button>
            <button
              className="session-action"
              onClick={() => {
                // The cart lives only in React state and signing out unmounts it.
                if (
                  window.confirm(
                    "Sign out? Any bill still on screen will be cleared. Use Lock instead if you are only stepping away.",
                  )
                )
                  onSignOut();
              }}
              title="Sign out of MedFlow"
            >
              <LogOut size={15} /> Sign out
            </button>
          </div>
        </header>
        {error && (
          <div className="global-error">
            <AlertTriangle size={18} /> {error}
            <button onClick={() => void refresh()}>Retry</button>
          </div>
        )}
        <section className={page === "pos" ? "page pos-page" : "page"}>
          {/* Keyed so switching pages clears a previous page's caught error. */}
          <ErrorBoundary
            key={page}
            label={nav.find((item) => item.id === page)?.label ?? page}
          >
            {page === "dashboard" && (
              <Dashboard
                data={dashboard}
                userName={user.displayName}
                visiblePages={visiblePages}
                canEditSale={canEditSale}
                onNavigate={setPage}
                onEditSale={(saleId) => {
                  setEditSaleId(saleId);
                  setPage("pos");
                }}
              />
            )}
            {page === "pos" && (
              <PointOfSale
                editSaleId={editSaleId}
                canSetBillingMode={user.permissions.includes("billing.mode")}
                onEditFinished={() => setEditSaleId(null)}
                onCompleted={() => void refresh()}
              />
            )}
            {page === "inventory" && (
              <Inventory
                products={products}
                onChanged={refresh}
                canManage={user.permissions.includes("products.manage")}
              />
            )}
            {page === "purchases" && (
              <Purchases products={products} onChanged={refresh} />
            )}
            {page === "stock-transfer" && (
              <StockTransfer products={products} onChanged={refresh} />
            )}
            {page === "customers" && (
              <CustomerAccounts
                canManage={user.permissions.includes("customers.manage")}
                onChanged={refresh}
              />
            )}
            {page === "reports" && (
              <ReportsCenter
                canAdjust={user.permissions.includes("inventory.adjust")}
                onStockChanged={refresh}
                onEditSale={(saleId) => {
                  setEditSaleId(saleId);
                  setPage("pos");
                }}
              />
            )}
            {page === "settings" && <SettingsHub currentUserId={user.userId} />}
          </ErrorBoundary>
        </section>
      </main>
    </div>
  );
}

function Dashboard({
  data,
  userName,
  visiblePages,
  canEditSale,
  onNavigate,
  onEditSale,
}: {
  data: DashboardData | null;
  userName: string;
  visiblePages: Page[];
  canEditSale: boolean;
  onNavigate: (page: Page) => void;
  onEditSale: (saleId: number) => void;
}) {
  const [reprint, setReprint] = useState<ReceiptData | null>(null);
  const openReceipt = async (saleId: number) => {
    try {
      setReprint(await getSaleReceipt(saleId));
    } catch (error) {
      window.alert(String(error));
    }
  };
  const cards = [
    {
      label: "Today's sales",
      value: data ? money(data.todaySalesPaise) : "—",
      sub: `${data?.invoiceCount ?? 0} invoices`,
      icon: CircleDollarSign,
      tone: "teal",
    },
    {
      label: "Products",
      value: data?.totalProducts ?? "—",
      sub: "Active catalogue",
      icon: Pill,
      tone: "blue",
    },
    {
      label: "Low stock",
      value: data?.lowStockCount ?? "—",
      sub: "Needs attention",
      icon: Boxes,
      tone: "amber",
    },
    {
      label: "Expiring soon",
      value: data?.expiringCount ?? "—",
      sub: "Within 90 days",
      icon: AlertTriangle,
      tone: "rose",
    },
  ];
  return (
    <>
      <div className="welcome-row">
        <div>
          <span className="eyebrow">OVERVIEW</span>
          <h1>
            Good {new Date().getHours() < 12 ? "morning" : new Date().getHours() < 18 ? "afternoon" : "evening"},{" "}
            {userName.split(/\s+/)[0]}
          </h1>
          <p>Here’s what’s happening at your pharmacy today.</p>
        </div>
        <button className="primary-button" onClick={() => onNavigate("pos")}>
          <Plus size={18} /> Create new sale
        </button>
      </div>
      <div className="metric-grid">
        {cards.map((card) => (
          <article className="metric-card" key={card.label}>
            <div className={`metric-icon ${card.tone}`}>
              <card.icon size={21} />
            </div>
            <span>{card.label}</span>
            <strong>{card.value}</strong>
            <small>{card.sub}</small>
          </article>
        ))}
      </div>
      <div className="dashboard-grid">
        <section className="panel">
          <div className="panel-head">
            <div>
              <h2>Quick actions</h2>
              <p>Common counter tasks</p>
            </div>
          </div>
          <div className="quick-grid">
            <button onClick={() => onNavigate("pos")}>
              <span className="quick-icon teal">
                <ReceiptIndianRupee />
              </span>
              <b>New sale</b>
              <small>Start billing</small>
            </button>
            <button onClick={() => onNavigate("inventory")}>
              <span className="quick-icon blue">
                <PackagePlus />
              </span>
              <b>Add stock</b>
              <small>Manage products</small>
            </button>
            <button onClick={() => onNavigate("inventory")}>
              <span className="quick-icon amber">
                <Search />
              </span>
              <b>Stock lookup</b>
              <small>Find a batch</small>
            </button>
            {/* These jump straight past the sidebar filter. A cashier holds neither
                purchases.create nor reports.view, so following them lands on a page where
                every command is refused and which their nav cannot get them back from. */}
            {visiblePages.includes("purchases") && (
              <button onClick={() => onNavigate("purchases")}>
                <span className="quick-icon rose">
                  <ClipboardPlus />
                </span>
                <b>New purchase</b>
                <small>Receive supply</small>
              </button>
            )}
          </div>
        </section>
        <section className="panel recent-panel">
          <div className="panel-head">
            <div>
              <h2>Recent sales</h2>
              <p>Click an invoice to reprint</p>
            </div>
            {visiblePages.includes("reports") && (
              <button onClick={() => onNavigate("reports")}>View all</button>
            )}
          </div>
          {data?.recentSales.length ? (
            <div className="recent-list">
              {data.recentSales.map((sale) => (
                <button key={sale.id} onClick={() => void openReceipt(sale.id)}>
                  <span className="receipt-badge">
                    <ReceiptIndianRupee size={17} />
                  </span>
                  <span>
                    <b>{sale.invoiceNumber}</b>
                    <small>
                      {sale.customerName} · {shortDate(sale.createdAt)}
                    </small>
                  </span>
                  <strong>{money(sale.totalPaise)}</strong>
                </button>
              ))}
            </div>
          ) : (
            <div className="empty-compact">
              <ReceiptIndianRupee />
              <b>No sales yet today</b>
              <span>Your finalized bills will appear here.</span>
            </div>
          )}
        </section>
      </div>
      {reprint && (
        <ReceiptModal
          receipt={reprint}
          onClose={() => setReprint(null)}
          onEdit={canEditSale ? () => onEditSale(reprint.saleId) : undefined}
        />
      )}
    </>
  );
}

function PointOfSale({
  editSaleId,
  canSetBillingMode,
  onEditFinished,
  onCompleted,
}: {
  editSaleId: number | null;
  canSetBillingMode: boolean;
  onEditFinished: () => void;
  onCompleted: () => void;
}) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<Product[]>([]);
  const [cart, setCart] = useState<CartLine[]>([]);
  // Batch allocation runs after an await, so it must read the cart as it is at that moment
  // rather than as it was when the scan fired.
  const cartRef = useRef<CartLine[]>([]);
  useEffect(() => {
    cartRef.current = cart;
  }, [cart]);
  const [customers, setCustomers] = useState<Customer[]>([]);
  const [customerId, setCustomerId] = useState(0);
  // Free-text name from the type-ahead: can be a typed one-off or resolved from an account.
  const [customerName, setCustomerName] = useState("");
  const [customerQuery, setCustomerQuery] = useState("");
  const [showCustomerDropdown, setShowCustomerDropdown] = useState(false);
  const [payments, setPayments] = useState<PaymentInput[]>([
    { method: "CASH", amountPaise: 0, reference: "" },
  ]);
  const [split, setSplit] = useState(false);
  const [busy, setBusy] = useState(false);
  const [receipt, setReceipt] = useState<ReceiptData | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [showHeld, setShowHeld] = useState(false);
  const [heldBills, setHeldBills] = useState<HeldBill[]>([]);
  const [holdReference, setHoldReference] = useState("");
  const [showHoldForm, setShowHoldForm] = useState(false);
  const [billing, setBilling] = useState({
    mode: "RETAIL" as "RETAIL" | "WHOLESALE",
    retailLicense: "",
    wholesaleLicense: "",
  });
  // channel is the active stock account for this bill — normally driven by the selected customer's
  // type, but a walk-in bill follows the global billing mode.
  const [channel, setChannel] = useState<"RETAIL" | "WHOLESALE">("RETAIL");
  const [editingInvoice, setEditingInvoice] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    void getBillingMode()
      .then((billing) => {
        setBilling(billing);
        setChannel(billing.mode);
      })
      .catch((cause) => setMessage(String(cause)));
  }, []);
  // When the edit sale loads, restore the channel it was raised on so the reversed stock goes
  // back to the correct pool.
  useEffect(() => {
    if (!editSaleId) {
      setEditingInvoice(null);
      return;
    }
    setBusy(true);
    setMessage(null);
    void getSaleForEdit(editSaleId)
      .then((sale) => {
        setCart(sale.items);
        setCustomerId(sale.customerId ?? 0);
        setCustomerName(sale.customerName);
        setCustomerQuery(sale.customerName);
        setPayments(sale.payments);
        setSplit(sale.payments.length > 1);
        setEditingInvoice(sale.invoiceNumber);
        setChannel(sale.channel);
        inputRef.current?.focus();
      })
      .catch((cause) => {
        setMessage(String(cause));
        onEditFinished();
      })
      .finally(() => setBusy(false));
  }, [editSaleId]);
  useEffect(() => {
    const timer = window.setTimeout(() => {
      if (query.trim())
        void searchProducts(query, channel)
          .then(setResults)
          .catch((error) => setMessage(String(error)));
      else setResults([]);
    }, 100);
    return () => clearTimeout(timer);
  }, [query, channel]);
  useEffect(() => {
    void listCustomers()
      .then(setCustomers)
      .catch((error) => setMessage(String(error)));
  }, []);
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      // An open overlay covers the counter controls, so focusing them would send the
      // cashier's keystrokes (and scanner input) somewhere they cannot see. The lock screen
      // is the same situation from a different component, hence the DOM check rather than
      // another prop: F2 must not pull focus out of the password field.
      if (receipt || showHeld || showHoldForm) return;
      if (document.querySelector(".pin-lock")) return;
      if (event.key === "F2") {
        event.preventDefault();
        inputRef.current?.focus();
      }
      if (event.key === "F6") {
        event.preventDefault();
        void openHeld();
      }
      if (event.key === "F9") {
        event.preventDefault();
        document.getElementById("payment")?.focus();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [receipt, showHeld, showHoldForm]);
  const subtotal = cart.reduce(
    (sum, line) => sum + line.sellingPricePaise * line.quantity,
    0,
  );
  const discount = cart.reduce((sum, line) => sum + line.discountPaise, 0);
  const total = subtotal - discount;
  const allocated = payments.reduce((sum, item) => sum + item.amountPaise, 0);
  useEffect(() => {
    if (!split)
      setPayments((current) => [
        {
          ...(current[0] ?? { method: "CASH", reference: "" }),
          amountPaise: total,
        },
      ]);
  }, [total, split]);
  // A cart line is bound to one batch, because the invoice prints that batch's number and expiry
  // against the quantity sold. So a quantity larger than the earliest batch has to spill into the
  // next batch as its own line rather than clamp: previously a customer wanting 30 units could
  // not be billed at all when the front batch held 12 and 200 sat behind it.
  const drawAcrossBatches = async (product: Product, extra: number) => {
    try {
      const batches = await listProductBatches(product.id, channel);
      const current = cartRef.current;
      const held = current
        .filter((line) => line.id === product.id)
        .reduce((sum, line) => sum + line.quantity, 0);
      const wanted = held + extra;

      const desired = new Map<number, number>();
      let remaining = wanted;
      for (const batch of batches) {
        if (remaining <= 0) break;
        if (!batch.batchId || batch.currentStock <= 0) continue;
        const take = Math.min(batch.currentStock, remaining);
        desired.set(batch.batchId, take);
        remaining -= take;
      }
      if (remaining > 0) {
        setMessage(
          `Only ${wanted - remaining} ${product.unit} of ${product.name} in stock across all batches.`,
        );
      }
      if (wanted - remaining <= held) return;

      // Rebuild in place so existing lines keep their position on screen.
      const next: CartLine[] = [];
      for (const line of current) {
        if (line.id !== product.id) {
          next.push(line);
          continue;
        }
        const want = line.batchId != null ? desired.get(line.batchId) : undefined;
        if (want && want > 0) {
          next.push({ ...line, quantity: want });
          desired.delete(line.batchId as number);
        }
      }
      for (const [batchId, quantity] of desired) {
        const batch = batches.find((item) => item.batchId === batchId);
        if (batch) next.push({ ...batch, quantity, discountPaise: 0 });
      }
      setCart(next);
    } catch (error) {
      setMessage(String(error));
    }
  };

  const add = (product: Product) => {
    if (!product.batchId || product.currentStock <= 0) {
      setMessage("No eligible stock is available for this product.");
      return;
    }
    const existing = cartRef.current.find(
      (line) => line.batchId === product.batchId,
    );
    if (existing && existing.quantity >= product.currentStock) {
      // This batch is fully committed in the cart; take the next unit from the batch behind it.
      void drawAcrossBatches(product, 1);
    } else if (existing) {
      setCart((current) =>
        current.map((line) =>
          line.batchId === product.batchId
            ? { ...line, quantity: line.quantity + 1 }
            : line,
        ),
      );
    } else {
      setCart((current) => [
        ...current,
        { ...product, quantity: 1, discountPaise: 0 },
      ]);
    }
    setQuery("");
    setResults([]);
    inputRef.current?.focus();
  };

  const setQuantity = (line: CartLine, quantity: number) => {
    const wanted = Math.max(1, quantity || 1);
    if (wanted > line.currentStock) {
      // Asking for more than this batch holds pulls the balance from the following batches.
      void drawAcrossBatches(line, wanted - line.quantity);
      return;
    }
    setCart((current) =>
      current.map((item) =>
        item.batchId === line.batchId ? { ...item, quantity: wanted } : item,
      ),
    );
  };
  const complete = async () => {
    if (!cart.length || busy) return;
    const selected = customers.find((item) => item.id === customerId);
    const billedName = selected?.name ?? (customerName.trim() || "Walk-in Customer");
    const billedCustomerId = selected?.id ?? null;
    try {
      setBusy(true);
      setMessage(null);
      const result = editSaleId
        ? await updateSale(
            editSaleId,
            cart,
            payments,
            billedName,
            billedCustomerId,
          )
        : await finalizeSale(
            cart,
            payments,
            billedName,
            billedCustomerId,
            channel,
          );
      setCart([]);
      setSplit(false);
      setPayments([{ method: "CASH", amountPaise: 0, reference: "" }]);
      // Clear customer so the next walk-in doesn't inherit a previous customer's name.
      // Reset channel back to the default billing mode so walk-ins are correct.
      setCustomerId(0);
      setCustomerName("");
      setCustomerQuery("");
      setChannel(billing.mode);
      onCompleted();
      if (editSaleId) onEditFinished();
      try {
        setReceipt(await getSaleReceipt(result.saleId));
      } catch (printError) {
        setMessage(
          `Sale ${result.invoiceNumber} was saved, but the receipt could not be loaded: ${String(printError)}`,
        );
      }
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const openHeld = async () => {
    try {
      setHeldBills(await listHeldSales());
      setShowHeld(true);
    } catch (error) {
      setMessage(String(error));
    }
  };
  const hold = async () => {
    if (!holdReference.trim()) return;
    const selected = customers.find((item) => item.id === customerId);
    const billedName = selected?.name ?? (customerName.trim() || "Walk-in Customer");
    try {
      setBusy(true);
      await holdSale(
        holdReference,
        selected?.id ?? null,
        billedName,
        cart,
        channel,
      );
      setCart([]);
      setCustomerId(0);
      setCustomerName("");
      setCustomerQuery("");
      setHoldReference("");
      setShowHoldForm(false);
      setMessage("Bill held safely in the local database.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const resume = async (bill: HeldBill) => {
    if (busy) return;
    // The cart is replaced wholesale and there is no undo, so an accidental click on a
    // held row used to discard everything already scanned without a word.
    if (
      cart.length &&
      !window.confirm(
        `Resuming "${bill.reference}" will discard the ${cart.length} line(s) already on this bill. Continue?`,
      )
    )
      return;
    try {
      setBusy(true);
      setMessage(null);
      // Delete first: if this rejects the cart is untouched, instead of losing the cart
      // and leaving a held row that can be resumed and finalized a second time.
      await deleteHeldSale(bill.id);
      setCart(bill.items);
      setCustomerId(bill.customerId ?? 0);
      setCustomerName(bill.customerName);
      setCustomerQuery(bill.customerName);
      setChannel(bill.channel);
      setShowHeld(false);
      setMessage(
        "Held bill resumed. Stock and prices will be revalidated when finalized.",
      );
      inputRef.current?.focus();
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const updatePayment = (index: number, changes: Partial<PaymentInput>) =>
    setPayments((current) =>
      current.map((item, itemIndex) =>
        itemIndex === index ? { ...item, ...changes } : item,
      ),
    );
  const changeBillingMode = async (mode: "RETAIL" | "WHOLESALE") => {
    if (mode === billing.mode) return;
    if (
      cart.length &&
      !window.confirm(
        `Switching to ${mode === "RETAIL" ? "Retail" : "Wholesale"} will clear the current bill. Continue?`,
      )
    )
      return;
    try {
      setMessage(null);
      await setBillingMode(mode);
      setBilling((current) => ({ ...current, mode }));
      setChannel(mode);
      setCart([]);
      setCustomerId(0);
      setCustomerName("");
      setCustomerQuery("");
    } catch (cause) {
      setMessage(`Unable to change billing mode: ${String(cause)}`);
    }
  };
  return (
    <div className="pos-layout">
      <div className="pos-workspace">
        {editingInvoice && (
          <div className="edit-bill-banner">
            <span>
              <Pencil size={16} /> Editing {editingInvoice}
            </span>
            <button
              onClick={() => {
                setCart([]);
                onEditFinished();
              }}
            >
              Cancel editing
            </button>
          </div>
        )}
        <div className="billing-mode-bar">
          <span className="billing-mode-label">Billing Mode:</span>
          {/* The mode decides which drug licence number is printed on the invoice, so it is
              shown to everyone but changed only by someone holding billing.mode. */}
          {canSetBillingMode ? (
            <>
              <button
                className={`mode-btn ${billing.mode === "RETAIL" ? "mode-active" : ""}`}
                aria-pressed={billing.mode === "RETAIL"}
                onClick={() => void changeBillingMode("RETAIL")}
              >
                🏪 Retail
              </button>
              <button
                className={`mode-btn ${billing.mode === "WHOLESALE" ? "mode-active" : ""}`}
                aria-pressed={billing.mode === "WHOLESALE"}
                onClick={() => void changeBillingMode("WHOLESALE")}
              >
                🏭 Wholesale
              </button>
            </>
          ) : (
            <span className="billing-mode-label">
              {billing.mode === "RETAIL" ? "🏪 Retail" : "🏭 Wholesale"}
            </span>
          )}
          <span className="billing-mode-license">
            Lic: {billing.mode === "RETAIL" ? billing.retailLicense : billing.wholesaleLicense || "Not configured"}
          </span>
        </div>
        <div className="pos-search-wrap">
          <Search size={21} />
          <input
            ref={inputRef}
            autoFocus
            placeholder="Scan barcode or search medicine…"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && results.length === 1)
                add(results[0]);
            }}
          />
          <kbd>F2</kbd>
          {results.length > 0 && (
            <div className="search-results">
              {results.slice(0, 8).map((product) => (
                <button
                  key={`${product.id}-${product.batchId}`}
                  onClick={() => add(product)}
                >
                  <span>
                    <b>{product.name}</b>
                    <small>
                      {product.genericName} · {product.manufacturer}
                    </small>
                  </span>
                  <span>
                    <b>{money(product.sellingPricePaise)}</b>
                    <small>
                      {product.currentStock} {product.unit} · Exp{" "}
                      {product.expiryDate ? shortDate(product.expiryDate) : "—"}
                    </small>
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
        {message && (
          <div className="inline-alert">
            <AlertTriangle size={17} />
            {message}
            <button aria-label="Dismiss message" onClick={() => setMessage(null)}>
              <X size={15} />
            </button>
          </div>
        )}
        <div className="cart-table">
          <div className="cart-head">
            <span>Medicine</span>
            <span>Batch / expiry</span>
            <span>Qty</span>
            <span>Rate</span>
            <span>Amount</span>
            <span />
          </div>
          {cart.length ? (
            cart.map((line) => (
              <div className="cart-row" key={line.batchId}>
                <span>
                  <b>{line.name}</b>
                  <small>{line.genericName}</small>
                  {line.prescriptionRequired && <em>Rx</em>}
                </span>
                <span>
                  <b>{line.batchNumber}</b>
                  <small className={expiryTone(line.expiryDate)}>
                    {line.expiryDate ? shortDate(line.expiryDate) : "No expiry"}
                  </small>
                </span>
                <span>
                  <input
                    aria-label={`Quantity for ${line.name}`}
                    type="number"
                    min="1"
                    max={line.totalStock}
                    value={line.quantity}
                    onChange={(event) =>
                      setQuantity(line, toQuantity(event.target.value))
                    }
                  />
                  <small>of {line.currentStock} in this batch</small>
                </span>
                <span>{money(line.sellingPricePaise)}</span>
                <span>
                  <b>
                    {money(
                      line.sellingPricePaise * line.quantity -
                        line.discountPaise,
                    )}
                  </b>
                </span>
                <span>
                  <button
                    className="remove-button"
                    aria-label={`Remove ${line.name} from bill`}
                    onClick={() =>
                      setCart((items) =>
                        items.filter((item) => item.batchId !== line.batchId),
                      )
                    }
                  >
                    <Trash2 size={17} />
                  </button>
                </span>
              </div>
            ))
          ) : (
            <div className="empty-cart">
              <span>
                <ShoppingCart />
              </span>
              <h2>Your bill is empty</h2>
              <p>Scan a barcode or search for a medicine to begin.</p>
              <small>
                Press <kbd>F2</kbd> anytime to search
              </small>
            </div>
          )}
        </div>
      </div>
      <aside className="checkout-panel">
        <div className="checkout-title">
          <span>
            <ReceiptIndianRupee />
          </span>
          <div>
            <h2>Current bill</h2>
            <p>
              {cart.length} {cart.length === 1 ? "item" : "items"}
            </p>
          </div>
        </div>
        <div className="customer-typeahead">
          <label htmlFor="customer-search">Customer</label>
          <div className="customer-input-wrap">
            <input
              id="customer-search"
              type="text"
              placeholder="Walk-in Customer"
              value={customerQuery}
              autoComplete="off"
              onChange={(event) => {
                const q = event.target.value;
                setCustomerQuery(q);
                setCustomerName(q);
                setCustomerId(0);
                setShowCustomerDropdown(true);
              }}
              onFocus={() => setShowCustomerDropdown(true)}
              onBlur={() =>
                setTimeout(() => setShowCustomerDropdown(false), 150)
              }
            />
            {customerQuery && (
              <button
                className="customer-clear"
                aria-label="Clear customer"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  setCustomerId(0);
                  setCustomerName("");
                  setCustomerQuery("");
                  setChannel(billing.mode);
                }}
              >
                <X size={14} />
              </button>
            )}
          </div>
          {showCustomerDropdown && (
            <div className="customer-dropdown">
              {customers
                .filter(
                  (c) =>
                    !customerQuery ||
                    c.name
                      .toLowerCase()
                      .includes(customerQuery.toLowerCase()) ||
                    c.phone.includes(customerQuery) ||
                    (c.code ?? "")
                      .toLowerCase()
                      .includes(customerQuery.toLowerCase()),
                )
                .slice(0, 7)
                .map((c) => (
                  <button
                    key={c.id}
                    className={`customer-option${customerId === c.id ? " selected" : ""}`}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => {
                      const incoming =
                        c.customerType === "WHOLESALE"
                          ? "WHOLESALE"
                          : "RETAIL";
                      const doSwitch = () => {
                        setCustomerId(c.id);
                        setCustomerName(c.name);
                        setCustomerQuery(c.name);
                        setShowCustomerDropdown(false);
                        setChannel(incoming);
                      };
                      if (incoming !== channel && cart.length) {
                        if (
                          window.confirm(
                            `${c.name} is a ${incoming.toLowerCase()} account. Switch channel and clear the current bill?`,
                          )
                        ) {
                          setCart([]);
                          doSwitch();
                        }
                      } else {
                        doSwitch();
                      }
                    }}
                  >
                    <span>
                      <b>{c.name}</b>
                      <small>
                        {c.phone}
                        {c.customerType === "WHOLESALE" && " · Wholesale"}
                      </small>
                    </span>
                  </button>
                ))}
              {customerQuery.trim() &&
                !customers.some(
                  (c) =>
                    c.name.toLowerCase() ===
                    customerQuery.trim().toLowerCase(),
                ) && (
                  <>
                    <div className="customer-option customer-oneoff">
                      <span>
                        <i>"{customerQuery.trim()}"</i>
                        <small>One-off name · will not be saved</small>
                      </span>
                    </div>
                    <button
                      className="customer-option customer-save-new"
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => {
                        setShowCustomerDropdown(false);
                        setMessage(
                          `"${customerQuery.trim()}" will be used as a one-off name. To save as an account, add them in the Customers page.`,
                        );
                      }}
                    >
                      <span>
                        <b>+ Save as new account</b>
                        <small>Open Customers page to register</small>
                      </span>
                    </button>
                  </>
                )}
            </div>
          )}
        </div>
        {customerId > 0 && (
          <p className="credit-hint">
            Available credit:{" "}
            {money(
              Math.max(
                0,
                (customers.find((item) => item.id === customerId)
                  ?.creditLimitPaise ?? 0) -
                  (customers.find((item) => item.id === customerId)
                    ?.outstandingPaise ?? 0),
              ),
            )}
          </p>
        )}
        <div className="totals">
          <div>
            <span>Subtotal</span>
            <b>{money(subtotal)}</b>
          </div>
          <div>
            <span>Discount</span>
            <b className="success">− {money(discount)}</b>
          </div>
          <div className="grand-total">
            <span>Total</span>
            <strong>{money(total)}</strong>
          </div>
        </div>
        <div className="payment-head">
          <b>Payment</b>
          <button
            onClick={() => {
              setSplit(!split);
              setPayments(
                split
                  ? [{ method: "CASH", amountPaise: total, reference: "" }]
                  : [
                      { method: "CASH", amountPaise: total, reference: "" },
                      { method: "UPI", amountPaise: 0, reference: "" },
                    ],
              );
            }}
          >
            {split ? "Single payment" : "Split payment"}
          </button>
        </div>
        <div className="payment-lines">
          {payments.map((item, index) => (
            <div key={index}>
              <select
                id={index === 0 ? "payment" : undefined}
                value={item.method}
                onChange={(event) =>
                  updatePayment(index, {
                    method: event.target.value as PaymentInput["method"],
                  })
                }
              >
                <option value="CASH">Cash</option>
                <option value="UPI">UPI</option>
                <option value="CARD">Card</option>
                <option value="CREDIT">Credit</option>
              </select>
              {split && (
                <input
                  aria-label="Payment amount"
                  type="number"
                  min="0"
                  step=".01"
                  value={item.amountPaise ? item.amountPaise / 100 : ""}
                  onChange={(event) =>
                    updatePayment(index, {
                      amountPaise: rupeesToPaise(event.target.value),
                    })
                  }
                />
              )}
            </div>
          ))}
        </div>
        {split && (
          <div
            className={`allocation ${allocated === total ? "balanced" : ""}`}
          >
            <span>Allocated {money(allocated)}</span>
            <b>
              {allocated === total
                ? "Balanced"
                : `${money(Math.abs(total - allocated))} ${allocated < total ? "remaining" : "over"}`}
            </b>
          </div>
        )}
        <button
          className="pay-button"
          disabled={
            !cart.length ||
            busy ||
            allocated !== total ||
            (payments.some((item) => item.method === "CREDIT") && !customerId)
          }
          onClick={() => void complete()}
        >
          {busy ? (
            "Finalizing…"
          ) : (
            <>
              {editingInvoice ? "Update bill" : "Finalize sale"}{" "}
              <span>{money(total)}</span>
            </>
          )}
        </button>
        <div className="hold-actions">
          <button disabled={!cart.length || !!editingInvoice} onClick={() => setShowHoldForm(true)}>
            Hold bill
          </button>
          <button onClick={() => void openHeld()}>
            Held bills <kbd>F6</kbd>
          </button>
        </div>
      </aside>
      {showHoldForm && (
        <div className="modal-backdrop">
          <div className="hold-modal" role="dialog" aria-modal="true" aria-labelledby="hold-title">
            <h2 id="hold-title">Hold current bill</h2>
            <p>Give it a short reference so staff can find it later.</p>
            <input
              autoFocus
              value={holdReference}
              onChange={(event) => setHoldReference(event.target.value)}
              placeholder="e.g. Counter 2 / Anita"
            />
            <div>
              <button
                className="secondary-button"
                data-modal-close
                onClick={() => setShowHoldForm(false)}
              >
                Cancel
              </button>
              <button
                className="primary-button"
                disabled={!holdReference.trim() || busy}
                onClick={() => void hold()}
              >
                Hold bill
              </button>
            </div>
          </div>
        </div>
      )}
      {showHeld && (
        <div className="modal-backdrop">
          <div className="held-modal" role="dialog" aria-modal="true" aria-labelledby="held-title">
            <div className="modal-head">
              <div>
                <h2 id="held-title">Held bills</h2>
                <p>Stock is revalidated when a bill is finalized.</p>
              </div>
              <button aria-label="Close held bills" data-modal-close onClick={() => setShowHeld(false)}>
                <X />
              </button>
            </div>
            {heldBills.length ? (
              heldBills.map((bill) => (
                <button
                  className="held-bill"
                  key={bill.id}
                  disabled={busy}
                  onClick={() => void resume(bill)}
                >
                  <span>
                    <b>{bill.reference}</b>
                    <small>
                      {bill.customerName} · {shortDate(bill.createdAt)}
                    </small>
                  </span>
                  <span>
                    <b>{bill.items.length} items</b>
                    <small>Resume</small>
                  </span>
                </button>
              ))
            ) : (
              <div className="empty-compact">
                <ShoppingCart />
                <b>No held bills</b>
              </div>
            )}
          </div>
        </div>
      )}
      {receipt && (
        <ReceiptModal
          receipt={receipt}
          onClose={() => {
            setReceipt(null);
            inputRef.current?.focus();
          }}
        />
      )}
    </div>
  );
}

function ReceiptModal({
  receipt,
  onClose,
  onEdit,
}: {
  receipt: ReceiptData;
  onClose: () => void;
  onEdit?: () => void;
}) {
  const printReceipt = () => {
    const pageStyle = document.createElement("style");
    pageStyle.id = "invoice-page-size";
    pageStyle.textContent = `@page { size: ${receipt.paperSize === "A4" ? "A4 portrait" : "80mm auto"}; margin: 0; }`;
    document.head.appendChild(pageStyle);
    window.addEventListener("afterprint", () => pageStyle.remove(), {
      once: true,
    });
    window.print();
  };
  // The dialog covers the whole page, so without an Escape route and an initial focus
  // move a keyboard user is left tabbing through the controls hidden behind it.
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [onClose]);
  return (
    <div className="modal-backdrop receipt-backdrop">
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`Invoice ${receipt.invoiceNumber}`}
        className={`receipt-dialog ${receipt.paperSize === "A4" ? "paper-a4" : "paper-80"}`}
      >
        <div className="receipt-actions">
          <button className="secondary-button" autoFocus onClick={onClose}>
            Close
          </button>
          {onEdit && (
            <button
              className="secondary-button"
              onClick={() => {
                onClose();
                onEdit();
              }}
            >
              <Pencil size={16} /> Edit bill
            </button>
          )}
          <button className="primary-button" onClick={printReceipt}>
            Print invoice
          </button>
        </div>
        <article
          className={`print-receipt ${receipt.paperSize === "A4" ? "invoice-a4" : "invoice-80"}`}
        >
          <h2 className="bill-supply-title">Bill of Supply</h2>
          <header className="invoice-header">
            <span className="receipt-logo">
              <Pill />
            </span>
            <div className="invoice-business">
              <h1>{receipt.pharmacyName}</h1>
              {receipt.legalName && <b>{receipt.legalName}</b>}
              <p>{receipt.businessAddress}</p>
              <p>
                {[receipt.businessPhone, receipt.businessEmail]
                  .filter(Boolean)
                  .join(" · ")}
              </p>
              {receipt.drugLicense && (
                <small>Drug Licence: {receipt.drugLicense}</small>
              )}
            </div>
            <div className="invoice-title">
              <strong>BILL</strong>
              <span>Original for recipient</span>
            </div>
          </header>
          <div className="receipt-meta">
            <span>
              <small>Bill To:</small>
              <b>{receipt.customerName}</b>
              {receipt.channel === "WHOLESALE" &&
                receipt.customerLegalName && (
                  <em>{receipt.customerLegalName}</em>
                )}
              {receipt.customerAddress && <em>{receipt.customerAddress}</em>}
              {receipt.customerPhone && (
                <em>
                  Contact No: <strong>{receipt.customerPhone}</strong>
                </em>
              )}
              {receipt.channel === "WHOLESALE" && (
                <>
                  {receipt.customerDrugLicense20b && (
                    <em>DL 20B: {receipt.customerDrugLicense20b}</em>
                  )}
                  {receipt.customerDrugLicense21b && (
                    <em>DL 21B: {receipt.customerDrugLicense21b}</em>
                  )}
                  {receipt.customerState && (
                    <em>
                      {receipt.customerState}
                      {receipt.customerStateCode &&
                        ` (${receipt.customerStateCode})`}
                    </em>
                  )}
                </>
              )}
            </span>
            <span>
              <small>Invoice Details</small>
              <b>No: {receipt.invoiceNumber}</b>
              <em>Date: {shortDate(receipt.createdAt)}</em>
            </span>
          </div>
          <div className="receipt-items">
            <div className="receipt-item-head">
              <b>#</b>
              <b>Item name</b>
              <b>Brand</b>
              <b>Batch No.</b>
              <b>Exp. Date</b>
              <b>MRP(₹)</b>
              <b>Quantity</b>
              <b>Price/Unit(₹)</b>
              <b>Amount(₹)</b>
            </div>
            {receipt.items.map((item, index) => (
              <div key={index}>
                <span>{index + 1}</span>
                <span>
                  <b>{item.productName}</b>
                </span>
                <span>{item.brand || "-"}</span>
                <span>{item.batchNumber}</span>
                <span>{shortDate(item.expiryDate)}</span>
                <span>{money(item.mrpPaise)}</span>
                <span>{item.quantity}</span>
                <span>{money(item.unitPricePaise)}</span>
                <span>{money(item.lineTotalPaise)}</span>
              </div>
            ))}
            <div className="receipt-item-total">
              <span></span>
              <b>Total</b>
              <span></span>
              <span></span>
              <span></span>
              <span></span>
              <b>
                {receipt.items.reduce((sum, item) => sum + item.quantity, 0)}
              </b>
              <span></span>
              <b>{money(receipt.subtotalPaise)}</b>
            </div>
          </div>
          <div className="invoice-summary">
            <div className="receipt-payments">
              <b>Payment Mode:</b>
              {receipt.payments.map((payment, index) => (
                <span key={index}>
                  {payment.method === "CASH"
                    ? "Cash"
                    : payment.method === "UPI"
                      ? "UPI"
                      : payment.method === "CARD"
                        ? "Card"
                        : "Credit"}
                  {payment.reference && (
                    <small> ({payment.reference})</small>
                  )}
                </span>
              ))}
            </div>
            <div className="receipt-totals">
              <div>
                <span>Sub Total</span>
                <span>: {money(receipt.subtotalPaise)}</span>
              </div>
              {receipt.discountPaise > 0 && (
                <div>
                  <span>
                    Discount
                    {receipt.subtotalPaise > 0
                      ? ` (${Math.round((receipt.discountPaise / receipt.subtotalPaise) * 100)}%)`
                      : ""}
                  </span>
                  <span>: {money(receipt.discountPaise)}</span>
                </div>
              )}
              {(() => {
                const roundOff =
                  receipt.totalPaise -
                  (receipt.subtotalPaise - receipt.discountPaise);
                return roundOff !== 0 ? (
                  <div>
                    <span>Round Off</span>
                    <span>
                      : {roundOff > 0 ? "+" : "−"}
                      {money(Math.abs(roundOff))}
                    </span>
                  </div>
                ) : null;
              })()}
              <div className="receipt-grand">
                <span>Total</span>
                <span>: {money(receipt.totalPaise)}</span>
              </div>
              <div className="amount-words">
                <b>Invoice Amount in Words:</b>
                <span>{amountInWords(receipt.totalPaise)}</span>
              </div>
              <div>
                <span>Received</span>
                <span>
                  :{" "}
                  {money(
                    receipt.payments
                      .filter((p) => p.method !== "CREDIT")
                      .reduce((s, p) => s + p.amountPaise, 0),
                  )}
                </span>
              </div>
              <div>
                <span>Balance</span>
                <span>
                  :{" "}
                  {money(
                    receipt.payments
                      .filter((p) => p.method === "CREDIT")
                      .reduce((s, p) => s + p.amountPaise, 0),
                  )}
                </span>
              </div>
            </div>
          </div>
          <section className="invoice-terms">
            <b>Terms & Conditions:</b>
            <ol>
              <li>Subject to local jurisdiction only.</li>
              <li>
                The above-mentioned goods comply with applicable provisions of
                the Drugs and Cosmetics Act.
              </li>
              <li>
                Any pricing discrepancy should be reported promptly for
                rectification.
              </li>
              <li>
                Medicines once sold cannot be returned or exchanged except in
                case of manufacturing defect or dispensing error.
              </li>
            </ol>
          </section>
          <footer>
            <div>
              <span>
                {receipt.receiptFooter && (
                  <small>{receipt.receiptFooter}</small>
                )}
              </span>
              <span>
                <small className="signatory-org">
                  For {receipt.pharmacyName}:
                </small>
                <b>Authorized Signatory</b>
              </span>
            </div>
          </footer>
        </article>
      </div>
    </div>
  );
}

function amountInWords(amountPaise: number) {
  const ones = [
    "",
    "One",
    "Two",
    "Three",
    "Four",
    "Five",
    "Six",
    "Seven",
    "Eight",
    "Nine",
    "Ten",
    "Eleven",
    "Twelve",
    "Thirteen",
    "Fourteen",
    "Fifteen",
    "Sixteen",
    "Seventeen",
    "Eighteen",
    "Nineteen",
  ];
  const tens = [
    "",
    "",
    "Twenty",
    "Thirty",
    "Forty",
    "Fifty",
    "Sixty",
    "Seventy",
    "Eighty",
    "Ninety",
  ];
  const belowThousand = (value: number): string => {
    if (!value) return "";
    if (value < 20) return ones[value];
    if (value < 100)
      return `${tens[Math.floor(value / 10)]} ${ones[value % 10]}`.trim();
    return `${ones[Math.floor(value / 100)]} Hundred ${belowThousand(value % 100)}`.trim();
  };
  let rupees = Math.floor(Math.max(0, amountPaise) / 100);
  const paise = Math.round(Math.max(0, amountPaise) % 100);
  if (!rupees && !paise) return "Zero Rupees only";
  const groups: [number, string][] = [
    [10_000_000, "Crore"],
    [100_000, "Lakh"],
    [1_000, "Thousand"],
  ];
  const words: string[] = [];
  for (const [size, label] of groups) {
    if (rupees >= size) {
      words.push(`${belowThousand(Math.floor(rupees / size))} ${label}`);
      rupees %= size;
    }
  }
  if (rupees) words.push(belowThousand(rupees));
  const paiseWords = paise ? ` and ${belowThousand(paise)} Paise` : "";
  return `${words.join(" ")} Rupees${paiseWords} only`;
}

function Inventory({
  products,
  onChanged,
  canManage,
}: {
  products: Product[];
  onChanged: () => Promise<void>;
  canManage: boolean;
}) {
  const [showForm, setShowForm] = useState(false);
  const [form, setForm] = useState<NewProduct>(emptyProduct);
  const [filter, setFilter] = useState("");
  const [channelFilter, setChannelFilter] = useState<"ALL" | "RETAIL" | "WHOLESALE">("ALL");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<Product | null>(null);
  const visible = useMemo(
    () =>
      products.filter((p) => {
        const textMatch = `${p.name} ${p.genericName} ${p.sku} ${p.barcode}`
          .toLowerCase()
          .includes(filter.toLowerCase());
        const channelMatch =
          channelFilter === "ALL" || p.channel === channelFilter;
        return textMatch && channelMatch;
      }),
    [products, filter, channelFilter],
  );
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      setSaving(true);
      setError(null);
      if (editing?.batchId) {
        // Pass the stock the form was seeded from so the backend can reject the write if a
        // sale changed it while this form was open, rather than silently reverting it.
        await updateProduct(editing.id, editing.batchId, form, editing.currentStock);
      } else {
        await createProduct(form);
      }
      setForm(emptyProduct);
      setEditing(null);
      setShowForm(false);
      await onChanged();
    } catch (cause) {
      setError(String(cause));
    } finally {
      setSaving(false);
    }
  };
  const editProduct = (product: Product) => {
    if (!product.batchId) return;
    setEditing(product);
    setForm({
      sku: product.sku,
      name: product.name,
      genericName: product.genericName,
      manufacturer: product.manufacturer,
      barcode: product.barcode ?? "",
      hsnCode: product.hsnCode,
      taxRate: product.taxRate,
      unit: product.unit,
      batchNumber: product.batchNumber ?? "",
      expiryDate: product.expiryDate ?? "",
      quantity: product.currentStock,
      mrpPaise: product.mrpPaise,
      sellingPricePaise: product.sellingPricePaise,
      minStock: product.minStock,
      channel: product.channel ?? "RETAIL",
    });
    setError(null);
    setShowForm(true);
  };
  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">CATALOGUE & STOCK</span>
          <h1>Medicine inventory</h1>
          <p>Batch-level stock with FEFO expiry visibility.</p>
        </div>
        {canManage && (
          <button className="primary-button" onClick={() => setShowForm(true)}>
            <Plus size={18} /> Add medicine
          </button>
        )}
      </div>
      <section className="panel inventory-panel">
        <div className="inventory-tools">
          <div className="table-search">
            <Search size={18} />
            <input
              placeholder="Search name, generic, SKU or barcode"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
            />
          </div>
          <div className="channel-toggle">
            {(["ALL", "RETAIL", "WHOLESALE"] as const).map((ch) => (
              <button
                key={ch}
                className={`mode-btn${channelFilter === ch ? " mode-active" : ""}`}
                onClick={() => setChannelFilter(ch)}
              >
                {ch === "ALL" ? "All stock" : ch === "RETAIL" ? "🏪 Retail" : "🏭 Wholesale"}
              </button>
            ))}
          </div>
          <span>
            {new Set(visible.map((product) => product.id)).size} products ·{" "}
            {visible.length} batches
          </span>
        </div>
        <div className="inventory-table">
          <div className="inventory-head">
            <span>Medicine</span>
            <span>Batch</span>
            <span>Expiry</span>
            <span>Stock</span>
            <span>Selling price</span>
            <span>Status</span>
            {canManage && <span>Actions</span>}
          </div>
          {visible.map((product) => (
            <div
              className="inventory-row"
              key={`${product.id}-${product.batchId}`}
            >
              <span>
                <b>{product.name}</b>
                <small>
                  {product.genericName} · {product.manufacturer}
                </small>
              </span>
              <span>
                <b>{product.batchNumber ?? "—"}</b>
                <small>{product.sku}</small>
              </span>
              <span className={expiryTone(product.expiryDate)}>
                {product.expiryDate ? shortDate(product.expiryDate) : "—"}
              </span>
              <span>
                <b>{product.currentStock}</b> {product.unit}
              </span>
              <span>
                <b>{money(product.sellingPricePaise)}</b>
                <small>MRP {money(product.mrpPaise)}</small>
              </span>
              <span>
                <i
                  className={`stock-badge ${product.batchStatus === "QUARANTINED" || product.batchStatus === "EXPIRED" ? "blocked" : product.totalStock <= product.minStock ? "low" : "good"}`}
                >
                  {product.batchStatus === "QUARANTINED"
                    ? "Expiry needed"
                    : product.batchStatus === "EXPIRED"
                      ? "Expired"
                      : product.batchStatus === "EXHAUSTED"
                        ? "No stock"
                        : product.totalStock <= product.minStock
                          ? "Low stock"
                          : "In stock"}
                </i>
              </span>
              {canManage && (
                <span>
                  <button
                    className="table-action"
                    aria-label={`Edit ${product.name} batch ${product.batchNumber ?? ""}`}
                    onClick={() => editProduct(product)}
                  >
                    <Pencil size={15} /> Edit
                  </button>
                </span>
              )}
            </div>
          ))}
        </div>
      </section>
      {canManage && showForm && (
        <div className="modal-backdrop">
          <form className="product-modal" onSubmit={(e) => void submit(e)}>
            <div className="modal-head">
              <div>
                <h2>{editing ? "Edit medicine & batch" : "Add medicine & opening batch"}</h2>
                <p>
                  {editing
                    ? "Update product details, expiry, pricing, and current stock."
                    : "Create a product with its first stock batch."}
                </p>
              </div>
              <button type="button" aria-label="Close medicine form" data-modal-close onClick={() => { setShowForm(false); setEditing(null); setForm(emptyProduct); }}>
                <X />
              </button>
            </div>
            {error && (
              <div className="inline-alert">
                <AlertTriangle size={17} />
                {error}
              </div>
            )}
            <div className="form-grid">
              <label>
                Brand name *
                <input
                  required
                  value={form.name}
                  onChange={(e) => setForm({ ...form, name: e.target.value })}
                />
              </label>
              <label>
                Generic / composition
                <input
                  value={form.genericName}
                  onChange={(e) =>
                    setForm({ ...form, genericName: e.target.value })
                  }
                />
              </label>
              <label>
                SKU *
                <input
                  required
                  value={form.sku}
                  onChange={(e) => setForm({ ...form, sku: e.target.value })}
                />
              </label>
              <label>
                Barcode
                <input
                  value={form.barcode}
                  onChange={(e) =>
                    setForm({ ...form, barcode: e.target.value })
                  }
                />
              </label>
              <label>
                Manufacturer
                <input
                  value={form.manufacturer}
                  onChange={(e) =>
                    setForm({ ...form, manufacturer: e.target.value })
                  }
                />
              </label>
              <label>
                HSN code
                <input
                  value={form.hsnCode}
                  onChange={(e) =>
                    setForm({ ...form, hsnCode: e.target.value })
                  }
                />
              </label>
              <label>
                Batch number *
                <input
                  required
                  value={form.batchNumber}
                  onChange={(e) =>
                    setForm({ ...form, batchNumber: e.target.value })
                  }
                />
              </label>
              <label>
                Expiry date *
                <input
                  required
                  type="date"
                  value={form.expiryDate}
                  onChange={(e) =>
                    setForm({ ...form, expiryDate: e.target.value })
                  }
                />
              </label>
              <label>
                Opening quantity *
                <input
                  required
                  type="number"
                  min="0"
                  value={form.quantity}
                  onChange={(e) =>
                    setForm({ ...form, quantity: toQuantity(e.target.value) })
                  }
                />
              </label>
              <label>
                Unit
                <select
                  value={form.unit}
                  onChange={(e) => setForm({ ...form, unit: e.target.value })}
                >
                  {!['STRIP', 'BOX', 'BOTTLE', 'TUBE', 'PIECE', 'TABLET', 'PACK', 'CARTON'].includes(form.unit) && (
                    <option>{form.unit}</option>
                  )}
                  <option>STRIP</option>
                  <option>BOX</option>
                  <option>BOTTLE</option>
                  <option>TUBE</option>
                  <option>PIECE</option>
                  <option>TABLET</option>
                  <option>PACK</option>
                  <option>CARTON</option>
                </select>
              </label>
              <label>
                MRP (₹) *
                <input
                  required
                  type="number"
                  min="0"
                  step="0.01"
                  value={form.mrpPaise ? form.mrpPaise / 100 : ""}
                  onChange={(e) =>
                    setForm({
                      ...form,
                      mrpPaise: rupeesToPaise(e.target.value),
                    })
                  }
                />
              </label>
              <label>
                Selling price (₹) *
                <input
                  required
                  type="number"
                  min="0"
                  step="0.01"
                  value={
                    form.sellingPricePaise ? form.sellingPricePaise / 100 : ""
                  }
                  onChange={(e) =>
                    setForm({
                      ...form,
                      sellingPricePaise: rupeesToPaise(e.target.value),
                    })
                  }
                />
              </label>
              <label>
                GST rate (%)
                <select
                  value={form.taxRate}
                  onChange={(e) =>
                    setForm({ ...form, taxRate: toRate(e.target.value) })
                  }
                >
                  <option value="0">0%</option>
                  <option value="5">5%</option>
                  <option value="12">12%</option>
                  <option value="18">18%</option>
                </select>
              </label>
              <label>
                Low-stock level
                <input
                  type="number"
                  min="0"
                  value={form.minStock}
                  onChange={(e) =>
                    setForm({ ...form, minStock: toQuantity(e.target.value) })
                  }
                />
              </label>
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setShowForm(false);
                  setEditing(null);
                  setForm(emptyProduct);
                }}
              >
                Cancel
              </button>
              <button className="primary-button" disabled={saving}>
                {saving ? "Saving…" : editing ? "Save changes" : "Save medicine"}
              </button>
            </div>
          </form>
        </div>
      )}
    </>
  );
}

const emptyCustomer: NewCustomer = {
  code: "",
  name: "",
  phone: "",
  address: "",
  creditLimitPaise: 0,
  customerType: "RETAIL",
  legalName: "",
  drugLicense20b: "",
  drugLicense21b: "",
  state: "",
  stateCode: "",
};

function CustomerAccounts({
  canManage,
  onChanged,
}: {
  canManage: boolean;
  onChanged: () => Promise<void>;
}) {
  const [tab, setTab] = useState<"accounts" | "returns">("accounts");
  const [customers, setCustomers] = useState<Customer[]>([]);
  const [selected, setSelected] = useState<Customer | null>(null);
  const [ledger, setLedger] = useState<CustomerLedgerEntry[]>([]);
  const [showCustomer, setShowCustomer] = useState(false);
  const [editingCustomer, setEditingCustomer] = useState<Customer | null>(null);
  const [customerForm, setCustomerForm] = useState<NewCustomer>(emptyCustomer);
  const [paymentAmount, setPaymentAmount] = useState(0);
  const [paymentMethod, setPaymentMethod] = useState("CASH");
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    const data = await listCustomers();
    setCustomers(data);
    if (selected)
      setSelected(data.find((item) => item.id === selected.id) ?? null);
  };
  useEffect(() => {
    void refresh().catch((error) => setMessage(String(error)));
  }, []);
  const selectCustomer = async (customer: Customer) => {
    setSelected(customer);
    try {
      setLedger(await getCustomerLedger(customer.id));
    } catch (error) {
      setMessage(String(error));
    }
  };
  const saveCustomer = async (event: React.FormEvent) => {
    event.preventDefault();
    try {
      setBusy(true);
      setMessage(null);
      if (editingCustomer) {
        await updateCustomer(editingCustomer.id, customerForm);
        await refresh();
        const data = await listCustomers();
        const updated = data.find((item) => item.id === editingCustomer.id);
        if (updated) await selectCustomer(updated);
      } else {
        const id = await createCustomer(customerForm);
        await refresh();
        const data = await listCustomers();
        const created = data.find((item) => item.id === id);
        if (created) await selectCustomer(created);
      }
      setCustomerForm(emptyCustomer);
      setEditingCustomer(null);
      setShowCustomer(false);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const pay = async () => {
    if (!selected || paymentAmount <= 0) return;
    try {
      setBusy(true);
      setMessage(null);
      await recordCustomerPayment(
        selected.id,
        paymentAmount,
        paymentMethod,
        "Counter collection",
      );
      await refresh();
      setLedger(await getCustomerLedger(selected.id));
      setPaymentAmount(0);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">CUSTOMERS & AFTER-SALES</span>
          <h1>Customer accounts</h1>
          <p>
            Credit balances, collections, statements and controlled returns.
          </p>
        </div>
        {canManage && tab === "accounts" && (
          <button
            className="primary-button"
            onClick={() => setShowCustomer(true)}
          >
            <Plus size={18} /> Add customer
          </button>
        )}
      </div>
      <div className="section-tabs">
        <button
          className={tab === "accounts" ? "active" : ""}
          onClick={() => setTab("accounts")}
        >
          Customer accounts
        </button>
        {canManage && (
          <button
            className={tab === "returns" ? "active" : ""}
            onClick={() => setTab("returns")}
          >
            Sales returns
          </button>
        )}
      </div>
      {message && (
        <div className="inline-alert purchase-alert">
          <AlertTriangle size={17} />
          {message}
          <button aria-label="Dismiss message" onClick={() => setMessage(null)}>
            <X size={15} />
          </button>
        </div>
      )}
      {tab === "accounts" ? (
        <div className="customer-grid">
          <section className="panel customer-list">
            <div className="panel-head">
              <div>
                <h2>Customers</h2>
                <p>{customers.length} active accounts</p>
              </div>
            </div>
            {customers.length ? (
              customers.map((customer) => (
                <button
                  key={customer.id}
                  className={selected?.id === customer.id ? "active" : ""}
                  onClick={() => void selectCustomer(customer)}
                >
                  <span className="customer-avatar">
                    {customer.name.slice(0, 2).toUpperCase()}
                  </span>
                  <span>
                    <b>{customer.name}</b>
                    <small>
                      {customer.code} · {customer.phone || "No phone"}
                    </small>
                  </span>
                  <span>
                    <b
                      className={
                        customer.outstandingPaise > 0 ? "due" : "clear"
                      }
                    >
                      {money(customer.outstandingPaise)}
                    </b>
                    <small>Outstanding</small>
                  </span>
                </button>
              ))
            ) : (
              <div className="empty-compact">
                <Users />
                <b>No customer accounts</b>
                <span>Add a customer to enable credit billing.</span>
              </div>
            )}
          </section>
          <section className="panel account-detail">
            {selected ? (
              <>
                <div className="account-hero">
                  <span className="customer-avatar large">
                    {selected.name.slice(0, 2).toUpperCase()}
                  </span>
                  <div>
                    <h2>{selected.name}</h2>
                    <p>
                      {selected.phone || "No phone"} · {selected.code}
                      {selected.customerType === "WHOLESALE" && (
                        <span className="channel-badge wholesale"> Wholesale</span>
                      )}
                    </p>
                  </div>
                  {canManage && (
                    <button
                      className="secondary-button"
                      style={{ marginLeft: "auto" }}
                      onClick={() => {
                        setEditingCustomer(selected);
                        setCustomerForm({
                          code: selected.code,
                          name: selected.name,
                          phone: selected.phone,
                          address: selected.address,
                          creditLimitPaise: selected.creditLimitPaise,
                          customerType: selected.customerType,
                          legalName: selected.legalName,
                          drugLicense20b: selected.drugLicense20b,
                          drugLicense21b: selected.drugLicense21b,
                          state: selected.state,
                          stateCode: selected.stateCode,
                        });
                        setShowCustomer(true);
                      }}
                    >
                      <Pencil size={15} /> Edit
                    </button>
                  )}
                </div>
                <div className="account-metrics">
                  <div>
                    <span>Outstanding</span>
                    <b className="due">{money(selected.outstandingPaise)}</b>
                  </div>
                  <div>
                    <span>Credit limit</span>
                    <b>{money(selected.creditLimitPaise)}</b>
                  </div>
                  <div>
                    <span>Available</span>
                    <b className="clear">
                      {money(
                        Math.max(
                          0,
                          selected.creditLimitPaise - selected.outstandingPaise,
                        ),
                      )}
                    </b>
                  </div>
                </div>
                {canManage && selected.outstandingPaise > 0 && (
                  <div className="collection-box">
                    <label>
                      Receive payment ₹
                      <input
                        type="number"
                        min=".01"
                        max={selected.outstandingPaise / 100}
                        step=".01"
                        value={paymentAmount ? paymentAmount / 100 : ""}
                        onChange={(event) =>
                          setPaymentAmount(rupeesToPaise(event.target.value))
                        }
                      />
                    </label>
                    <label>
                      Method
                      <select
                        value={paymentMethod}
                        onChange={(event) =>
                          setPaymentMethod(event.target.value)
                        }
                      >
                        <option>CASH</option>
                        <option>UPI</option>
                        <option>CARD</option>
                        <option>BANK</option>
                      </select>
                    </label>
                    <button
                      className="primary-button"
                      disabled={busy || paymentAmount <= 0}
                      onClick={() => void pay()}
                    >
                      Record payment
                    </button>
                  </div>
                )}
                <div className="ledger-head">
                  <h3>Account ledger</h3>
                  <span>{ledger.length} entries</span>
                </div>
                <div className="ledger-list">
                  {ledger.length ? (
                    ledger.map((entry) => (
                      <div key={entry.id}>
                        <span
                          className={`ledger-icon ${entry.amountPaise < 0 ? "credit" : "debit"}`}
                        >
                          {entry.amountPaise < 0 ? "↓" : "↑"}
                        </span>
                        <span>
                          <b>{entry.entryType.replaceAll("_", " ")}</b>
                          <small>
                            {entry.reference} · {shortDate(entry.createdAt)}
                          </small>
                        </span>
                        <strong
                          className={entry.amountPaise < 0 ? "clear" : "due"}
                        >
                          {entry.amountPaise < 0 ? "−" : "+"}
                          {money(Math.abs(entry.amountPaise))}
                        </strong>
                      </div>
                    ))
                  ) : (
                    <div className="empty-compact">
                      <ReceiptIndianRupee />
                      <b>No ledger activity</b>
                      <span>Credit sales and payments appear here.</span>
                    </div>
                  )}
                </div>
              </>
            ) : (
              <div className="empty-account">
                <Users />
                <h2>Select a customer</h2>
                <p>
                  View credit availability, receive payments, and inspect ledger
                  history.
                </p>
              </div>
            )}
          </section>
        </div>
      ) : (
        <SalesReturns
          onChanged={async () => {
            await refresh().catch((error) => setMessage(String(error)));
            await onChanged();
          }}
        />
      )}
      {canManage && showCustomer && (
        <div className="modal-backdrop">
          <form
            className="product-modal"
            onSubmit={(event) => void saveCustomer(event)}
          >
            <div className="modal-head">
              <div>
                <h2>{editingCustomer ? "Edit customer" : "Add customer account"}</h2>
                <p>Credit is always enforced by the local database.</p>
              </div>
              <button
                type="button"
                aria-label="Close customer form"
                data-modal-close
                onClick={() => {
                  setShowCustomer(false);
                  setEditingCustomer(null);
                  setCustomerForm(emptyCustomer);
                }}
              >
                <X />
              </button>
            </div>
            <div className="form-grid">
              <label className="full-field">
                Account type
                <div className="channel-toggle">
                  <button
                    type="button"
                    className={`mode-btn${customerForm.customerType === "RETAIL" ? " mode-active" : ""}`}
                    onClick={() =>
                      setCustomerForm({ ...customerForm, customerType: "RETAIL" })
                    }
                  >
                    🏪 Retail
                  </button>
                  <button
                    type="button"
                    className={`mode-btn${customerForm.customerType === "WHOLESALE" ? " mode-active" : ""}`}
                    onClick={() =>
                      setCustomerForm({ ...customerForm, customerType: "WHOLESALE" })
                    }
                  >
                    🏭 Wholesale
                  </button>
                </div>
              </label>
              <label>
                Customer code *
                <input
                  required
                  value={customerForm.code}
                  onChange={(event) =>
                    setCustomerForm({ ...customerForm, code: event.target.value })
                  }
                />
              </label>
              <label>
                Full name *
                <input
                  required
                  value={customerForm.name}
                  onChange={(event) =>
                    setCustomerForm({ ...customerForm, name: event.target.value })
                  }
                />
              </label>
              <label>
                Phone
                <input
                  value={customerForm.phone}
                  onChange={(event) =>
                    setCustomerForm({ ...customerForm, phone: event.target.value })
                  }
                />
              </label>
              <label>
                Credit limit ₹
                <input
                  type="number"
                  min="0"
                  step=".01"
                  value={
                    customerForm.creditLimitPaise
                      ? customerForm.creditLimitPaise / 100
                      : ""
                  }
                  onChange={(event) =>
                    setCustomerForm({
                      ...customerForm,
                      creditLimitPaise: rupeesToPaise(event.target.value),
                    })
                  }
                />
              </label>
              <label className="full-field">
                Address
                <textarea
                  value={customerForm.address}
                  onChange={(event) =>
                    setCustomerForm({ ...customerForm, address: event.target.value })
                  }
                />
              </label>
              {customerForm.customerType === "WHOLESALE" && (
                <>
                  <label className="full-field">
                    Legal / firm name
                    <input
                      value={customerForm.legalName}
                      onChange={(event) =>
                        setCustomerForm({
                          ...customerForm,
                          legalName: event.target.value,
                        })
                      }
                    />
                  </label>
                  <label>
                    Drug Licence 20B *
                    <input
                      required={customerForm.customerType === "WHOLESALE"}
                      value={customerForm.drugLicense20b}
                      onChange={(event) =>
                        setCustomerForm({
                          ...customerForm,
                          drugLicense20b: event.target.value,
                        })
                      }
                    />
                  </label>
                  <label>
                    Drug Licence 21B
                    <input
                      value={customerForm.drugLicense21b}
                      onChange={(event) =>
                        setCustomerForm({
                          ...customerForm,
                          drugLicense21b: event.target.value,
                        })
                      }
                    />
                  </label>
                  <label>
                    State
                    <input
                      value={customerForm.state}
                      onChange={(event) =>
                        setCustomerForm({
                          ...customerForm,
                          state: event.target.value,
                        })
                      }
                    />
                  </label>
                  <label>
                    State code
                    <input
                      value={customerForm.stateCode}
                      onChange={(event) =>
                        setCustomerForm({
                          ...customerForm,
                          stateCode: event.target.value,
                        })
                      }
                    />
                  </label>
                </>
              )}
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setShowCustomer(false);
                  setEditingCustomer(null);
                  setCustomerForm(emptyCustomer);
                }}
              >
                Cancel
              </button>
              <button className="primary-button" disabled={busy}>
                {busy ? "Saving…" : editingCustomer ? "Save changes" : "Save customer"}
              </button>
            </div>
          </form>
        </div>
      )}
    </>
  );
}

function SalesReturns({ onChanged }: { onChanged: () => Promise<void> }) {
  const [query, setQuery] = useState("");
  const [sales, setSales] = useState<ReturnableSale[]>([]);
  const [selected, setSelected] = useState<ReturnableSale | null>(null);
  const [quantities, setQuantities] = useState<Record<number, number>>({});
  const [resalable, setResalable] = useState<Record<number, boolean>>({});
  const [reason, setReason] = useState("");
  const [refundMethod, setRefundMethod] = useState("CASH");
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<SaleReturnResult | null>(null);
  const search = async () => {
    try {
      setMessage(null);
      const data = await listReturnableSales(query);
      setSales(data);
      setSelected(null);
    } catch (error) {
      setMessage(String(error));
    }
  };
  useEffect(() => {
    void search();
  }, []);
  const choose = (sale: ReturnableSale) => {
    setSelected(sale);
    setQuantities({});
    // An invoice that still carries debt should be settled against the customer's balance:
    // refunding cash on unpaid credit pays the customer while leaving the debt in place.
    setRefundMethod(
      sale.paymentStatus === "UNPAID" || sale.paymentStatus === "PARTIALLY_PAID"
        ? "CREDIT_ADJUSTMENT"
        : "CASH",
    );
    setResalable(
      Object.fromEntries(sale.items.map((item) => [item.saleItemId, true])),
    );
  };
  const refundEstimate =
    selected?.items.reduce(
      (sum, item) =>
        sum +
        Math.round(item.unitPricePaise * (quantities[item.saleItemId] ?? 0)),
      0,
    ) ?? 0;
  const submit = async () => {
    if (!selected) return;
    const items = selected.items
      .filter((item) => (quantities[item.saleItemId] ?? 0) > 0)
      .map((item) => ({
        saleItemId: item.saleItemId,
        quantity: quantities[item.saleItemId],
        resalable: resalable[item.saleItemId] ?? true,
      }));
    try {
      setBusy(true);
      setMessage(null);
      const posted = await processSaleReturn({
        saleId: selected.saleId,
        reason,
        refundMethod,
        items,
      });
      setResult(posted);
      setSelected(null);
      setReason("");
      await search();
      // A resalable return puts stock back and a credit adjustment moves the customer
      // balance, so everything the rest of the app is holding is now stale.
      await onChanged();
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <div className="return-search">
        <div className="table-search">
          <Search size={18} />
          <input
            placeholder="Invoice number or customer"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void search();
            }}
          />
        </div>
        <button className="secondary-button" onClick={() => void search()}>
          Find invoice
        </button>
      </div>
      {message && (
        <div className="inline-alert purchase-alert">
          <AlertTriangle size={17} />
          {message}
        </div>
      )}
      <div className="returns-grid">
        <section className="panel return-sales">
          <div className="panel-head">
            <div>
              <h2>Eligible invoices</h2>
              <p>Newest finalized sales first</p>
            </div>
          </div>
          {sales.length ? (
            sales.map((sale) => (
              <button
                className={selected?.saleId === sale.saleId ? "active" : ""}
                key={sale.saleId}
                onClick={() => choose(sale)}
              >
                <span>
                  <b>{sale.invoiceNumber}</b>
                  <small>
                    {sale.customerName} · {shortDate(sale.createdAt)}
                  </small>
                </span>
                <span>
                  <b>{money(sale.totalPaise)}</b>
                  <small>{sale.items.length} items</small>
                </span>
              </button>
            ))
          ) : (
            <div className="empty-compact">
              <ReceiptIndianRupee />
              <b>No returnable invoices</b>
              <span>Try another invoice or customer.</span>
            </div>
          )}
        </section>
        <section className="panel return-detail">
          {selected ? (
            <>
              <div className="panel-head">
                <div>
                  <h2>{selected.invoiceNumber}</h2>
                  <p>Select exact return quantities.</p>
                </div>
              </div>
              <div className="return-items">
                {selected.items.map((item) => {
                  const remaining = item.quantity - item.returnedQuantity;
                  return (
                    <div key={item.saleItemId}>
                      <span>
                        <b>{item.productName}</b>
                        <small>
                          Batch {item.batchNumber} · {remaining} remaining
                        </small>
                      </span>
                      <label>
                        Qty
                        <input
                          type="number"
                          min="0"
                          max={remaining}
                          value={quantities[item.saleItemId] ?? 0}
                          onChange={(event) =>
                            setQuantities({
                              ...quantities,
                              [item.saleItemId]: Math.min(
                                remaining,
                                toQuantity(event.target.value),
                              ),
                            })
                          }
                        />
                      </label>
                      <label className="check-label">
                        <input
                          type="checkbox"
                          checked={resalable[item.saleItemId] ?? true}
                          onChange={(event) =>
                            setResalable({
                              ...resalable,
                              [item.saleItemId]: event.target.checked,
                            })
                          }
                        />{" "}
                        Resalable
                      </label>
                    </div>
                  );
                })}
              </div>
              <div className="return-form">
                <label>
                  Reason *
                  <input
                    value={reason}
                    onChange={(event) => setReason(event.target.value)}
                    placeholder="e.g. Customer returned unopened medicine"
                  />
                </label>
                <label>
                  Refund method
                  <select
                    value={refundMethod}
                    onChange={(event) => setRefundMethod(event.target.value)}
                  >
                    <option value="CASH">Cash</option>
                    <option value="UPI">UPI</option>
                    <option value="CARD">Card</option>
                    <option value="CREDIT_ADJUSTMENT">Credit adjustment</option>
                  </select>
                </label>
              </div>
              {(selected.paymentStatus === "UNPAID" ||
                selected.paymentStatus === "PARTIALLY_PAID") &&
                refundMethod !== "CREDIT_ADJUSTMENT" && (
                  <div className="inline-alert">
                    <AlertTriangle size={17} />
                    This invoice is still unpaid. Refunding by{" "}
                    {refundMethod.toLowerCase()} pays the customer without reducing
                    what they owe — choose “Credit adjustment” to settle the balance
                    instead.
                  </div>
                )}
              <div className="return-total">
                <span>Estimated refund</span>
                <b>{money(refundEstimate)}</b>
              </div>
              <button
                className="pay-button"
                disabled={busy || !reason.trim() || refundEstimate <= 0}
                onClick={() => void submit()}
              >
                {busy ? "Processing…" : "Post return & refund"}
              </button>
            </>
          ) : (
            <div className="empty-account">
              <ReceiptIndianRupee />
              <h2>Select an invoice</h2>
              <p>Previously returned quantities are automatically excluded.</p>
            </div>
          )}
        </section>
      </div>
      {result && (
        <div className="modal-backdrop">
          <div className="success-modal">
            <span className="success-mark">✓</span>
            <h2>Return posted</h2>
            <p>
              Credit note <b>{result.returnNumber}</b> was recorded.
            </p>
            <strong>{money(result.refundPaise)}</strong>
            <div>
              <button
                className="primary-button"
                data-modal-close
                onClick={() => setResult(null)}
              >
                Done
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

const emptySupplier: NewSupplier = {
  code: "",
  name: "",
  contactPerson: "",
  phone: "",
  gstin: "",
  drugLicense: "",
  address: "",
};

function StockTransfer({
  products,
  onChanged,
}: {
  products: Product[];
  onChanged: () => Promise<void>;
}) {
  const [fromChannel, setFromChannel] = useState<"RETAIL" | "WHOLESALE">("RETAIL");
  const [productId, setProductId] = useState(0);
  const [batches, setBatches] = useState<Product[]>([]);
  const [batchId, setBatchId] = useState(0);
  const [quantity, setQuantity] = useState<number>(0);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);

  const toChannel: "RETAIL" | "WHOLESALE" =
    fromChannel === "RETAIL" ? "WHOLESALE" : "RETAIL";

  useEffect(() => {
    if (!productId) { setBatches([]); setBatchId(0); return; }
    listProductBatches(productId, fromChannel)
      .then((data) => { setBatches(data); setBatchId(data[0]?.batchId ?? 0); })
      .catch((err) => setMessage(String(err)));
  }, [productId, fromChannel]);

  const selectedBatch = batches.find((b) => b.batchId === batchId);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!batchId || quantity <= 0) {
      setMessage("Select a batch and enter a positive quantity.");
      return;
    }
    if (selectedBatch && quantity > selectedBatch.currentStock) {
      setMessage(`Only ${selectedBatch.currentStock} ${selectedBatch.unit} available in this batch.`);
      return;
    }
    try {
      setBusy(true);
      setMessage(null);
      setSuccess(null);
      await transferStock(batchId, quantity, toChannel, reason || "Manual transfer");
      setSuccess(
        `Transferred ${quantity} units to ${toChannel === "RETAIL" ? "retail" : "wholesale"} stock.`,
      );
      setQuantity(0);
      setReason("");
      await onChanged();
      // Refresh batches to show updated stock
      const data = await listProductBatches(productId, fromChannel);
      setBatches(data);
    } catch (err) {
      setMessage(String(err));
    } finally {
      setBusy(false);
    }
  };

  const uniqueProducts = Array.from(
    new Map(products.map((p) => [p.id, p])).values(),
  );

  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">STOCK MANAGEMENT</span>
          <h1>Stock Transfer</h1>
          <p>Move batch stock between retail and wholesale channels.</p>
        </div>
      </div>
      {message && (
        <div className="inline-alert purchase-alert">
          <AlertTriangle size={17} />
          {message}
          <button aria-label="Dismiss" onClick={() => setMessage(null)}><X size={15} /></button>
        </div>
      )}
      {success && (
        <div className="inline-alert" style={{ background: "var(--green-50)", borderColor: "var(--green-300)" }}>
          <ShieldCheck size={17} />
          {success}
          <button aria-label="Dismiss" onClick={() => setSuccess(null)}><X size={15} /></button>
        </div>
      )}
      <form className="panel purchase-main" style={{ maxWidth: 560 }} onSubmit={(e) => void submit(e)}>
        <div className="form-grid">
          <label className="full-field">
            Transfer direction
            <div className="channel-toggle" style={{ marginTop: 6 }}>
              <button
                type="button"
                className={`mode-btn${fromChannel === "RETAIL" ? " mode-active" : ""}`}
                onClick={() => { setFromChannel("RETAIL"); setProductId(0); }}
              >
                🏪 Retail → 🏭 Wholesale
              </button>
              <button
                type="button"
                className={`mode-btn${fromChannel === "WHOLESALE" ? " mode-active" : ""}`}
                onClick={() => { setFromChannel("WHOLESALE"); setProductId(0); }}
              >
                🏭 Wholesale → 🏪 Retail
              </button>
            </div>
          </label>
          <label className="full-field">
            Medicine
            <select
              value={productId}
              onChange={(e) => { setProductId(Number(e.target.value)); }}
              required
            >
              <option value="0">— select product —</option>
              {uniqueProducts.map((p) => (
                <option key={p.id} value={p.id}>{p.name}</option>
              ))}
            </select>
          </label>
          {batches.length > 0 && (
            <label className="full-field">
              Batch ({fromChannel === "RETAIL" ? "🏪 Retail" : "🏭 Wholesale"} stock)
              <select
                value={batchId}
                onChange={(e) => setBatchId(Number(e.target.value))}
                required
              >
                {batches.map((b) => (
                  <option key={b.batchId} value={b.batchId ?? undefined}>
                    {b.batchNumber} · Exp {b.expiryDate ? shortDate(b.expiryDate) : "—"} · {b.currentStock} {b.unit}
                  </option>
                ))}
              </select>
            </label>
          )}
          {batches.length > 0 && (
            <label>
              Quantity to transfer
              <input
                type="number"
                min="0.001"
                step="any"
                max={selectedBatch?.currentStock ?? undefined}
                value={quantity || ""}
                onChange={(e) => setQuantity(Number(e.target.value))}
                required
              />
              {selectedBatch && (
                <small>Max {selectedBatch.currentStock} {selectedBatch.unit}</small>
              )}
            </label>
          )}
          <label className="full-field">
            Reason (optional)
            <input
              value={reason}
              placeholder="e.g. Channel rebalancing"
              onChange={(e) => setReason(e.target.value)}
            />
          </label>
        </div>
        <div className="modal-actions" style={{ paddingTop: 8 }}>
          <button
            className="primary-button"
            disabled={busy || !batchId || quantity <= 0}
          >
            {busy ? "Transferring…" : `Transfer to ${toChannel === "RETAIL" ? "🏪 Retail" : "🏭 Wholesale"}`}
          </button>
        </div>
      </form>
    </>
  );
}

function Purchases({
  products,
  onChanged,
}: {
  products: Product[];
  onChanged: () => Promise<void>;
}) {
  const [suppliers, setSuppliers] = useState<Supplier[]>([]);
  const [supplierId, setSupplierId] = useState(0);
  const [purchaseChannel, setPurchaseChannel] = useState<"RETAIL" | "WHOLESALE">("RETAIL");
  const [invoiceNumber, setInvoiceNumber] = useState("");
  const [invoiceDate, setInvoiceDate] = useState(isoDate());
  const [paymentStatus, setPaymentStatus] = useState<"PAID" | "CREDIT">(
    "CREDIT",
  );
  const [lines, setLines] = useState<PurchaseLine[]>([]);
  const [productId, setProductId] = useState(0);
  const [showSupplier, setShowSupplier] = useState(false);
  const [supplierForm, setSupplierForm] = useState<NewSupplier>(emptySupplier);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [result, setResult] = useState<PurchaseResult | null>(null);

  const refreshSuppliers = async () => {
    const data = await listSuppliers();
    setSuppliers(data);
    if (!supplierId && data.length) setSupplierId(data[0].id);
  };
  useEffect(() => {
    void refreshSuppliers().catch((error) => setMessage(String(error)));
  }, []);

  const addLine = () => {
    const product = products.find((item) => item.id === productId);
    if (!product) return;
    setLines((current) => [
      ...current,
      {
        productId: product.id,
        productName: product.name,
        batchNumber: "",
        expiryDate: "",
        quantity: 1,
        freeQuantity: 0,
        purchaseRatePaise: Math.max(
          0,
          Math.round(product.sellingPricePaise * 0.7),
        ),
        mrpPaise: product.mrpPaise,
        sellingPricePaise: product.sellingPricePaise,
        taxRate: product.taxRate,
        discountPaise: 0,
        channel: purchaseChannel ?? "RETAIL",
      },
    ]);
    setProductId(0);
  };
  const updateLine = (index: number, changes: Partial<PurchaseLine>) =>
    setLines((current) =>
      current.map((line, lineIndex) =>
        lineIndex === index ? { ...line, ...changes } : line,
      ),
    );
  const subtotal = lines.reduce(
    (sum, line) => sum + Math.round(line.purchaseRatePaise * line.quantity),
    0,
  );
  const discount = lines.reduce((sum, line) => sum + line.discountPaise, 0);
  const tax = lines.reduce(
    (sum, line) =>
      sum +
      Math.round(
        ((line.purchaseRatePaise * line.quantity - line.discountPaise) *
          line.taxRate) /
          100,
      ),
    0,
  );
  const total = subtotal - discount + tax;

  const saveSupplier = async (event: React.FormEvent) => {
    event.preventDefault();
    try {
      setBusy(true);
      setMessage(null);
      const id = await createSupplier(supplierForm);
      await refreshSuppliers();
      setSupplierId(id);
      setSupplierForm(emptySupplier);
      setShowSupplier(false);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const submitPurchase = async () => {
    if (!supplierId || !invoiceNumber.trim() || !lines.length) {
      setMessage(
        "Choose a supplier, enter its invoice number, and add at least one item.",
      );
      return;
    }
    if (
      lines.some(
        (line) =>
          !line.batchNumber.trim() || !line.expiryDate || line.quantity <= 0,
      )
    ) {
      setMessage(
        "Every item needs a batch, expiry date, and positive quantity.",
      );
      return;
    }
    try {
      setBusy(true);
      setMessage(null);
      const posted = await postPurchase({
        supplierId,
        supplierInvoiceNumber: invoiceNumber,
        supplierInvoiceDate: invoiceDate,
        paymentStatus,
        items: lines.map((line) => ({ ...line, channel: purchaseChannel })),
      });
      setResult(posted);
      setLines([]);
      setInvoiceNumber("");
      await Promise.all([onChanged(), refreshSuppliers()]);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">SUPPLY & RECEIVING</span>
          <h1>New purchase</h1>
          <p>Post supplier invoices and receive batch stock atomically.</p>
        </div>
        <div className="channel-toggle">
          <button
            className={`mode-btn${purchaseChannel === "RETAIL" ? " mode-active" : ""}`}
            onClick={() => setPurchaseChannel("RETAIL")}
          >
            🏪 Retail stock
          </button>
          <button
            className={`mode-btn${purchaseChannel === "WHOLESALE" ? " mode-active" : ""}`}
            onClick={() => setPurchaseChannel("WHOLESALE")}
          >
            🏭 Wholesale stock
          </button>
        </div>
        <button
          className="secondary-button"
          onClick={() => setShowSupplier(true)}
        >
          <Plus size={18} /> Add supplier
        </button>
      </div>
      {message && (
        <div className="inline-alert purchase-alert">
          <AlertTriangle size={17} />
          {message}
          <button aria-label="Dismiss message" onClick={() => setMessage(null)}>
            <X size={15} />
          </button>
        </div>
      )}
      <div className="purchase-grid">
        <section className="panel purchase-main">
          <div className="purchase-meta">
            <label>
              Supplier *
              <select
                value={supplierId}
                onChange={(event) => setSupplierId(Number(event.target.value))}
              >
                <option value="0">Select supplier</option>
                {suppliers.map((supplier) => (
                  <option key={supplier.id} value={supplier.id}>
                    {supplier.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Supplier invoice no. *
              <input
                value={invoiceNumber}
                onChange={(event) => setInvoiceNumber(event.target.value)}
                placeholder="e.g. WD-45821"
              />
            </label>
            <label>
              Invoice date *
              <input
                type="date"
                value={invoiceDate}
                onChange={(event) => setInvoiceDate(event.target.value)}
              />
            </label>
            <label>
              Payment
              <select
                value={paymentStatus}
                onChange={(event) =>
                  setPaymentStatus(event.target.value as "PAID" | "CREDIT")
                }
              >
                <option value="CREDIT">On credit</option>
                <option value="PAID">Paid</option>
              </select>
            </label>
          </div>
          <div className="purchase-add">
            <select
              value={productId}
              onChange={(event) => setProductId(Number(event.target.value))}
            >
              <option value="0">Choose medicine to receive…</option>
              {products.map((product) => (
                <option key={product.id} value={product.id}>
                  {product.name} — {product.genericName}
                </option>
              ))}
            </select>
            <button
              className="primary-button"
              disabled={!productId}
              onClick={addLine}
            >
              <Plus size={17} /> Add item
            </button>
          </div>
          <div className="purchase-lines">
            {lines.length ? (
              lines.map((line, index) => (
                <article
                  className="purchase-line"
                  key={`${line.productId}-${index}`}
                >
                  <div className="purchase-line-title">
                    <div>
                      <b>{line.productName}</b>
                      <small>Item {index + 1}</small>
                    </div>
                    <button
                      aria-label={`Remove ${line.productName}`}
                      onClick={() =>
                        setLines((current) =>
                          current.filter((_, lineIndex) => lineIndex !== index),
                        )
                      }
                    >
                      <Trash2 size={17} />
                    </button>
                  </div>
                  <div className="purchase-line-fields">
                    <label>
                      Batch *
                      <input
                        value={line.batchNumber}
                        onChange={(event) =>
                          updateLine(index, { batchNumber: event.target.value })
                        }
                      />
                    </label>
                    <label>
                      Expiry *
                      <input
                        type="date"
                        value={line.expiryDate}
                        onChange={(event) =>
                          updateLine(index, { expiryDate: event.target.value })
                        }
                      />
                    </label>
                    <label>
                      Quantity *
                      <input
                        type="number"
                        min="1"
                        value={line.quantity}
                        onChange={(event) =>
                          updateLine(index, {
                            quantity: toQuantity(event.target.value),
                          })
                        }
                      />
                    </label>
                    <label>
                      Free qty
                      <input
                        type="number"
                        min="0"
                        value={line.freeQuantity}
                        onChange={(event) =>
                          updateLine(index, {
                            freeQuantity: toQuantity(event.target.value),
                          })
                        }
                      />
                    </label>
                    <label>
                      Purchase rate ₹
                      <input
                        type="number"
                        min="0"
                        step=".01"
                        value={line.purchaseRatePaise / 100}
                        onChange={(event) =>
                          updateLine(index, {
                            purchaseRatePaise: rupeesToPaise(event.target.value),
                          })
                        }
                      />
                    </label>
                    <label>
                      MRP ₹
                      <input
                        type="number"
                        min="0"
                        step=".01"
                        value={line.mrpPaise / 100}
                        onChange={(event) =>
                          updateLine(index, {
                            mrpPaise: rupeesToPaise(event.target.value),
                          })
                        }
                      />
                    </label>
                    <label>
                      Selling price ₹
                      <input
                        type="number"
                        min="0"
                        step=".01"
                        value={line.sellingPricePaise / 100}
                        onChange={(event) =>
                          updateLine(index, {
                            sellingPricePaise: rupeesToPaise(event.target.value),
                          })
                        }
                      />
                    </label>
                    <label>
                      GST
                      <select
                        value={line.taxRate}
                        onChange={(event) =>
                          updateLine(index, {
                            taxRate: toRate(event.target.value),
                          })
                        }
                      >
                        <option value="0">0%</option>
                        <option value="5">5%</option>
                        <option value="12">12%</option>
                        <option value="18">18%</option>
                      </select>
                    </label>
                  </div>
                </article>
              ))
            ) : (
              <div className="empty-purchase">
                <Truck />
                <b>No purchase items</b>
                <span>Choose a medicine above to receive a batch.</span>
              </div>
            )}
          </div>
        </section>
        <aside className="panel purchase-summary">
          <h2>Purchase summary</h2>
          <p>{lines.length} line items</p>
          <div className="totals">
            <div>
              <span>Subtotal</span>
              <b>{money(subtotal)}</b>
            </div>
            <div>
              <span>Discount</span>
              <b>− {money(discount)}</b>
            </div>
            <div>
              <span>GST</span>
              <b>{money(tax)}</b>
            </div>
            <div className="grand-total">
              <span>Invoice total</span>
              <strong>{money(total)}</strong>
            </div>
          </div>
          <button
            className="pay-button"
            disabled={busy || !lines.length}
            onClick={() => void submitPurchase()}
          >
            {busy ? (
              "Posting…"
            ) : (
              <>
                Post purchase <span>{money(total)}</span>
              </>
            )}
          </button>
          <small className="purchase-note">
            Posting updates every batch, stock movement and supplier balance in
            one transaction.
          </small>
          {suppliers.length === 0 && (
            <button
              className="supplier-empty-link"
              onClick={() => setShowSupplier(true)}
            >
              Add your first supplier
            </button>
          )}
        </aside>
      </div>
      {showSupplier && (
        <div className="modal-backdrop">
          <form
            className="product-modal supplier-modal"
            onSubmit={(event) => void saveSupplier(event)}
          >
            <div className="modal-head">
              <div>
                <h2>Add supplier</h2>
                <p>Business and pharmaceutical licence details.</p>
              </div>
              <button type="button" aria-label="Close supplier form" data-modal-close onClick={() => setShowSupplier(false)}>
                <X />
              </button>
            </div>
            <div className="form-grid">
              <label>
                Supplier code *
                <input
                  required
                  value={supplierForm.code}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      code: event.target.value,
                    })
                  }
                />
              </label>
              <label>
                Business name *
                <input
                  required
                  value={supplierForm.name}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      name: event.target.value,
                    })
                  }
                />
              </label>
              <label>
                Contact person
                <input
                  value={supplierForm.contactPerson}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      contactPerson: event.target.value,
                    })
                  }
                />
              </label>
              <label>
                Phone
                <input
                  value={supplierForm.phone}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      phone: event.target.value,
                    })
                  }
                />
              </label>
              <label>
                GSTIN
                <input
                  value={supplierForm.gstin}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      gstin: event.target.value.toUpperCase(),
                    })
                  }
                />
              </label>
              <label>
                Drug licence
                <input
                  value={supplierForm.drugLicense}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      drugLicense: event.target.value,
                    })
                  }
                />
              </label>
              <label className="full-field">
                Address
                <textarea
                  value={supplierForm.address}
                  onChange={(event) =>
                    setSupplierForm({
                      ...supplierForm,
                      address: event.target.value,
                    })
                  }
                />
              </label>
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => setShowSupplier(false)}
              >
                Cancel
              </button>
              <button className="primary-button" disabled={busy}>
                {busy ? "Saving…" : "Save supplier"}
              </button>
            </div>
          </form>
        </div>
      )}
      {result && (
        <div className="modal-backdrop">
          <div className="success-modal">
            <span className="success-mark">✓</span>
            <h2>Purchase posted</h2>
            <p>
              <b>{result.purchaseNumber}</b> was received into stock.
            </p>
            <strong>{money(result.totalPaise)}</strong>
            <div>
              <button
                className="primary-button"
                data-modal-close
                onClick={() => setResult(null)}
              >
                New purchase
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

const emptyUser: NewUser = {
  username: "",
  displayName: "",
  password: "",
  role: "CASHIER",
};

function ReportsCenter({
  canAdjust,
  onStockChanged,
  onEditSale,
}: {
  canAdjust: boolean;
  onStockChanged: () => Promise<void>;
  onEditSale: (saleId: number) => void;
}) {
  const today = isoDate();
  const initial = isoDate(new Date(Date.now() - 29 * 86400000));
  const [tab, setTab] = useState<"sales" | "expiry">("sales");
  const [startDate, setStartDate] = useState(initial);
  const [endDate, setEndDate] = useState(today);
  const [report, setReport] = useState<ReportData | null>(null);
  const [days, setDays] = useState(90);
  const [batches, setBatches] = useState<ExpiryBatch[]>([]);
  const [adjusting, setAdjusting] = useState<ExpiryBatch | null>(null);
  const [delta, setDelta] = useState(0);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const loadReport = async () => {
    try {
      setBusy(true);
      setMessage(null);
      setReport(await getSalesReport(startDate, endDate));
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const loadExpiry = async () => {
    try {
      setBusy(true);
      setMessage(null);
      setBatches(await listExpiryBatches(days));
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    void loadReport();
  }, []);
  useEffect(() => {
    if (tab === "expiry") void loadExpiry();
  }, [tab, days]);
  const exportCsv = async () => {
    try {
      setBusy(true);
      const path = await exportSalesCsv(startDate, endDate);
      setMessage(`CSV saved to ${path}`);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const saveAdjustment = async () => {
    if (!adjusting) return;
    try {
      setBusy(true);
      setMessage(null);
      await adjustStock(adjusting.batchId, delta, reason);
      setAdjusting(null);
      setDelta(0);
      setReason("");
      await Promise.all([loadExpiry(), onStockChanged()]);
      setMessage("Stock adjustment posted and audited.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const maxDaily = Math.max(
    1,
    ...(report?.dailySales.map((item) => item.totalPaise) ?? []),
  );
  const maxProduct = Math.max(
    1,
    ...(report?.topProducts.map((item) => item.totalPaise) ?? []),
  );
  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">INSIGHTS & CONTROL</span>
          <h1>Reports and stock control</h1>
          <p>Pre-aggregated local insights with traceable inventory actions.</p>
        </div>
        {tab === "sales" && (
          <button
            className="secondary-button"
            disabled={busy}
            onClick={() => void exportCsv()}
          >
            <FileDown size={17} /> Export CSV
          </button>
        )}
      </div>
      <div className="section-tabs">
        <button
          className={tab === "sales" ? "active" : ""}
          onClick={() => setTab("sales")}
        >
          Sales overview
        </button>
        <button
          className={tab === "expiry" ? "active" : ""}
          onClick={() => setTab("expiry")}
        >
          Expiry & adjustments
        </button>
      </div>
      {message && (
        <div
          className={`settings-message ${message.includes("posted") || message.includes("saved") ? "success" : ""}`}
        >
          <AlertTriangle size={16} />
          {message}
          <button aria-label="Dismiss message" onClick={() => setMessage(null)}>
            <X size={15} />
          </button>
        </div>
      )}
      {tab === "sales" ? (
        <>
          <div className="report-filters">
            <label>
              From
              <input
                type="date"
                value={startDate}
                onChange={(event) => setStartDate(event.target.value)}
              />
            </label>
            <label>
              To
              <input
                type="date"
                value={endDate}
                onChange={(event) => setEndDate(event.target.value)}
              />
            </label>
            <button
              className="primary-button"
              disabled={busy}
              onClick={() => void loadReport()}
            >
              <SlidersHorizontal size={16} />
              {busy ? "Loading…" : "Apply dates"}
            </button>
          </div>
          <div className="report-kpis">
            <article>
              <span>Gross sales</span>
              <b>{money(report?.grossSalesPaise ?? 0)}</b>
              <small>{report?.invoiceCount ?? 0} finalized invoices</small>
            </article>
            <article>
              <span>Returns</span>
              <b className="due">{money(report?.returnsPaise ?? 0)}</b>
              <small>Posted credit notes</small>
            </article>
            <article>
              <span>Net sales</span>
              <b className="clear">{money(report?.netSalesPaise ?? 0)}</b>
              <small>Gross minus returns</small>
            </article>
            <article>
              <span>Average bill</span>
              <b>{money(report?.averageBillPaise ?? 0)}</b>
              <small>Per finalized invoice</small>
            </article>
          </div>
          <div className="report-charts">
            <section className="panel">
              <div className="panel-head">
                <div>
                  <h2>Daily sales trend</h2>
                  <p>Revenue by finalized date</p>
                </div>
              </div>
              <div className="daily-chart">
                {report?.dailySales.length ? (
                  report.dailySales.map((item) => (
                    <div
                      key={item.date}
                      title={`${item.date}: ${money(item.totalPaise)}`}
                    >
                      <span
                        style={{
                          height: `${Math.max(5, (item.totalPaise / maxDaily) * 100)}%`,
                        }}
                      />
                      <small>{new Date(item.date).getDate()}</small>
                    </div>
                  ))
                ) : (
                  <div className="empty-compact">
                    <BarChart3 />
                    <b>No sales in this period</b>
                    <span>Try a wider date range.</span>
                  </div>
                )}
              </div>
            </section>
            <section className="panel">
              <div className="panel-head">
                <div>
                  <h2>Top medicines</h2>
                  <p>By finalized sales value</p>
                </div>
              </div>
              <div className="product-bars">
                {report?.topProducts.length ? (
                  report.topProducts.map((item) => (
                    <div key={item.name}>
                      <span>
                        <b>{item.name}</b>
                        <small>{item.quantity} units</small>
                      </span>
                      <i>
                        <em
                          style={{
                            width: `${(item.totalPaise / maxProduct) * 100}%`,
                          }}
                        />
                      </i>
                      <strong>{money(item.totalPaise)}</strong>
                    </div>
                  ))
                ) : (
                  <div className="empty-compact">
                    <Pill />
                    <b>No product sales</b>
                  </div>
                )}
              </div>
            </section>
          </div>
          <section className="panel report-table-panel">
            <div className="panel-head">
              <div>
                <h2>Invoice detail</h2>
                <p>Latest 200 records in the selected period</p>
              </div>
            </div>
            <div className="report-table">
              <div className="report-row report-head">
                <span>Invoice</span>
                <span>Date</span>
                <span>Customer</span>
                <span>Payment</span>
                <span>Total</span>
                <span>Actions</span>
              </div>
              {report?.invoices.map((item) => (
                <div className="report-row" key={item.id}>
                  <span>
                    <b>{item.invoiceNumber}</b>
                  </span>
                  <span>{shortDate(item.createdAt)}</span>
                  <span>{item.customerName}</span>
                  <span>
                    <i>{item.paymentMethod}</i>
                  </span>
                  <span>
                    <b>{money(item.totalPaise)}</b>
                  </span>
                  <span>
                    <button
                      className="table-action"
                      onClick={() => onEditSale(item.id)}
                    >
                      <Pencil size={14} /> Edit
                    </button>
                  </span>
                </div>
              ))}
            </div>
          </section>
        </>
      ) : (
        <>
          <div className="expiry-toolbar">
            <label>
              Show batches expiring within
              <select
                value={days}
                onChange={(event) => setDays(Number(event.target.value))}
              >
                <option value="0">Already expired</option>
                <option value="30">30 days</option>
                <option value="60">60 days</option>
                <option value="90">90 days</option>
                <option value="180">6 months</option>
                <option value="365">1 year</option>
              </select>
            </label>
            <span>
              {batches.length} batches ·{" "}
              {batches.reduce((sum, item) => sum + item.currentStock, 0)} units
              at risk
            </span>
          </div>
          <section className="panel expiry-table">
            <div className="expiry-row expiry-head">
              <span>Medicine</span>
              <span>Batch</span>
              <span>Expiry</span>
              <span>Stock</span>
              <span>Value</span>
              <span>Action</span>
            </div>
            {batches.length ? (
              batches.map((item) => (
                <div className="expiry-row" key={item.batchId}>
                  <span>
                    <b>{item.productName}</b>
                    <small>{item.status}</small>
                  </span>
                  <span>{item.batchNumber}</span>
                  <span className={expiryTone(item.expiryDate)}>
                    {shortDate(item.expiryDate)}
                  </span>
                  <span>
                    <b>{item.currentStock}</b>
                  </span>
                  <span>
                    {money(
                      Math.round(item.sellingPricePaise * item.currentStock),
                    )}
                  </span>
                  <span>
                    {canAdjust ? (
                      <button
                        className="secondary-button"
                        onClick={() => setAdjusting(item)}
                      >
                        Adjust
                      </button>
                    ) : (
                      "View only"
                    )}
                  </span>
                </div>
              ))
            ) : (
              <div className="empty-compact">
                <ShieldCheck />
                <b>No batches in this expiry window</b>
                <span>Your active inventory is clear.</span>
              </div>
            )}
          </section>
        </>
      )}
      {adjusting && (
        <div className="modal-backdrop">
          <div className="product-modal adjustment-modal">
            <div className="modal-head">
              <div>
                <h2>Adjust batch stock</h2>
                <p>
                  {adjusting.productName} · {adjusting.batchNumber} · Current{" "}
                  {adjusting.currentStock}
                </p>
              </div>
              <button aria-label="Close stock adjustment" data-modal-close onClick={() => setAdjusting(null)}>
                <X />
              </button>
            </div>
            <div className="adjustment-warning">
              <AlertTriangle />
              <span>
                Use a negative value for damage, expiry, loss, or correction.
                This action is permanently recorded.
              </span>
            </div>
            <div className="form-grid">
              <label>
                Quantity change *
                <input
                  autoFocus
                  type="number"
                  step="1"
                  value={delta || ""}
                  onChange={(event) => setDelta(Number(event.target.value))}
                  placeholder="e.g. -2"
                />
              </label>
              <label>
                Reason *
                <input
                  value={reason}
                  onChange={(event) => setReason(event.target.value)}
                  placeholder="Expired stock disposal"
                />
              </label>
            </div>
            <div className="adjustment-preview">
              <span>New stock</span>
              <b className={adjusting.currentStock + delta < 0 ? "due" : ""}>
                {adjusting.currentStock + delta}
              </b>
            </div>
            <div className="modal-actions">
              <button
                className="secondary-button"
                onClick={() => setAdjusting(null)}
              >
                Cancel
              </button>
              <button
                className="primary-button"
                disabled={
                  busy ||
                  delta === 0 ||
                  reason.trim().length < 3 ||
                  adjusting.currentStock + delta < 0
                }
                onClick={() => void saveAdjustment()}
              >
                {busy ? "Posting…" : "Post adjustment"}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

const defaultProfile: BusinessProfile = {
  pharmacyName: "",
  legalName: "",
  address: "",
  phone: "",
  email: "",
  drugLicense: "",
  drugLicenseRetail: "",
  drugLicenseWholesale: "",
  invoicePrefix: "MF",
  receiptFooter: "Thank you. Get well soon!",
  paperSize: "80MM",
};

function SettingsHub({ currentUserId }: { currentUserId: number }) {
  const [tab, setTab] = useState<"profile" | "backup" | "users" | "audit">(
    "profile",
  );
  const [profile, setProfile] = useState<BusinessProfile>(defaultProfile);
  const [backups, setBackups] = useState<BackupRecord[]>([]);
  const [health, setHealth] = useState("Checking…");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    void Promise.all([
      getBusinessProfile().then(setProfile),
      listBackups().then(setBackups),
      checkDatabaseHealth().then(setHealth),
    ]).catch((error) => setMessage(String(error)));
  }, []);
  const saveProfile = async (event: React.FormEvent) => {
    event.preventDefault();
    try {
      setBusy(true);
      setMessage(null);
      await saveBusinessProfile(profile);
      setMessage("Business profile saved successfully.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const backup = async () => {
    try {
      setBusy(true);
      setMessage(null);
      await createBackup();
      setBackups(await listBackups());
      setHealth(await checkDatabaseHealth());
      setMessage("Verified local backup created.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const restore = async (item: BackupRecord) => {
    if (
      !window.confirm(
        `Restore ${item.fileName}? A safety backup of current data will be created first.`,
      )
    )
      return;
    try {
      setBusy(true);
      setMessage(null);
      await restoreBackup(item.id);
      window.location.reload();
    } catch (error) {
      setMessage(String(error));
      setBusy(false);
    }
  };
  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">BUSINESS & DATA</span>
          <h1>Application settings</h1>
          <p>Pharmacy identity, staff access, and protected local backups.</p>
        </div>
      </div>
      <div className="section-tabs settings-tabs">
        <button
          className={tab === "profile" ? "active" : ""}
          onClick={() => setTab("profile")}
        >
          Business profile
        </button>
        <button
          className={tab === "backup" ? "active" : ""}
          onClick={() => setTab("backup")}
        >
          Backup & recovery
        </button>
        <button
          className={tab === "users" ? "active" : ""}
          onClick={() => setTab("users")}
        >
          Users & roles
        </button>
        <button
          className={tab === "audit" ? "active" : ""}
          onClick={() => setTab("audit")}
        >
          Audit log
        </button>
      </div>
      {message && (
        <div
          className={`settings-message ${message.includes("success") || message.includes("created") ? "success" : ""}`}
        >
          <AlertTriangle size={16} />
          {message}
          <button aria-label="Dismiss message" onClick={() => setMessage(null)}>
            <X size={15} />
          </button>
        </div>
      )}
      {tab === "profile" && (
        <form
          className="panel profile-settings"
          onSubmit={(event) => void saveProfile(event)}
        >
          <div className="settings-section-head">
            <div>
              <h2>Pharmacy identity</h2>
              <p>
                Used on receipts and customer-facing documents. Tax
                configuration is intentionally excluded.
              </p>
            </div>
            <span>
              <Pill />
            </span>
          </div>
          <div className="form-grid">
            <label>
              Display name *
              <input
                required
                value={profile.pharmacyName}
                onChange={(event) =>
                  setProfile({ ...profile, pharmacyName: event.target.value })
                }
              />
            </label>
            <label>
              Legal business name
              <input
                value={profile.legalName}
                onChange={(event) =>
                  setProfile({ ...profile, legalName: event.target.value })
                }
              />
            </label>
            <label>
              Phone
              <input
                value={profile.phone}
                onChange={(event) =>
                  setProfile({ ...profile, phone: event.target.value })
                }
              />
            </label>
            <label>
              Email
              <input
                type="email"
                value={profile.email}
                onChange={(event) =>
                  setProfile({ ...profile, email: event.target.value })
                }
              />
            </label>
            <label>
              Drug licence number
              <input
                value={profile.drugLicense}
                onChange={(event) =>
                  setProfile({ ...profile, drugLicense: event.target.value })
                }
              />
            </label>
            <label>
              Retail drug licence
              <input
                value={profile.drugLicenseRetail}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    drugLicenseRetail: event.target.value,
                  })
                }
              />
            </label>
            <label>
              Wholesale drug licence
              <input
                value={profile.drugLicenseWholesale}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    drugLicenseWholesale: event.target.value,
                  })
                }
              />
            </label>
            <label>
              Retail drug licence
              <input
                value={profile.drugLicenseRetail}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    drugLicenseRetail: event.target.value,
                  })
                }
              />
            </label>
            <label>
              Wholesale drug licence
              <input
                value={profile.drugLicenseWholesale}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    drugLicenseWholesale: event.target.value,
                  })
                }
              />
            </label>
            <label>
              Invoice prefix
              <input
                maxLength={10}
                value={profile.invoicePrefix}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    invoicePrefix: event.target.value.toUpperCase(),
                  })
                }
              />
            </label>
            <label className="full-field">
              Business address
              <textarea
                value={profile.address}
                onChange={(event) =>
                  setProfile({ ...profile, address: event.target.value })
                }
              />
            </label>
          </div>
          <div className="settings-section-head receipt-head">
            <div>
              <h2>Receipt preferences</h2>
              <p>Choose the default paper format and customer footer.</p>
            </div>
          </div>
          <div className="form-grid">
            <label>
              Default paper
              <select
                value={profile.paperSize}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    paperSize: event.target
                      .value as BusinessProfile["paperSize"],
                  })
                }
              >
                <option value="80MM">80 mm thermal</option>
                <option value="A4">A4 document</option>
              </select>
            </label>
            <label>
              Receipt footer
              <input
                value={profile.receiptFooter}
                onChange={(event) =>
                  setProfile({ ...profile, receiptFooter: event.target.value })
                }
              />
            </label>
          </div>
          <div className="modal-actions">
            <button className="primary-button" disabled={busy}>
              <Save size={16} />
              {busy ? "Saving…" : "Save profile"}
            </button>
          </div>
        </form>
      )}
      {tab === "backup" && (
        <div className="backup-layout">
          <section className="panel backup-status">
            <div className={`health-mark ${health === "ok" ? "good" : "bad"}`}>
              <Database />
            </div>
            <div>
              <h2>Database health</h2>
              <p>
                {health === "ok"
                  ? "SQLite quick-check passed. Your local database is healthy."
                  : health}
              </p>
            </div>
            <button
              className="primary-button"
              disabled={busy}
              onClick={() => void backup()}
            >
              <Download size={16} />
              {busy ? "Working…" : "Create backup"}
            </button>
          </section>
          <section className="panel">
            <div className="panel-head">
              <div>
                <h2>Verified backups</h2>
                <p>
                  Stored inside the protected MedFlow application directory.
                </p>
              </div>
            </div>
            <div className="backup-list">
              {backups.length ? (
                backups.map((item) => (
                  <div key={item.id}>
                    <span className="backup-icon">
                      <Database />
                    </span>
                    <span>
                      <b>{item.fileName}</b>
                      <small>
                        {shortDate(item.createdAt)} ·{" "}
                        {(item.sizeBytes / 1024).toFixed(1)} KB · {item.status}
                      </small>
                    </span>
                    <button
                      className="secondary-button"
                      disabled={busy}
                      onClick={() => void restore(item)}
                    >
                      Restore
                    </button>
                  </div>
                ))
              ) : (
                <div className="empty-compact">
                  <Database />
                  <b>No backups yet</b>
                  <span>Create the first verified safety copy now.</span>
                </div>
              )}
            </div>
            <div className="restore-warning">
              <AlertTriangle />
              <p>
                <b>Restore is a high-risk operation.</b> MedFlow validates the
                selected database and creates a pre-restore safety copy before
                changing current data.
              </p>
            </div>
          </section>
        </div>
      )}
      {tab === "users" && <UserManagement currentUserId={currentUserId} />}
      {tab === "audit" && <AuditLogViewer />}
    </>
  );
}

function UserManagement({ currentUserId }: { currentUserId: number }) {
  const [users, setUsers] = useState<UserSummary[]>([]);
  const [form, setForm] = useState<NewUser>(emptyUser);
  const [showForm, setShowForm] = useState(false);
  const [resetUser, setResetUser] = useState<UserSummary | null>(null);
  const [newPassword, setNewPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const refresh = async () => setUsers(await listUsers());
  useEffect(() => {
    void refresh().catch((error) => setMessage(String(error)));
  }, []);
  const save = async (event: React.FormEvent) => {
    event.preventDefault();
    try {
      setBusy(true);
      setMessage(null);
      await createUser(form);
      setForm(emptyUser);
      setShowForm(false);
      await refresh();
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const changeStatus = async (user: UserSummary) => {
    try {
      setBusy(true);
      setMessage(null);
      await setUserActive(user.id, !user.isActive);
      await refresh();
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const savePassword = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!resetUser) return;
    try {
      setBusy(true);
      setMessage(null);
      await resetUserPassword(resetUser.id, newPassword);
      setResetUser(null);
      setNewPassword("");
      setMessage("Password reset successfully.");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  const roleCopy: Record<string, string> = {
    ADMINISTRATOR: "Full access to every operation and user setting",
    PHARMACIST: "Billing, returns, inventory, purchases and customer accounts",
    CASHIER: "Dashboard, product lookup, cash billing and customer lookup",
  };
  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">SECURITY & ACCESS</span>
          <h1>Users and roles</h1>
          <p>
            Every protected operation is checked again by the native backend.
          </p>
        </div>
        <button className="primary-button" onClick={() => setShowForm(true)}>
          <Plus size={18} /> Add user
        </button>
      </div>
      {message && (
        <div className="inline-alert purchase-alert">
          <AlertTriangle size={17} />
          {message}
        </div>
      )}
      <div className="users-grid">
        {users.map((user) => (
          <article className="panel user-card" key={user.id}>
            <div className="customer-avatar large">
              {user.displayName.slice(0, 2).toUpperCase()}
            </div>
            <div>
              <h2>{user.displayName}</h2>
              <p>@{user.username}</p>
            </div>
            <span className={`role-badge ${user.role.toLowerCase()}`}>
              {user.role.replaceAll("_", " ")}
            </span>
            <small>{roleCopy[user.role]}</small>
            <i className={user.isActive ? "active" : ""}>
              <span className="status-dot" />
              {user.isActive ? "Active" : "Disabled"}
            </i>
            <div className="user-actions">
              <button
                className="secondary-button"
                onClick={() => setResetUser(user)}
              >
                Reset password
              </button>
              <button
                className="secondary-button"
                disabled={busy || user.id === currentUserId}
                onClick={() => void changeStatus(user)}
              >
                {user.isActive ? "Disable" : "Enable"}
              </button>
            </div>
          </article>
        ))}
      </div>
      <section className="panel permission-note">
        <ShieldCheck />
        <div>
          <h2>Native permission enforcement</h2>
          <p>
            Hiding a button is never the security boundary. SQLite commands
            verify the signed-in session and assigned permission before reading
            or changing pharmacy data.
          </p>
        </div>
      </section>
      {showForm && (
        <div className="modal-backdrop">
          <form
            className="product-modal"
            onSubmit={(event) => void save(event)}
          >
            <div className="modal-head">
              <div>
                <h2>Create staff account</h2>
                <p>Passwords are hashed locally with Argon2id.</p>
              </div>
              <button type="button" aria-label="Close user form" data-modal-close onClick={() => setShowForm(false)}>
                <X />
              </button>
            </div>
            <div className="form-grid">
              <label>
                Display name *
                <input
                  required
                  value={form.displayName}
                  onChange={(event) =>
                    setForm({ ...form, displayName: event.target.value })
                  }
                />
              </label>
              <label>
                Username *
                <input
                  required
                  minLength={3}
                  value={form.username}
                  onChange={(event) =>
                    setForm({ ...form, username: event.target.value })
                  }
                />
              </label>
              <label>
                Password *
                <input
                  required
                  minLength={8}
                  type="password"
                  value={form.password}
                  onChange={(event) =>
                    setForm({ ...form, password: event.target.value })
                  }
                />
              </label>
              <label>
                Role
                <select
                  value={form.role}
                  onChange={(event) =>
                    setForm({
                      ...form,
                      role: event.target.value as NewUser["role"],
                    })
                  }
                >
                  <option value="CASHIER">Cashier</option>
                  <option value="PHARMACIST">Pharmacist</option>
                  <option value="ADMINISTRATOR">Administrator</option>
                </select>
              </label>
            </div>
            <div className="role-explainer">
              <b>{form.role.replaceAll("_", " ")}</b>
              <span>{roleCopy[form.role]}</span>
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => setShowForm(false)}
              >
                Cancel
              </button>
              <button className="primary-button" disabled={busy}>
                {busy ? "Creating…" : "Create user"}
              </button>
            </div>
          </form>
        </div>
      )}
      {resetUser && (
        <div className="modal-backdrop">
          <form
            className="product-modal password-reset-modal"
            onSubmit={(event) => void savePassword(event)}
          >
            <div className="modal-head">
              <div>
                <h2>Reset password</h2>
                <p>
                  {resetUser.displayName} · @{resetUser.username}
                </p>
              </div>
              <button type="button" aria-label="Close password reset" data-modal-close onClick={() => { setResetUser(null); setNewPassword(""); }}>
                <X />
              </button>
            </div>
            <label>
              New password *
              <input
                autoFocus
                required
                minLength={8}
                type="password"
                value={newPassword}
                onChange={(event) => setNewPassword(event.target.value)}
              />
            </label>
            <div className="modal-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setResetUser(null);
                  setNewPassword("");
                }}
              >
                Cancel
              </button>
              <button
                className="primary-button"
                disabled={busy || newPassword.length < 8}
              >
                {busy ? "Resetting…" : "Reset password"}
              </button>
            </div>
          </form>
        </div>
      )}
    </>
  );
}

function AuditLogViewer() {
  const [query, setQuery] = useState("");
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const load = async (value = query) => {
    try {
      setBusy(true);
      setMessage(null);
      setEntries(await listAuditLogs(value));
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    void load("");
  }, []);
  return (
    <section className="panel audit-panel">
      <div className="panel-head">
        <div>
          <h2>Security and activity audit</h2>
          <p>Latest 250 immutable local events</p>
        </div>
      </div>
      <form
        className="audit-search"
        onSubmit={(event) => {
          event.preventDefault();
          void load();
        }}
      >
        <Search size={17} />
        <input
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search action, entity, ID or details"
        />
        <button className="primary-button" disabled={busy}>
          {busy ? "Searching…" : "Search"}
        </button>
      </form>
      {message && (
        <div className="inline-alert">
          <AlertTriangle size={16} />
          {message}
        </div>
      )}
      <div className="audit-table">
        <div className="audit-row audit-head">
          <span>Time</span>
          <span>Action</span>
          <span>Entity</span>
          <span>Details</span>
          <span>Actor / correlation</span>
        </div>
        {entries.map((entry) => (
          <div className="audit-row" key={entry.id}>
            <span>{shortDate(entry.createdAt)}</span>
            <span>
              <b>{entry.action.replaceAll("_", " ")}</b>
            </span>
            <span>
              {entry.entityType} #{entry.entityId}
            </span>
            <span>{entry.details}</span>
            <span>{entry.correlationId || "—"}</span>
          </div>
        ))}
      </div>
      {!busy && !entries.length && (
        <div className="empty-compact">
          <ShieldCheck />
          <b>No matching audit events</b>
          <span>Try a broader search.</span>
        </div>
      )}
    </section>
  );
}

export function AuthScreen({
  setupRequired = false,
  hasExistingData = false,
  mode = "auth",
  lockedUsername,
  onAuthenticated,
}: {
  setupRequired?: boolean;
  hasExistingData?: boolean;
  mode?: "auth" | "unlock";
  lockedUsername?: string;
  onAuthenticated: (user: AuthUser) => void;
}) {
  const unlocking = mode === "unlock";
  const [username, setUsername] = useState(unlocking ? (lockedUsername ?? "") : "");
  const [displayName, setDisplayName] = useState("");
  const [password, setPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy || !username.trim() || !password) return;
    if (setupRequired && password !== confirmPassword) {
      setError("Passwords do not match.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const user = setupRequired
        ? await setupAdmin(username.trim(), displayName.trim(), password)
        : await loginByCredentials(username.trim(), password);
      // Unlocking resumes a screen still showing the previous operator's cart and open forms.
      // Handing that to a different person would attribute their work to the wrong user, so a
      // mismatched sign-in has to restart the app rather than lift the lock.
      if (unlocking && lockedUsername && user.username !== lockedUsername) {
        window.location.reload();
        return;
      }
      onAuthenticated(user);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Invalid username or password.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className={unlocking ? "pin-page pin-lock" : "pin-page"}>
      <div className="pin-card">
        <span className="pin-logo"><Pill /></span>
        <h1 className="pin-pharmacy">BAMBHOLA MEDICAL</h1>
        <p className="pin-sub">
          {unlocking
            ? "Locked after 30 minutes idle — your bill is still open"
            : setupRequired
              ? "Create the owner account"
              : "Sign in to continue"}
        </p>
        {setupRequired && hasExistingData && (
          <p className="pin-note">
            This install already holds your products, customers and sales. Creating this
            account locks it to you — nothing is deleted.
          </p>
        )}
        <form onSubmit={handleSubmit} className="login-form">
          <div className="login-field">
            <label htmlFor="login-username">Username</label>
            <input
              id="login-username"
              type="text"
              autoComplete="username"
              autoFocus={!unlocking}
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              disabled={busy || unlocking}
              placeholder="Enter username"
            />
          </div>
          {setupRequired && (
            <div className="login-field">
              <label htmlFor="setup-display-name">Display name</label>
              <input
                id="setup-display-name"
                type="text"
                autoComplete="name"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                disabled={busy}
                placeholder="e.g. Priya Sharma"
                required
              />
            </div>
          )}
          <div className="login-field">
            <label htmlFor="login-password">Password</label>
            <input
              id="login-password"
              type="password"
              autoComplete={setupRequired ? "new-password" : "current-password"}
              minLength={setupRequired ? 8 : undefined}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              disabled={busy}
              placeholder="Enter password"
            />
          </div>
          {setupRequired && (
            <div className="login-field">
              <label htmlFor="setup-confirm-password">Confirm password</label>
              <input
                id="setup-confirm-password"
                type="password"
                autoComplete="new-password"
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                disabled={busy}
                placeholder="Enter password again"
                minLength={8}
                required
              />
            </div>
          )}

          {error && (
            <div className="pin-error">
              <AlertTriangle size={14} /> {error}
            </div>
          )}

          <button
            type="submit"
            className="login-btn"
            disabled={
              busy ||
              !username.trim() ||
              !password ||
              (setupRequired && (!displayName.trim() || password.length < 8 || !confirmPassword))
            }
          >
            {busy
              ? setupRequired
                ? "Creating account…"
                : "Signing in…"
              : setupRequired
                ? "Create administrator"
                : "Sign In"}
          </button>
        </form>

        <small className="pin-footer">
          <span className="status-dot" /> Data stays on this device
        </small>
      </div>
    </main>
  );
}

function App() {
  const [loading, setLoading] = useState(true);
  const [user, setUser] = useState<AuthUser | null>(null);
  const [error, setError] = useState<string | null>(null);
  // `setupRequired` means no usable administrator exists yet, either on a brand-new database or
  // on one carrying the old password-free `admin` placeholder. `hasExistingData` distinguishes
  // those two so the setup screen can reassure an existing pharmacy that its records are intact
  // rather than looking like a wiped install.
  const [setupRequired, setSetupRequired] = useState(false);
  const [hasExistingData, setHasExistingData] = useState(false);
  const [locked, setLocked] = useState(false);

  useEffect(() => {
    void getAuthStatus()
      .then((status) => {
        setSetupRequired(status.setupRequired);
        setHasExistingData(status.hasExistingData);
      })
      .catch((cause) => setError(String(cause)))
      .finally(() => setLoading(false));
  }, []);

  // An idle timeout must not discard the operator's work, so it locks over the live app instead
  // of unmounting it: the cart, the open dialog and every unsaved field survive the unlock.
  useEffect(() => {
    setSessionExpiredHandler(() => setLocked(true));
    return () => setSessionExpiredHandler(null);
  }, []);

  const handleAuthenticated = (next: AuthUser) => {
    setUser(next);
    setSetupRequired(false);
    setLocked(false);
  };

  // Drop the backend session, not just the screen. Leaving the token alive until the idle sweep
  // would let anything still holding it keep acting as the person who just left the counter.
  const handleSignOut = async () => {
    try {
      await logout();
    } finally {
      setLocked(false);
      setUser(null);
    }
  };

  if (loading)
    return (
      <div className="app-loading">
        <span className="brand-mark">
          <Pill />
        </span>
        <b>Opening MedFlow…</b>
      </div>
    );
  if (error)
    return (
      <div className="app-loading error">
        <AlertTriangle />
        <b>Unable to open local database</b>
        <p>{error}</p>
      </div>
    );
  if (!user)
    return (
      <AuthScreen
        setupRequired={setupRequired}
        hasExistingData={hasExistingData}
        onAuthenticated={handleAuthenticated}
      />
    );
  return (
    <>
      <PharmacyApp
        user={user}
        onLock={() => setLocked(true)}
        onSignOut={handleSignOut}
      />
      {locked && (
        <AuthScreen
          mode="unlock"
          lockedUsername={user.username}
          onAuthenticated={handleAuthenticated}
        />
      )}
    </>
  );
}

export default App;
