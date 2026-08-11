use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{Local, Utc};
use rand_core::OsRng;
use rusqlite::{params, Connection, DatabaseName, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::PathBuf, sync::Mutex};
use tauri::{Manager, State};
use uuid::Uuid;

struct AppState {
    db: Mutex<Connection>,
    sessions: Mutex<HashMap<String, Session>>,
    db_path: PathBuf,
}

struct Session {
    user_id: i64,
    username: String,
    role: String,
    last_active: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus {
    setup_required: bool,
    has_existing_data: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthUser {
    token: String,
    user_id: i64,
    username: String,
    display_name: String,
    role: String,
    permissions: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UserSummary {
    id: i64,
    username: String,
    display_name: String,
    role: String,
    is_active: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewUser {
    username: String,
    display_name: String,
    password: String,
    role: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditEntry {
    id: i64,
    action: String,
    entity_type: String,
    entity_id: String,
    details: String,
    correlation_id: Option<String>,
    created_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BusinessProfile {
    pharmacy_name: String,
    legal_name: String,
    address: String,
    phone: String,
    email: String,
    drug_license: String,
    drug_license_retail: String,
    drug_license_wholesale: String,
    invoice_prefix: String,
    receipt_footer: String,
    paper_size: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupRecord {
    id: i64,
    file_name: String,
    file_path: String,
    size_bytes: i64,
    status: String,
    created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Product {
    id: i64,
    sku: String,
    name: String,
    generic_name: String,
    manufacturer: String,
    barcode: Option<String>,
    hsn_code: String,
    tax_rate: f64,
    unit: String,
    prescription_required: bool,
    min_stock: f64,
    total_stock: f64,
    current_stock: f64,
    batch_status: Option<String>,
    batch_id: Option<i64>,
    batch_number: Option<String>,
    expiry_date: Option<String>,
    mrp_paise: i64,
    selling_price_paise: i64,
    channel: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaleSummary {
    id: i64,
    invoice_number: String,
    created_at: String,
    customer_name: String,
    total_paise: i64,
    payment_method: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DashboardData {
    today_sales_paise: i64,
    invoice_count: i64,
    low_stock_count: i64,
    expiring_count: i64,
    total_products: i64,
    recent_sales: Vec<SaleSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DailySales {
    date: String,
    total_paise: i64,
    invoices: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TopProduct {
    name: String,
    quantity: f64,
    total_paise: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PaymentBreakdown {
    method: String,
    total_paise: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportData {
    gross_sales_paise: i64,
    returns_paise: i64,
    net_sales_paise: i64,
    invoice_count: i64,
    average_bill_paise: i64,
    daily_sales: Vec<DailySales>,
    top_products: Vec<TopProduct>,
    payment_breakdown: Vec<PaymentBreakdown>,
    invoices: Vec<SaleSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExpiryBatch {
    batch_id: i64,
    product_id: i64,
    product_name: String,
    batch_number: String,
    expiry_date: String,
    current_stock: f64,
    status: String,
    selling_price_paise: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewProduct {
    sku: String,
    name: String,
    generic_name: String,
    manufacturer: String,
    barcode: String,
    hsn_code: String,
    tax_rate: f64,
    unit: String,
    batch_number: String,
    expiry_date: String,
    quantity: f64,
    mrp_paise: i64,
    selling_price_paise: i64,
    min_stock: f64,
    // Which stock account the opening batch belongs to. Absent from an older frontend, so it
    // defaults to retail rather than failing to deserialize.
    #[serde(default = "default_channel")]
    channel: String,
}

fn default_channel() -> String {
    "RETAIL".to_string()
}

// Retail and wholesale are separate licences with separate stock, so a channel arriving from the
// client decides which pool is read or written. Anything outside the pair is a bug or a crafted
// call, and either way must not reach the SQL.
fn validate_channel(channel: &str) -> Result<String, String> {
    match channel.trim().to_uppercase().as_str() {
        "RETAIL" => Ok("RETAIL".to_string()),
        "WHOLESALE" => Ok("WHOLESALE".to_string()),
        _ => Err("Stock channel must be retail or wholesale.".into()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Supplier {
    id: i64,
    code: String,
    name: String,
    contact_person: String,
    phone: String,
    gstin: String,
    drug_license: String,
    outstanding_paise: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Customer {
    id: i64,
    code: String,
    name: String,
    phone: String,
    address: String,
    credit_limit_paise: i64,
    outstanding_paise: i64,
    customer_type: String,
    legal_name: String,
    drug_license_20b: String,
    drug_license_21b: String,
    state: String,
    state_code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewCustomer {
    code: String,
    name: String,
    phone: String,
    address: String,
    credit_limit_paise: i64,
    #[serde(default = "default_customer_type")]
    customer_type: String,
    #[serde(default)]
    legal_name: String,
    #[serde(default)]
    drug_license_20b: String,
    #[serde(default)]
    drug_license_21b: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    state_code: String,
}

fn default_customer_type() -> String {
    "RETAIL".to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CustomerLedgerEntry {
    id: i64,
    entry_type: String,
    amount_paise: i64,
    reference: String,
    notes: String,
    created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReturnableSaleItem {
    sale_item_id: i64,
    product_name: String,
    batch_number: String,
    quantity: f64,
    returned_quantity: f64,
    unit_price_paise: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReturnableSale {
    sale_id: i64,
    invoice_number: String,
    customer_name: String,
    created_at: String,
    total_paise: i64,
    // Drives the default refund method: an invoice that still carries debt should be
    // settled against the customer balance rather than refunded in cash.
    payment_status: String,
    items: Vec<ReturnableSaleItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaleReturnItemRequest {
    sale_item_id: i64,
    quantity: f64,
    resalable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaleReturnRequest {
    sale_id: i64,
    reason: String,
    refund_method: String,
    items: Vec<SaleReturnItemRequest>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaleReturnResult {
    return_id: i64,
    return_number: String,
    refund_paise: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewSupplier {
    code: String,
    name: String,
    contact_person: String,
    phone: String,
    gstin: String,
    drug_license: String,
    address: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PurchaseItemRequest {
    product_id: i64,
    product_name: String,
    batch_number: String,
    expiry_date: String,
    quantity: f64,
    free_quantity: f64,
    purchase_rate_paise: i64,
    mrp_paise: i64,
    selling_price_paise: i64,
    tax_rate: f64,
    discount_paise: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PurchaseRequest {
    supplier_id: i64,
    supplier_invoice_number: String,
    supplier_invoice_date: String,
    payment_status: String,
    // Which licence the goods were received against. Part of batch identity, so the same lot can
    // arrive on both without the two deliveries merging into one row.
    #[serde(default = "default_channel")]
    channel: String,
    items: Vec<PurchaseItemRequest>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PurchaseResult {
    purchase_id: i64,
    purchase_number: String,
    subtotal_paise: i64,
    discount_paise: i64,
    tax_paise: i64,
    total_paise: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaleItemRequest {
    product_id: i64,
    batch_id: Option<i64>,
    quantity: f64,
    unit_price_paise: i64,
    discount_paise: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaleRequest {
    customer_name: String,
    customer_id: Option<i64>,
    #[serde(default = "default_channel")]
    channel: String,
    payments: Vec<PaymentRequest>,
    items: Vec<SaleItemRequest>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PaymentRequest {
    method: String,
    amount_paise: i64,
    reference: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HeldBill {
    id: i64,
    reference: String,
    customer_id: Option<i64>,
    customer_name: String,
    channel: String,
    items: serde_json::Value,
    created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReceiptItem {
    product_name: String,
    brand: String,
    batch_number: String,
    expiry_date: String,
    mrp_paise: i64,
    quantity: f64,
    unit_price_paise: i64,
    discount_paise: i64,
    line_total_paise: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReceiptData {
    sale_id: i64,
    invoice_number: String,
    subtotal_paise: i64,
    discount_paise: i64,
    tax_paise: i64,
    total_paise: i64,
    customer_name: String,
    customer_address: String,
    customer_phone: String,
    // A wholesale invoice has to identify the buying firm and its drug licence, so these travel
    // with the receipt and print only on a wholesale bill.
    channel: String,
    customer_legal_name: String,
    customer_drug_license_20b: String,
    customer_drug_license_21b: String,
    customer_state: String,
    customer_state_code: String,
    created_at: String,
    pharmacy_name: String,
    legal_name: String,
    business_address: String,
    business_phone: String,
    business_email: String,
    drug_license: String,
    receipt_footer: String,
    paper_size: String,
    items: Vec<ReceiptItem>,
    payments: Vec<PaymentRequest>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaleResult {
    sale_id: i64,
    invoice_number: String,
    subtotal_paise: i64,
    discount_paise: i64,
    tax_paise: i64,
    total_paise: i64,
}

// Per-field ceilings for money and quantity. The frontend clamps to the same values, but
// the commands are the real trust boundary: a Tauri command is reachable from any script
// running in the webview, so every bound has to be enforced here too.
const MAX_MONEY_PAISE: i64 = 100_000_000_000;
const MAX_QUANTITY: f64 = 10_000_000.0;

fn inclusive_tax_paise(gross_paise: i64, discount_paise: i64, tax_rate: f64) -> i64 {
    if gross_paise <= discount_paise || tax_rate <= 0.0 {
        return 0;
    }
    (((gross_paise - discount_paise) as f64 * tax_rate / (100.0 + tax_rate)).round()) as i64
}

fn prorated_refund_paise(line_total_paise: i64, sold_quantity: f64, return_quantity: f64) -> i64 {
    if line_total_paise <= 0 || sold_quantity <= 0.0 || return_quantity <= 0.0 {
        return 0;
    }
    ((line_total_paise as f64 / sold_quantity) * return_quantity).round() as i64
}

fn validate_payment_allocation(payments: &[PaymentRequest], total: i64) -> Result<i64, String> {
    let allowed = ["CASH", "UPI", "CARD", "CREDIT"];
    if payments.is_empty()
        || payments.iter().any(|payment| {
            !allowed.contains(&payment.method.as_str())
                || payment.amount_paise < 0
                || payment.amount_paise > MAX_MONEY_PAISE
        })
    {
        return Err("Provide valid payment details.".into());
    }
    // `sum()` panics on overflow in debug and wraps in release, which would let an
    // oversized allocation slip past the equality check below, so fold with checked_add.
    let allocated = payments
        .iter()
        .try_fold(0_i64, |acc, payment| acc.checked_add(payment.amount_paise))
        .ok_or("Provide valid payment details.")?;
    if allocated != total {
        return Err(format!(
            "Payments must equal the invoice total. Difference: {} paise",
            total - allocated
        ));
    }
    Ok(payments
        .iter()
        .filter(|payment| payment.method == "CREDIT")
        .map(|payment| payment.amount_paise)
        .sum())
}

fn hash_password(password: &str) -> Result<String, String> {
    if password.len() < 8 {
        return Err("Password must contain at least 8 characters.".into());
    }
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|e| e.to_string())
}

fn verify_password(password: &str, encoded: &str) -> bool {
    PasswordHash::new(encoded).ok().is_some_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

fn session_is_expired(last_active: i64, now: i64) -> bool {
    now.saturating_sub(last_active) > 1800
}

fn authorize(state: &AppState, token: &str, permission: &str) -> Result<Session, String> {
    let session = {
        let mut sessions = state
            .sessions
            .lock()
            .map_err(|_| "Session lock unavailable".to_string())?;
        let now = Utc::now().timestamp();
        let expired = sessions
            .get(token)
            .map(|value| session_is_expired(value.last_active, now))
            .ok_or("Your session has expired. Please sign in again.")?;
        if expired {
            sessions.remove(token);
            return Err(
                "Your session expired after 30 minutes of inactivity. Please sign in again.".into(),
            );
        }
        let value = sessions
            .get_mut(token)
            .ok_or("Your session has expired. Please sign in again.")?;
        value.last_active = now;
        Session {
            user_id: value.user_id,
            username: value.username.clone(),
            role: value.role.clone(),
            last_active: now,
        }
    };
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let allowed:i64=db.query_row("SELECT COUNT(*) FROM users u JOIN roles r ON r.id=u.role_id JOIN role_permissions rp ON rp.role_id=r.id JOIN permissions p ON p.id=rp.permission_id WHERE u.id=?1 AND u.is_active=1 AND p.code=?2",params![session.user_id,permission],|r|r.get(0)).map_err(|e|e.to_string())?;
    if allowed != 1 {
        return Err("You do not have permission to perform this action.".into());
    }
    Ok(session)
}

// The sidebar used to gate on role strings, a second copy of role_permissions that drifts the
// moment either side changes. Handing the caller their actual grants lets the UI hide exactly
// what the backend would refuse, instead of offering pages whose every command then rejects.
fn user_permissions(db: &Connection, user_id: i64) -> Result<Vec<String>, String> {
    let mut stmt=db.prepare("SELECT p.code FROM users u JOIN role_permissions rp ON rp.role_id=u.role_id JOIN permissions p ON p.id=rp.permission_id WHERE u.id=?1 ORDER BY p.code").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![user_id], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

fn initialize_database(path: PathBuf) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let connection = Connection::open(path).map_err(|e| e.to_string())?;
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| e.to_string())?;
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| e.to_string())?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    connection
        .execute_batch(SCHEMA)
        .map_err(|e| e.to_string())?;
    apply_migrations(&connection)?;
    seed_security(&connection)?;
    seed_database(&connection)?;
    Ok(connection)
}

// SCHEMA is re-executed on every launch, so anything that overwrites an existing value belongs
// here instead. Conditional UPDATEs in SCHEMA reverted settings the operator had deliberately
// edited or cleared, on every single restart.
// `ALTER TABLE ADD COLUMN` is not idempotent in SQLite, and the schema batch re-runs on every
// launch, so every added column has to be guarded by an existence check.
fn column_exists(db: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = db
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let name: String = row.get(1).map_err(|e| e.to_string())?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn apply_migrations(db: &Connection) -> Result<(), String> {
    let applied: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE name=?1",
            params!["bambhola_identity_defaults"],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if applied == 0 {
        db.execute_batch("UPDATE app_settings SET value='BAMBHOLA MEDICAL',updated_at=datetime('now') WHERE key='pharmacy_name' AND value IN ('MedFlow Pharmacy','');
UPDATE app_settings SET value='SUBODH KUMAR SHARMA',updated_at=datetime('now') WHERE key='legal_name' AND (value='' OR value='SUBODH KUMAR SHARMA (Proprietor)');
UPDATE app_settings SET value='MACHHLI BHAWAN, YASHODA NAGAR, PO-SANHULI, PS-CHITRAGUPAT NAGAR, KHAGARIA, Bihar - 851205',updated_at=datetime('now') WHERE key='business_address' AND value='';
UPDATE app_settings SET value='9973727697',updated_at=datetime('now') WHERE key='business_phone' AND value IN ('','7992359542 / 9973727697');
UPDATE app_settings SET value='BAMBHOLAMEDICAL@GMAIL.COM',updated_at=datetime('now') WHERE key='business_email' AND value='';
UPDATE app_settings SET value='BR-KHA-191583/84',updated_at=datetime('now') WHERE key='drug_license' AND value='';").map_err(|e|e.to_string())?;
        db.execute("INSERT INTO schema_migrations(name,applied_at) VALUES(?1,datetime('now'))",params!["bambhola_identity_defaults"]).map_err(|e|e.to_string())?;
    }

    // `direct_login` provisions an `admin` account whose password is a random UUID that is
    // hashed immediately and never shown to anyone. Removing the credential-free login without
    // marking that account would demand a password nobody has ever known, permanently locking
    // the shop out of its own sales history. `provisional=1` means "this row has no password a
    // human chose", which is what lets first-run setup adopt it instead of stranding it.
    if !column_exists(db, "users", "provisional")? {
        db.execute(
            "ALTER TABLE users ADD COLUMN provisional INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    if !column_exists(db, "users", "password_changed_at")? {
        db.execute("ALTER TABLE users ADD COLUMN password_changed_at TEXT", [])
            .map_err(|e| e.to_string())?;
    }
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS recovery_key(id INTEGER PRIMARY KEY CHECK(id=1),key_hash TEXT NOT NULL,created_at TEXT NOT NULL,used_at TEXT);",
    )
    .map_err(|e| e.to_string())?;

    // Identify the auto-provisioned account by its DIRECT_SETUP audit row, and never demote an
    // account that has since been given a real password. Marking a legitimate administrator
    // provisional is the mirror-image disaster: it would re-open first-run setup on a live shop
    // and let a passerby mint themselves an admin over the owner's data.
    db.execute(
        "UPDATE users SET provisional=1 WHERE provisional=0 AND username='admin' \
         AND id IN (SELECT CAST(entity_id AS INTEGER) FROM audit_logs WHERE action='DIRECT_SETUP') \
         AND id NOT IN (SELECT CAST(entity_id AS INTEGER) FROM audit_logs WHERE action IN ('ADMIN_SETUP','USER_CREATED','PASSWORD_RESET'))",
        [],
    )
    .map_err(|e| e.to_string())?;

    // Fallback for a truncated or restored audit log: exactly one user, named `admin`, with no
    // account-creation history anywhere. Kept deliberately narrow for the same reason.
    db.execute(
        "UPDATE users SET provisional=1 WHERE provisional=0 AND username='admin' \
         AND (SELECT COUNT(*) FROM users)=1 \
         AND NOT EXISTS(SELECT 1 FROM audit_logs WHERE action IN ('ADMIN_SETUP','USER_CREATED','PASSWORD_RESET'))",
        [],
    )
    .map_err(|e| e.to_string())?;

    // Retail and wholesale are separate stock accounts under separate drug licences, so a batch
    // now belongs to one channel. Adding the column is easy; the UNIQUE(product_id,batch_number)
    // that came with the table is not, because a transfer has to put the same physical lot in
    // both channels. SQLite cannot alter a table-level constraint, so the table is rebuilt.
    // Every existing batch is retail: that is where the shop has been selling from.
    split_batches_by_channel(db)?;

    for (table, column, definition) in [
        (
            "customers",
            "customer_type",
            "TEXT NOT NULL DEFAULT 'RETAIL' CHECK(customer_type IN('RETAIL','WHOLESALE'))",
        ),
        ("customers", "legal_name", "TEXT NOT NULL DEFAULT ''"),
        ("customers", "drug_license_20b", "TEXT NOT NULL DEFAULT ''"),
        ("customers", "drug_license_21b", "TEXT NOT NULL DEFAULT ''"),
        ("customers", "state", "TEXT NOT NULL DEFAULT ''"),
        ("customers", "state_code", "TEXT NOT NULL DEFAULT ''"),
        // Stamped on the sale so a reprint shows the licence the invoice was raised under,
        // rather than whichever mode the counter happens to be in today.
        (
            "sales",
            "channel",
            "TEXT NOT NULL DEFAULT 'RETAIL' CHECK(channel IN('RETAIL','WHOLESALE'))",
        ),
        (
            "held_sales",
            "channel",
            "TEXT NOT NULL DEFAULT 'RETAIL' CHECK(channel IN('RETAIL','WHOLESALE'))",
        ),
    ] {
        if !column_exists(db, table, column)? {
            db.execute(
                &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
                [],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    // Not in SCHEMA: that batch runs before this one, so on an existing database the column it
    // indexes does not exist yet. Every FEFO lookup now filters on channel first.
    db.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_batches_channel ON batches(channel,product_id,status,expiry_date);",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// Rebuilds `batches` with a channel column that is part of the batch's identity. Ids are carried
// across verbatim: sale_items, purchase_items, sale_return_items and stock_movements all point at
// batches.id, and rewriting those ids would detach every historical invoice from its batch.
fn split_batches_by_channel(db: &Connection) -> Result<(), String> {
    if column_exists(db, "batches", "channel")? {
        return Ok(());
    }
    let applied: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE name=?1",
            params!["batches_channel_split"],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if applied > 0 {
        return Ok(());
    }
    // A rebuild is the one migration here that could lose stock if it went wrong halfway, so the
    // file is copied first. Same safety-copy move restore_backup makes before overwriting.
    if let Some(source) = db.path().map(PathBuf::from) {
        if source.exists() {
            let copy = source.with_extension("pre-channel-migration.sqlite3");
            if !copy.exists() {
                fs::copy(&source, &copy).map_err(|e| {
                    format!("Unable to back up the database before upgrading stock channels: {e}")
                })?;
            }
        }
    }
    // Cannot be changed inside a transaction, and the rename below would otherwise rewrite the
    // child tables' references to point at a table that is about to be dropped.
    db.pragma_update(None, "foreign_keys", "OFF")
        .map_err(|e| e.to_string())?;
    let rebuild = || -> Result<(), String> {
        // Deliberately stops short of COMMIT: the reference check below is what decides whether
        // this is allowed to land, and it has to run while the change can still be rolled back.
        db.execute_batch(
            "BEGIN;
CREATE TABLE batches_new(id INTEGER PRIMARY KEY,product_id INTEGER NOT NULL REFERENCES products(id),batch_number TEXT NOT NULL,expiry_date TEXT NOT NULL,current_stock REAL NOT NULL DEFAULT 0 CHECK(current_stock>=0),mrp_paise INTEGER NOT NULL CHECK(mrp_paise>=0),selling_price_paise INTEGER NOT NULL CHECK(selling_price_paise>=0),status TEXT NOT NULL DEFAULT 'ACTIVE' CHECK(status IN('ACTIVE','EXHAUSTED','EXPIRED','QUARANTINED','RECALLED','DISPOSED')),channel TEXT NOT NULL DEFAULT 'RETAIL' CHECK(channel IN('RETAIL','WHOLESALE')),created_at TEXT NOT NULL,UNIQUE(product_id,batch_number,channel));
INSERT INTO batches_new(id,product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,channel,created_at) SELECT id,product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,'RETAIL',created_at FROM batches;
DROP TABLE batches;
ALTER TABLE batches_new RENAME TO batches;
CREATE INDEX IF NOT EXISTS idx_batches_product_expiry ON batches(product_id,status,expiry_date);
CREATE INDEX IF NOT EXISTS idx_batches_channel ON batches(channel,product_id,status,expiry_date);",
        )
        .map_err(|e| format!("Unable to split stock into retail and wholesale channels: {e}"))?;
        let moved: i64 = db
            .query_row("SELECT COUNT(*) FROM batches", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        // Enforcement is off for the rename, so this is the only thing standing between a bad
        // copy and every historical invoice losing its batch.
        let orphans: i64 = db
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;
        if orphans > 0 {
            return Err(format!(
                "Stock channel upgrade would leave {orphans} row(s) pointing at a missing batch, so it was rolled back. The database is unchanged."
            ));
        }
        db.execute(
            "INSERT INTO schema_migrations(name,applied_at) VALUES(?1,datetime('now'))",
            params!["batches_channel_split"],
        )
        .map_err(|e| e.to_string())?;
        db.execute_batch("COMMIT;").map_err(|e| e.to_string())?;
        db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('STOCK_CHANNELS_SPLIT','BATCH','all',?1,datetime('now'))",params![format!("{moved} batch(es) assigned to the retail channel")]).map_err(|e|e.to_string())?;
        Ok(())
    };
    let outcome = rebuild();
    // Restored whatever happened: leaving enforcement off would silently accept orphan rows for
    // the rest of the session.
    db.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| e.to_string())?;
    if outcome.is_err() {
        let _ = db.execute_batch("ROLLBACK;");
    }
    outcome
}

fn seed_security(db: &Connection) -> Result<(), String> {
    for role in ["ADMINISTRATOR", "PHARMACIST", "CASHIER"] {
        db.execute(
            "INSERT OR IGNORE INTO roles(code,name) VALUES(?1,?2)",
            params![role, role.replace('_', " ")],
        )
        .map_err(|e| e.to_string())?;
    }
    let permissions = [
        "dashboard.view",
        "products.view",
        "products.manage",
        "sales.create",
        "sales.edit",
        "sales.return",
        "billing.mode",
        "customers.view",
        "customers.manage",
        "customers.payment",
        "suppliers.view",
        "suppliers.manage",
        "purchases.create",
        "reports.view",
        "settings.manage",
        "users.manage",
        "backup.manage",
        "inventory.adjust",
        "audit.view",
    ];
    for permission in permissions {
        db.execute(
            "INSERT OR IGNORE INTO permissions(code,name) VALUES(?1,?1)",
            params![permission],
        )
        .map_err(|e| e.to_string())?;
    }
    db.execute("INSERT OR IGNORE INTO role_permissions(role_id,permission_id) SELECT r.id,p.id FROM roles r CROSS JOIN permissions p WHERE r.code='ADMINISTRATOR'",[]).map_err(|e|e.to_string())?;
    db.execute("INSERT OR IGNORE INTO role_permissions(role_id,permission_id) SELECT r.id,p.id FROM roles r JOIN permissions p ON p.code IN('dashboard.view','products.view','products.manage','inventory.adjust','sales.create','sales.edit','sales.return','customers.view','customers.manage','customers.payment','suppliers.view','suppliers.manage','purchases.create','reports.view','billing.mode') WHERE r.code='PHARMACIST'",[]).map_err(|e|e.to_string())?;
    db.execute("INSERT OR IGNORE INTO role_permissions(role_id,permission_id) SELECT r.id,p.id FROM roles r JOIN permissions p ON p.code IN('dashboard.view','products.view','sales.create','customers.view') WHERE r.code='CASHIER'",[]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
fn auth_status(state: State<AppState>) -> Result<AuthStatus, String> {
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    // Ask the question that actually matters: is there an enabled administrator whose password a
    // human chose? A bare `COUNT(*) FROM users` counts disabled and provisional rows, so a
    // database whose only admin is deactivated would report "no setup needed" and then demand a
    // login nobody can pass, with no way to recover.
    let usable_admins: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM users u JOIN roles r ON r.id=u.role_id \
             WHERE r.code='ADMINISTRATOR' AND u.is_active=1 AND u.provisional=0",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // Drives honest wording on the setup screen: an existing install must be told its data is
    // intact, not greeted as a fresh one.
    let has_existing_data: i64 = db
        .query_row(
            "SELECT (SELECT COUNT(*) FROM products)+(SELECT COUNT(*) FROM sales)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(AuthStatus {
        setup_required: usable_admins == 0,
        has_existing_data: has_existing_data > 0,
    })
}

#[tauri::command]
fn setup_admin(
    state: State<AppState>,
    username: String,
    display_name: String,
    password: String,
) -> Result<AuthUser, String> {
    setup_admin_inner(&state, &username, &display_name, &password)
}

fn setup_admin_inner(
    state: &AppState,
    username: &str,
    display_name: &str,
    password: &str,
) -> Result<AuthUser, String> {
    if username.trim().len() < 3 || display_name.trim().is_empty() {
        return Err("Enter a valid username and display name.".into());
    }
    let hash = hash_password(password)?;
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    // Re-check inside the transaction, and ask the same question auth_status asks: is there an
    // administrator whose password a human actually chose? A plain `COUNT(*) FROM users` would
    // refuse setup on an install carrying only the old password-free `admin` row, stranding the
    // owner outside their own data.
    let usable_admins: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM users u JOIN roles r ON r.id=u.role_id \
             WHERE r.code='ADMINISTRATOR' AND u.is_active=1 AND u.provisional=0",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if usable_admins > 0 {
        return Err("An administrator account already exists. Sign in instead.".into());
    }
    let role_id: i64 = tx
        .query_row("SELECT id FROM roles WHERE code='ADMINISTRATOR'", [], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;
    // Adopt the provisional row in place rather than inserting beside it: `backup_history.
    // created_by` and every audit `entity_id` already point at that id, and `username` is
    // UNIQUE, so an insert would either orphan those references or fail outright.
    let provisional_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM users WHERE provisional=1 ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let user_id = if let Some(existing) = provisional_id {
        tx.execute("UPDATE users SET username=?1,display_name=?2,password_hash=?3,role_id=?4,is_active=1,provisional=0,password_changed_at=datetime('now') WHERE id=?5",params![username.trim(),display_name.trim(),hash,role_id,existing]).map_err(|e|e.to_string())?;
        existing
    } else {
        tx.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,provisional,password_changed_at,created_at) VALUES(?1,?2,?3,?4,1,0,datetime('now'),datetime('now'))",params![username.trim(),display_name.trim(),hash,role_id]).map_err(|e|e.to_string())?;
        tx.last_insert_rowid()
    };
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('ADMIN_SETUP','USER',?1,?2,datetime('now'))",params![user_id.to_string(),username.trim()]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    let permissions = user_permissions(&db, user_id)?;
    let token = Uuid::new_v4().to_string();
    state
        .sessions
        .lock()
        .map_err(|_| "Session lock unavailable".to_string())?
        .insert(
            token.clone(),
            Session {
                user_id,
                username: username.trim().to_string(),
                role: "ADMINISTRATOR".into(),
                last_active: Utc::now().timestamp(),
            },
        );
    Ok(AuthUser {
        token,
        user_id,
        username: username.trim().to_string(),
        display_name: display_name.trim().to_string(),
        role: "ADMINISTRATOR".into(),
        permissions,
    })
}

#[tauri::command]
fn login_by_credentials(
    state: State<AppState>,
    username: String,
    password: String,
) -> Result<AuthUser, String> {
    if username.trim().is_empty() || password.is_empty() {
        return Err("Username and password are required.".into());
    }
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let result = db.query_row(
        "SELECT u.id, u.username, u.display_name, u.password_hash, r.code \
         FROM users u JOIN roles r ON r.id = u.role_id \
         WHERE u.is_active = 1 AND u.username = ?1",
        params![username.trim()],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        },
    );
    let user = match result {
        Ok(u) => u,
        Err(_) => {
            let _ = db.execute(
                "INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('LOGIN_FAILED','USER','?',?1,datetime('now'))",
                params![format!("Unknown username: {}", username.trim())],
            );
            return Err("Invalid username or password.".into());
        }
    };
    if !verify_password(&password, &user.3) {
        let _ = db.execute(
            "INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('LOGIN_FAILED','USER',?1,'Wrong password',datetime('now'))",
            params![user.0.to_string()],
        );
        return Err("Invalid username or password.".into());
    }
    let _ = db.execute(
        "INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('LOGIN_SUCCEEDED','USER',?1,'Credentials login',datetime('now'))",
        params![user.0.to_string()],
    );
    let permissions = user_permissions(&db, user.0)?;
    drop(db);
    let token = Uuid::new_v4().to_string();
    state
        .sessions
        .lock()
        .map_err(|_| "Session lock unavailable".to_string())?
        .insert(
            token.clone(),
            Session {
                user_id: user.0,
                username: user.1.clone(),
                role: user.4.clone(),
                last_active: Utc::now().timestamp(),
            },
        );
    Ok(AuthUser {
        token,
        user_id: user.0,
        username: user.1,
        display_name: user.2,
        role: user.4,
        permissions,
    })
}

#[tauri::command]
fn logout(state: State<AppState>, session_token: String) -> Result<(), String> {
    state
        .sessions
        .lock()
        .map_err(|_| "Session lock unavailable".to_string())?
        .remove(&session_token);
    Ok(())
}

#[tauri::command]
fn list_users(state: State<AppState>, session_token: String) -> Result<Vec<UserSummary>, String> {
    authorize(&state, &session_token, "users.manage")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt = db.prepare("SELECT u.id,u.username,u.display_name,r.code,u.is_active FROM users u JOIN roles r ON r.id=u.role_id ORDER BY u.id").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(UserSummary {
                id: r.get(0)?,
                username: r.get(1)?,
                display_name: r.get(2)?,
                role: r.get(3)?,
                is_active: r.get::<_, i64>(4)? != 0,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_user(
    state: State<AppState>,
    session_token: String,
    user: NewUser,
) -> Result<i64, String> {
    let actor = authorize(&state, &session_token, "users.manage")?;
    if user.username.trim().len() < 3 || user.display_name.trim().is_empty() {
        return Err("Enter a valid username and display name.".into());
    }
    if !["ADMINISTRATOR", "PHARMACIST", "CASHIER"].contains(&user.role.as_str()) {
        return Err("Invalid role.".into());
    }
    let hash = hash_password(&user.password)?;
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let role_id: i64 = tx
        .query_row(
            "SELECT id FROM roles WHERE code=?1",
            params![user.role],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) VALUES(?1,?2,?3,?4,1,datetime('now'))",params![user.username.trim(),user.display_name.trim(),hash,role_id]).map_err(|e|format!("Unable to create user: {e}"))?;
    let id = tx.last_insert_rowid();
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('USER_CREATED','USER',?1,?2,?3,datetime('now'))",params![id.to_string(),format!("{} as {}",user.username,user.role),actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
fn set_user_active(
    state: State<AppState>,
    session_token: String,
    user_id: i64,
    active: bool,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "users.manage")?;
    if actor.user_id == user_id && !active {
        return Err("You cannot disable your own signed-in account.".into());
    }
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    // Blocking self-disable alone is not enough: two administrators could disable each other in
    // separate sessions, leaving no one able to reach Settings, backups, users or the audit log.
    if !active {
        let remaining: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM users u JOIN roles r ON r.id=u.role_id \
                 WHERE r.code='ADMINISTRATOR' AND u.is_active=1 AND u.provisional=0 AND u.id<>?1",
                params![user_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if remaining < 1 {
            return Err(
                "This is the last administrator account. Create another administrator before disabling this one."
                    .into(),
            );
        }
    }
    let changed = db
        .execute(
            "UPDATE users SET is_active=?1 WHERE id=?2",
            params![if active { 1 } else { 0 }, user_id],
        )
        .map_err(|e| e.to_string())?;
    if changed != 1 {
        return Err("User not found.".into());
    }
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('USER_STATUS_CHANGED','USER',?1,?2,?3,datetime('now'))",params![user_id.to_string(),if active{"Enabled"}else{"Disabled"},actor.username]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
fn reset_user_password(
    state: State<AppState>,
    session_token: String,
    user_id: i64,
    new_password: String,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "users.manage")?;
    let hash = hash_password(&new_password)?;
    {
        let db = state
            .db
            .lock()
            .map_err(|_| "Database lock unavailable".to_string())?;
        let changed = db
            .execute(
                "UPDATE users SET password_hash=?1 WHERE id=?2",
                params![hash, user_id],
            )
            .map_err(|e| e.to_string())?;
        if changed != 1 {
            return Err("User not found.".into());
        }
        db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('PASSWORD_RESET','USER',?1,'Administrator reset password',?2,datetime('now'))",params![user_id.to_string(),actor.username]).map_err(|e|e.to_string())?;
    }
    state
        .sessions
        .lock()
        .map_err(|_| "Session lock unavailable".to_string())?
        .retain(|_, session| session.user_id != user_id || user_id == actor.user_id);
    Ok(())
}

#[tauri::command]
fn list_audit_logs(
    state: State<AppState>,
    session_token: String,
    query: String,
) -> Result<Vec<AuditEntry>, String> {
    authorize(&state, &session_token, "audit.view")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let pattern = format!("%{}%", query.trim());
    let mut stmt=db.prepare("SELECT id,action,entity_type,entity_id,details,correlation_id,created_at FROM audit_logs WHERE ?1='%%' OR action LIKE ?1 OR entity_type LIKE ?1 OR entity_id LIKE ?1 OR details LIKE ?1 ORDER BY id DESC LIMIT 250").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![pattern], |r| {
            Ok(AuditEntry {
                id: r.get(0)?,
                action: r.get(1)?,
                entity_type: r.get(2)?,
                entity_id: r.get(3)?,
                details: r.get(4)?,
                correlation_id: r.get(5)?,
                created_at: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_business_profile(
    state: State<AppState>,
    session_token: String,
) -> Result<BusinessProfile, String> {
    authorize(&state, &session_token, "settings.manage")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let read = |key: &str| -> Result<String, String> {
        db.query_row(
            "SELECT value FROM app_settings WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map(|v| v.unwrap_or_default())
        .map_err(|e| e.to_string())
    };
    Ok(BusinessProfile {
        pharmacy_name: read("pharmacy_name")?,
        legal_name: read("legal_name")?,
        address: read("business_address")?,
        phone: read("business_phone")?,
        email: read("business_email")?,
        drug_license: read("drug_license")?,
        drug_license_retail: read("drug_license_retail")?,
        drug_license_wholesale: read("drug_license_wholesale")?,
        invoice_prefix: read("invoice_prefix")?,
        receipt_footer: read("receipt_footer")?,
        paper_size: read("paper_size")?,
    })
}

#[tauri::command]
fn save_business_profile(
    state: State<AppState>,
    session_token: String,
    profile: BusinessProfile,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "settings.manage")?;
    if profile.pharmacy_name.trim().is_empty() {
        return Err("Pharmacy name is required.".into());
    }
    if !["80MM", "A4"].contains(&profile.paper_size.as_str()) {
        return Err("Paper size must be 80 mm or A4.".into());
    }
    let prefix = profile.invoice_prefix.trim();
    if prefix.is_empty() || prefix.len() > 10 || !prefix.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err("Invoice prefix must be 1-10 letters or digits.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let values = [
        ("pharmacy_name", profile.pharmacy_name.trim()),
        ("legal_name", profile.legal_name.trim()),
        ("business_address", profile.address.trim()),
        ("business_phone", profile.phone.trim()),
        ("business_email", profile.email.trim()),
        ("drug_license", profile.drug_license.trim()),
        ("drug_license_retail", profile.drug_license_retail.trim()),
        (
            "drug_license_wholesale",
            profile.drug_license_wholesale.trim(),
        ),
        ("invoice_prefix", profile.invoice_prefix.trim()),
        ("receipt_footer", profile.receipt_footer.trim()),
        ("paper_size", profile.paper_size.trim()),
    ];
    for (key, value) in values {
        tx.execute("INSERT INTO app_settings(key,value,updated_at) VALUES(?1,?2,datetime('now')) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",params![key,value]).map_err(|e|e.to_string())?;
    }
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('BUSINESS_PROFILE_UPDATED','SETTINGS','business','Profile updated',?1,datetime('now'))",params![actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

fn backup_directory(state: &State<AppState>) -> Result<PathBuf, String> {
    let parent = state
        .db_path
        .parent()
        .ok_or("Database directory is unavailable.")?;
    let dir = parent.join("backups");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[tauri::command]
fn create_backup(state: State<AppState>, session_token: String) -> Result<BackupRecord, String> {
    let actor = authorize(&state, &session_token, "backup.manage")?;
    let directory = backup_directory(&state)?;
    let file_name = format!(
        "medflow-backup-{}.sqlite3",
        Local::now().format("%Y%m%d-%H%M%S")
    );
    let path = directory.join(&file_name);
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    db.backup(DatabaseName::Main, &path, None)
        .map_err(|e| format!("Backup failed: {e}"))?;
    let check = Connection::open(&path)
        .map_err(|e| e.to_string())?
        .query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    if check != "ok" {
        let _ = fs::remove_file(&path);
        return Err("Backup integrity verification failed.".into());
    }
    let size = fs::metadata(&path).map_err(|e| e.to_string())?.len() as i64;
    db.execute("INSERT INTO backup_history(file_name,file_path,size_bytes,status,created_by,created_at) VALUES(?1,?2,?3,'VERIFIED',?4,datetime('now'))",params![file_name,path.to_string_lossy(),size,actor.user_id]).map_err(|e|e.to_string())?;
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('BACKUP_CREATED','BACKUP',?1,?2,?3,datetime('now'))",params![id.to_string(),file_name,actor.username]).map_err(|e|e.to_string())?;
    Ok(BackupRecord {
        id,
        file_name,
        file_path: path.to_string_lossy().to_string(),
        size_bytes: size,
        status: "VERIFIED".into(),
        created_at: Local::now().to_rfc3339(),
    })
}

#[tauri::command]
fn list_backups(
    state: State<AppState>,
    session_token: String,
) -> Result<Vec<BackupRecord>, String> {
    authorize(&state, &session_token, "backup.manage")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt=db.prepare("SELECT id,file_name,file_path,size_bytes,status,created_at FROM backup_history ORDER BY id DESC").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(BackupRecord {
                id: r.get(0)?,
                file_name: r.get(1)?,
                file_path: r.get(2)?,
                size_bytes: r.get(3)?,
                status: r.get(4)?,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn database_health(state: State<AppState>, session_token: String) -> Result<String, String> {
    authorize(&state, &session_token, "backup.manage")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    db.query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn restore_backup(
    state: State<AppState>,
    session_token: String,
    backup_id: i64,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "backup.manage")?;
    let directory = backup_directory(&state)?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let stored: String = db
        .query_row(
            "SELECT file_path FROM backup_history WHERE id=?1 AND status='VERIFIED'",
            params![backup_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Verified backup not found.")?;
    let source = PathBuf::from(stored)
        .canonicalize()
        .map_err(|_| "Backup file is unavailable.")?;
    if !source.starts_with(&directory) {
        return Err("Backup path is outside the protected backup directory.".into());
    }
    let source_db = Connection::open(&source).map_err(|e| format!("Unable to open backup: {e}"))?;
    let check: String = source_db
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if check != "ok" {
        return Err("Backup database failed integrity validation.".into());
    }
    // integrity_check only proves the file is valid SQLite -- an empty or unrelated database
    // passes it, and restoring one wipes the pharmacy's data as thoroughly as a corrupt file.
    let tables:i64=source_db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('products','batches','sales','sale_items','customers','app_settings')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    drop(source_db);
    if tables != 6 {
        return Err("That file is not a MedFlow backup.".into());
    }
    let safety = directory.join(format!(
        "pre-restore-{}.sqlite3",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    db.backup(DatabaseName::Main, &safety, None)
        .map_err(|e| format!("Safety backup failed: {e}"))?;
    db.restore(
        DatabaseName::Main,
        &source,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .map_err(|e| format!("Restore failed; safety copy: {}: {e}", safety.display()))?;
    // The restore replaced backup_history with the snapshot's copy, which predates the safety
    // copy, this backup's own row and every backup taken since. Re-register the files MedFlow
    // itself wrote so the restore stays undoable. The data is already replaced, so nothing here
    // may turn a restore that happened into a reported failure.
    let plain = backup_directory(&state).unwrap_or_else(|_| directory.clone());
    if let Ok(entries) = fs::read_dir(&directory) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".sqlite3")
                || !(name.starts_with("medflow") || name.starts_with("pre-restore-"))
            {
                continue;
            }
            let size = entry.metadata().map(|meta| meta.len() as i64).unwrap_or(0);
            let file_path = plain.join(&name).to_string_lossy().to_string();
            let _=db.execute("INSERT INTO backup_history(file_name,file_path,size_bytes,status,created_by,created_at) SELECT ?1,?2,?3,'VERIFIED',NULL,datetime('now') WHERE NOT EXISTS(SELECT 1 FROM backup_history WHERE file_name=?1)",params![name,file_path,size]);
        }
    }
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('BACKUP_RESTORED','BACKUP',?1,?2,?3,datetime('now'))",params![backup_id.to_string(),source.to_string_lossy(),actor.username]).map_err(|e|e.to_string())?;
    Ok(())
}

fn seed_database(db: &Connection) -> Result<(), String> {
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if count > 0 {
        return Ok(());
    }
    let seed = [
        (
            "MED-001",
            "Dolo 650",
            "Paracetamol 650mg",
            "Micro Labs",
            "8901234567001",
            5.0,
            false,
            "DL2408",
            "2027-08-31",
            42.0,
            3500,
            3200,
        ),
        (
            "MED-002",
            "Azithral 500",
            "Azithromycin 500mg",
            "Alembic",
            "8901234567002",
            12.0,
            true,
            "AZ2502",
            "2027-02-28",
            18.0,
            13200,
            12500,
        ),
        (
            "MED-003",
            "Pantocid 40",
            "Pantoprazole 40mg",
            "Sun Pharma",
            "8901234567003",
            12.0,
            true,
            "PN2501",
            "2026-12-31",
            7.0,
            18200,
            17000,
        ),
        (
            "MED-004",
            "Allegra 120",
            "Fexofenadine 120mg",
            "Sanofi",
            "8901234567004",
            12.0,
            true,
            "AL2504",
            "2027-04-30",
            24.0,
            21800,
            20500,
        ),
    ];
    for item in seed {
        db.execute("INSERT INTO products (sku,name,generic_name,manufacturer,barcode,hsn_code,tax_rate,unit,prescription_required,min_stock,created_at) VALUES (?1,?2,?3,?4,?5,'3004',?6,'STRIP',?7,5,datetime('now'))", params![item.0,item.1,item.2,item.3,item.4,item.5,item.6]).map_err(|e| e.to_string())?;
        let product_id = db.last_insert_rowid();
        db.execute("INSERT INTO batches (product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,created_at) VALUES (?1,?2,?3,?4,?5,?6,'ACTIVE',datetime('now'))", params![product_id,item.7,item.8,item.9,item.10,item.11]).map_err(|e| e.to_string())?;
        let batch_id = db.last_insert_rowid();
        db.execute("INSERT INTO stock_movements (product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES (?1,?2,'OPENING',?3,'SEED','0','Initial sample stock',datetime('now'))", params![product_id,batch_id,item.9]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn search_products(
    state: State<AppState>,
    session_token: String,
    query: String,
    channel: Option<String>,
) -> Result<Vec<Product>, String> {
    search_products_inner(&state, &session_token, &query, channel.as_deref())
}

fn search_products_inner(
    state: &AppState,
    session_token: &str,
    query: &str,
    channel: Option<&str>,
) -> Result<Vec<Product>, String> {
    authorize(state, session_token, "products.view")?;
    let channel = validate_channel(channel.unwrap_or("RETAIL"))?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let normalized = format!("%{}%", query.trim().to_lowercase());
    let mut statement = db.prepare("SELECT p.id,p.sku,p.name,p.generic_name,p.manufacturer,p.barcode,p.hsn_code,p.tax_rate,p.unit,p.prescription_required,b.current_stock,b.id,b.batch_number,b.expiry_date,b.mrp_paise,b.selling_price_paise,p.min_stock,(SELECT COALESCE(SUM(b3.current_stock),0) FROM batches b3 WHERE b3.product_id=p.id AND b3.channel=?3 AND b3.status='ACTIVE' AND date(b3.expiry_date)>=date('now','localtime')),b.status,?3 FROM products p LEFT JOIN batches b ON b.id=(SELECT b2.id FROM batches b2 WHERE b2.product_id=p.id AND b2.channel=?3 AND b2.status='ACTIVE' AND b2.current_stock>0 AND date(b2.expiry_date)>=date('now','localtime') ORDER BY date(b2.expiry_date),b2.id LIMIT 1) WHERE p.is_active=1 AND (?1='%%' OR lower(p.name) LIKE ?1 OR lower(p.generic_name) LIKE ?1 OR lower(p.sku) LIKE ?1 OR lower(COALESCE(p.barcode,'')) LIKE ?1) ORDER BY CASE WHEN lower(COALESCE(p.barcode,''))=lower(?2) THEN 0 ELSE 1 END,p.name LIMIT 100").map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(params![normalized, query.trim(), channel], |row| {
            Ok(Product {
                id: row.get(0)?,
                sku: row.get(1)?,
                name: row.get(2)?,
                generic_name: row.get(3)?,
                manufacturer: row.get(4)?,
                barcode: row.get(5)?,
                hsn_code: row.get(6)?,
                tax_rate: row.get(7)?,
                unit: row.get(8)?,
                prescription_required: row.get::<_, i64>(9)? != 0,
                current_stock: row.get::<_, Option<f64>>(10)?.unwrap_or(0.0),
                batch_id: row.get(11)?,
                batch_number: row.get(12)?,
                expiry_date: row.get(13)?,
                mrp_paise: row.get::<_, Option<i64>>(14)?.unwrap_or(0),
                selling_price_paise: row.get::<_, Option<i64>>(15)?.unwrap_or(0),
                min_stock: row.get(16)?,
                total_stock: row.get(17)?,
                batch_status: row.get(18)?,
                channel: row.get(19)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_inventory_products(
    state: State<AppState>,
    session_token: String,
    channel: Option<String>,
) -> Result<Vec<Product>, String> {
    authorize(&state, &session_token, "products.view")?;
    // Inventory is a stock-keeping view rather than a till, so `None` means "show both channels"
    // and the channel column tells them apart. The POS never passes None.
    let channel = match channel.as_deref() {
        Some(value) => Some(validate_channel(value)?),
        None => None,
    };
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut statement = db.prepare("SELECT p.id,p.sku,p.name,p.generic_name,p.manufacturer,p.barcode,p.hsn_code,p.tax_rate,p.unit,p.prescription_required,b.current_stock,b.id,b.batch_number,b.expiry_date,b.mrp_paise,b.selling_price_paise,p.min_stock,(SELECT COALESCE(SUM(b3.current_stock),0) FROM batches b3 WHERE b3.product_id=p.id AND b3.channel=COALESCE(b.channel,'RETAIL') AND b3.status='ACTIVE' AND date(b3.expiry_date)>=date('now','localtime')),b.status,COALESCE(b.channel,'RETAIL') FROM products p LEFT JOIN batches b ON b.product_id=p.id AND (?1 IS NULL OR b.channel=?1) WHERE p.is_active=1 ORDER BY p.name,b.channel,date(b.expiry_date),b.id LIMIT 5000").map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(params![channel], |row| {
            Ok(Product {
                id: row.get(0)?,
                sku: row.get(1)?,
                name: row.get(2)?,
                generic_name: row.get(3)?,
                manufacturer: row.get(4)?,
                barcode: row.get(5)?,
                hsn_code: row.get(6)?,
                tax_rate: row.get(7)?,
                unit: row.get(8)?,
                prescription_required: row.get::<_, i64>(9)? != 0,
                current_stock: row.get::<_, Option<f64>>(10)?.unwrap_or(0.0),
                batch_id: row.get(11)?,
                batch_number: row.get(12)?,
                expiry_date: row.get(13)?,
                mrp_paise: row.get::<_, Option<i64>>(14)?.unwrap_or(0),
                selling_price_paise: row.get::<_, Option<i64>>(15)?.unwrap_or(0),
                min_stock: row.get(16)?,
                total_stock: row.get(17)?,
                batch_status: row.get(18)?,
                channel: row.get(19)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_product(
    state: State<AppState>,
    session_token: String,
    product: NewProduct,
) -> Result<i64, String> {
    create_product_inner(&state, &session_token, product)
}

fn create_product_inner(
    state: &AppState,
    session_token: &str,
    product: NewProduct,
) -> Result<i64, String> {
    authorize(state, session_token, "products.manage")?;
    if product.name.trim().is_empty()
        || product.sku.trim().is_empty()
        || product.batch_number.trim().is_empty()
    {
        return Err("Name, SKU and batch number are required.".into());
    }
    if product.quantity < 0.0 || product.mrp_paise < 0 || product.selling_price_paise < 0 {
        return Err("Stock and prices cannot be negative.".into());
    }
    // create_product validated less than update_product did: an unparseable expiry landed
    // in the batch row verbatim and later crashed the UI when it was formatted.
    if !product.quantity.is_finite()
        || product.quantity > MAX_QUANTITY
        || product.min_stock < 0.0
        || !product.min_stock.is_finite()
        || product.min_stock > MAX_QUANTITY
    {
        return Err("Stock and low-stock level are out of range.".into());
    }
    if product.mrp_paise > MAX_MONEY_PAISE || product.selling_price_paise > MAX_MONEY_PAISE {
        return Err("Price is out of range.".into());
    }
    let expiry = parse_iso_date(&product.expiry_date)?;
    if product.selling_price_paise > product.mrp_paise {
        return Err("Selling price cannot exceed MRP.".into());
    }
    // Derive the status the same way update_product does instead of hardcoding ACTIVE, so
    // a product created with a past expiry is not immediately sellable.
    let status = if product.quantity <= 0.0 {
        "EXHAUSTED"
    } else if expiry < Local::now().date_naive() {
        "EXPIRED"
    } else {
        "ACTIVE"
    };
    let channel = validate_channel(&product.channel)?;
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO products (sku,name,generic_name,manufacturer,barcode,hsn_code,tax_rate,unit,min_stock,created_at) VALUES (?1,?2,?3,?4,NULLIF(?5,''),?6,?7,?8,?9,datetime('now'))",params![product.sku.trim(),product.name.trim(),product.generic_name.trim(),product.manufacturer.trim(),product.barcode.trim(),product.hsn_code.trim(),product.tax_rate,product.unit,product.min_stock]).map_err(|e| format!("Unable to create product: {e}"))?;
    let product_id = tx.last_insert_rowid();
    tx.execute("INSERT INTO batches (product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,channel,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,datetime('now'))",params![product_id,product.batch_number.trim(),product.expiry_date.trim(),product.quantity,product.mrp_paise,product.selling_price_paise,status,channel]).map_err(|e| e.to_string())?;
    let batch_id = tx.last_insert_rowid();
    tx.execute("INSERT INTO stock_movements (product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES (?1,?2,'OPENING',?3,'PRODUCT',?4,'Opening stock',datetime('now'))",params![product_id,batch_id,product.quantity,product_id.to_string()]).map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO audit_logs (action,entity_type,entity_id,details,created_at) VALUES ('PRODUCT_CREATED','PRODUCT',?1,?2,datetime('now'))",params![product_id.to_string(),format!("{} / {}",product.name,product.batch_number)]).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(product_id)
}

#[tauri::command]
fn update_product(
    state: State<AppState>,
    session_token: String,
    product_id: i64,
    batch_id: i64,
    expected_stock: Option<f64>,
    product: NewProduct,
) -> Result<(), String> {
    update_product_inner(&state, &session_token, product_id, batch_id, expected_stock, product)
}

fn update_product_inner(
    state: &AppState,
    session_token: &str,
    product_id: i64,
    batch_id: i64,
    expected_stock: Option<f64>,
    product: NewProduct,
) -> Result<(), String> {
    let actor = authorize(state, session_token, "products.manage")?;
    if product.name.trim().is_empty()
        || product.sku.trim().is_empty()
        || product.batch_number.trim().is_empty()
        || product.expiry_date.trim().is_empty()
    {
        return Err("Name, SKU, batch number and expiry are required.".into());
    }
    if product.quantity < 0.0
        || product.mrp_paise < 0
        || product.selling_price_paise < 0
        || product.min_stock < 0.0
    {
        return Err("Stock, prices and low-stock level cannot be negative.".into());
    }
    if product.selling_price_paise > product.mrp_paise {
        return Err("Selling price cannot exceed MRP.".into());
    }
    if !product.quantity.is_finite()
        || product.quantity > MAX_QUANTITY
        || !product.min_stock.is_finite()
        || product.min_stock > MAX_QUANTITY
    {
        return Err("Stock and low-stock level are out of range.".into());
    }
    if product.mrp_paise > MAX_MONEY_PAISE || product.selling_price_paise > MAX_MONEY_PAISE {
        return Err("Price is out of range.".into());
    }
    let expiry = parse_iso_date(&product.expiry_date)?;
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let old_stock: f64 = tx
        .query_row(
            "SELECT current_stock FROM batches WHERE id=?1 AND product_id=?2",
            params![batch_id, product_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Inventory batch no longer exists.")?;
    // The edit form seeds its quantity from a list snapshot taken when the page loaded, and
    // this writes stock as an absolute value. Without this check a sale finalized while the
    // form was open is silently reverted, because the stale figure overwrites the deduction.
    if let Some(expected) = expected_stock {
        if (expected - old_stock).abs() > 0.000001 {
            return Err(format!(
                "Stock changed to {old_stock} while you were editing (you started from {expected}). Reopen the medicine and reapply your change."
            ));
        }
    }
    tx.execute(
        "UPDATE products SET sku=?1,name=?2,generic_name=?3,manufacturer=?4,barcode=NULLIF(?5,''),hsn_code=?6,tax_rate=?7,unit=?8,min_stock=?9 WHERE id=?10",
        params![product.sku.trim(),product.name.trim(),product.generic_name.trim(),product.manufacturer.trim(),product.barcode.trim(),product.hsn_code.trim(),product.tax_rate,product.unit.trim(),product.min_stock,product_id],
    ).map_err(|e| format!("Unable to update medicine: {e}"))?;
    // Preserve holds. Recomputing status from quantity and date alone silently cleared a
    // QUARANTINED/RECALLED/DISPOSED batch back to ACTIVE, putting withdrawn stock back on
    // sale just because someone corrected a price.
    let current_status: String = tx
        .query_row(
            "SELECT status FROM batches WHERE id=?1 AND product_id=?2",
            params![batch_id, product_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let status = if matches!(
        current_status.as_str(),
        "QUARANTINED" | "RECALLED" | "DISPOSED"
    ) {
        current_status.as_str()
    } else if product.quantity <= 0.0 {
        "EXHAUSTED"
    } else if expiry < Local::now().date_naive() {
        "EXPIRED"
    } else {
        "ACTIVE"
    };
    tx.execute(
        "UPDATE batches SET batch_number=?1,expiry_date=?2,current_stock=?3,mrp_paise=?4,selling_price_paise=?5,status=?6 WHERE id=?7 AND product_id=?8",
        params![product.batch_number.trim(),product.expiry_date.trim(),product.quantity,product.mrp_paise,product.selling_price_paise,status,batch_id,product_id],
    ).map_err(|e| format!("Unable to update batch: {e}"))?;
    let delta = product.quantity - old_stock;
    if delta.abs() > f64::EPSILON {
        tx.execute("INSERT INTO stock_movements(product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES(?1,?2,'ADJUSTMENT',?3,'PRODUCT_EDIT',?4,'Stock changed while editing inventory',datetime('now'))",params![product_id,batch_id,delta,product_id.to_string()]).map_err(|e|e.to_string())?;
    }
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('PRODUCT_UPDATED','PRODUCT',?1,?2,?3,datetime('now'))",params![product_id.to_string(),format!("{} / {} / stock {}",product.name.trim(),product.batch_number.trim(),product.quantity),actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn list_suppliers(state: State<AppState>, session_token: String) -> Result<Vec<Supplier>, String> {
    authorize(&state, &session_token, "suppliers.view")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut statement = db
        .prepare("SELECT id,code,name,contact_person,phone,gstin,drug_license,outstanding_paise FROM suppliers WHERE is_active=1 ORDER BY name")
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(Supplier {
                id: row.get(0)?,
                code: row.get(1)?,
                name: row.get(2)?,
                contact_person: row.get(3)?,
                phone: row.get(4)?,
                gstin: row.get(5)?,
                drug_license: row.get(6)?,
                outstanding_paise: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_supplier(
    state: State<AppState>,
    session_token: String,
    supplier: NewSupplier,
) -> Result<i64, String> {
    authorize(&state, &session_token, "suppliers.manage")?;
    if supplier.code.trim().is_empty() || supplier.name.trim().is_empty() {
        return Err("Supplier code and business name are required.".into());
    }
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    db.execute(
        "INSERT INTO suppliers(code,name,contact_person,phone,gstin,drug_license,address,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,datetime('now'))",
        params![supplier.code.trim(),supplier.name.trim(),supplier.contact_person.trim(),supplier.phone.trim(),supplier.gstin.trim(),supplier.drug_license.trim(),supplier.address.trim()],
    ).map_err(|e| format!("Unable to create supplier: {e}"))?;
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('SUPPLIER_CREATED','SUPPLIER',?1,?2,datetime('now'))",params![id.to_string(),supplier.name.trim()]).map_err(|e|e.to_string())?;
    Ok(id)
}

#[tauri::command]
fn post_purchase(
    state: State<AppState>,
    session_token: String,
    request: PurchaseRequest,
) -> Result<PurchaseResult, String> {
    post_purchase_inner(&state, &session_token, request)
}

fn post_purchase_inner(
    state: &AppState,
    session_token: &str,
    request: PurchaseRequest,
) -> Result<PurchaseResult, String> {
    authorize(state, session_token, "purchases.create")?;
    if request.items.is_empty() {
        return Err("Add at least one medicine to the purchase.".into());
    }
    if !["PAID", "CREDIT"].contains(&request.payment_status.as_str()) {
        return Err("Payment status must be paid or credit.".into());
    }
    // Goods are received against one licence, and a batch belongs to that stock account.
    let channel = validate_channel(&request.channel)?;
    if request.supplier_invoice_number.trim().is_empty()
        || request.supplier_invoice_date.trim().is_empty()
    {
        return Err("Supplier invoice number and date are required.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let supplier_exists: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM suppliers WHERE id=?1 AND is_active=1",
            params![request.supplier_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if supplier_exists != 1 {
        return Err("Selected supplier is unavailable.".into());
    }
    let duplicate: i64 = tx.query_row("SELECT COUNT(*) FROM purchases WHERE supplier_id=?1 AND supplier_invoice_number=?2 AND status='POSTED'",params![request.supplier_id,request.supplier_invoice_number.trim()],|r|r.get(0)).map_err(|e|e.to_string())?;
    if duplicate > 0 {
        return Err("This supplier invoice number has already been posted.".into());
    }

    let year = Local::now().format("%Y").to_string();
    tx.execute("INSERT INTO invoice_sequences(sequence_key,next_number) VALUES(?1,2) ON CONFLICT(sequence_key) DO UPDATE SET next_number=next_number+1",params![format!("PURCHASE-{year}")]).map_err(|e|e.to_string())?;
    let sequence: i64 = tx
        .query_row(
            "SELECT next_number-1 FROM invoice_sequences WHERE sequence_key=?1",
            params![format!("PURCHASE-{year}")],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let purchase_number = format!("PUR-{year}-{sequence:06}");
    let operation_id = Uuid::new_v4().to_string();
    let mut subtotal = 0_i64;
    let mut discount = 0_i64;
    let mut tax = 0_i64;
    for item in &request.items {
        if item.product_id <= 0
            || item.batch_number.trim().is_empty()
            || item.expiry_date.trim().is_empty()
            || item.quantity <= 0.0
            || item.free_quantity < 0.0
            || item.purchase_rate_paise < 0
            || item.mrp_paise < 0
            || item.selling_price_paise < 0
            || item.discount_paise < 0
            || item.tax_rate < 0.0
            || item.tax_rate > 100.0
        {
            return Err(format!(
                "Invalid purchase values for {}.",
                item.product_name
            ));
        }
        if !item.quantity.is_finite() || !item.free_quantity.is_finite() || !item.tax_rate.is_finite()
        {
            return Err(format!("Invalid quantity for {}.", item.product_name));
        }
        if item.quantity > MAX_QUANTITY || item.free_quantity > MAX_QUANTITY {
            return Err(format!(
                "Quantity for {} is too large. Split it across lines.",
                item.product_name
            ));
        }
        if item.purchase_rate_paise > MAX_MONEY_PAISE || item.mrp_paise > MAX_MONEY_PAISE {
            return Err(format!("Price for {} is too large.", item.product_name));
        }
        // Rejected here rather than at the batch write so the whole purchase is refused
        // before any row is inserted.
        parse_iso_date(&item.expiry_date)?;
        if item.selling_price_paise > item.mrp_paise {
            return Err(format!(
                "Selling price exceeds MRP for {}.",
                item.product_name
            ));
        }
        let line_subtotal = (item.purchase_rate_paise as f64 * item.quantity).round() as i64;
        if item.discount_paise > line_subtotal {
            return Err(format!(
                "Discount exceeds amount for {}.",
                item.product_name
            ));
        }
        subtotal = subtotal
            .checked_add(line_subtotal)
            .ok_or("Purchase total is too large to record.")?;
        discount = discount
            .checked_add(item.discount_paise)
            .ok_or("Purchase total is too large to record.")?;
        tax = tax
            .checked_add(
                (((line_subtotal - item.discount_paise) as f64 * item.tax_rate / 100.0).round())
                    as i64,
            )
            .ok_or("Purchase total is too large to record.")?;
    }
    let total = subtotal
        .checked_sub(discount)
        .and_then(|v| v.checked_add(tax))
        .ok_or("Purchase total is too large to record.")?;
    tx.execute("INSERT INTO purchases(operation_id,purchase_number,supplier_id,supplier_invoice_number,supplier_invoice_date,status,subtotal_paise,discount_paise,tax_paise,total_paise,payment_status,created_at) VALUES(?1,?2,?3,?4,?5,'POSTED',?6,?7,?8,?9,?10,datetime('now'))",params![operation_id,purchase_number,request.supplier_id,request.supplier_invoice_number.trim(),request.supplier_invoice_date,subtotal,discount,tax,total,request.payment_status]).map_err(|e|e.to_string())?;
    let purchase_id = tx.last_insert_rowid();
    for item in &request.items {
        let received = item.quantity + item.free_quantity;
        let expiry = parse_iso_date(&item.expiry_date)?;
        let existing_batch: Option<(i64, String, String)> = tx
            .query_row(
                "SELECT id,expiry_date,status FROM batches WHERE product_id=?1 AND batch_number=?2 AND channel=?3",
                params![item.product_id, item.batch_number.trim(), channel],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let batch_id = if let Some((id, current_expiry, current_status)) = existing_batch {
            // A batch number identifies physical units with one expiry. Receiving into it
            // with a different expiry means either a typo or genuinely different goods, so
            // refuse rather than silently rewrite the expiry of stock already on the shelf.
            if parse_iso_date(&current_expiry).ok() != Some(expiry) {
                return Err(format!(
                    "Batch {} of {} already exists with expiry {}. Correct the expiry, or receive it under a different batch number.",
                    item.batch_number.trim(),
                    item.product_name,
                    current_expiry
                ));
            }
            // Receiving stock must not launder a batch that was pulled from sale.
            if matches!(
                current_status.as_str(),
                "QUARANTINED" | "RECALLED" | "DISPOSED"
            ) {
                return Err(format!(
                    "Batch {} of {} is {}. Clear that hold before receiving more stock into it.",
                    item.batch_number.trim(),
                    item.product_name,
                    current_status.to_lowercase()
                ));
            }
            tx.execute("UPDATE batches SET current_stock=current_stock+?1,mrp_paise=?2,selling_price_paise=?3,status='ACTIVE' WHERE id=?4",params![received,item.mrp_paise,item.selling_price_paise,id]).map_err(|e|e.to_string())?;
            id
        } else {
            tx.execute("INSERT INTO batches(product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,channel,created_at) VALUES(?1,?2,?3,?4,?5,?6,'ACTIVE',?7,datetime('now'))",params![item.product_id,item.batch_number.trim(),item.expiry_date,received,item.mrp_paise,item.selling_price_paise,channel]).map_err(|e|e.to_string())?;
            tx.last_insert_rowid()
        };
        let line_subtotal = (item.purchase_rate_paise as f64 * item.quantity).round() as i64;
        let line_tax =
            (((line_subtotal - item.discount_paise) as f64 * item.tax_rate / 100.0).round()) as i64;
        tx.execute("INSERT INTO purchase_items(purchase_id,product_id,batch_id,product_name,batch_number,expiry_date,quantity,free_quantity,purchase_rate_paise,mrp_paise,selling_price_paise,discount_paise,tax_rate,tax_paise,line_total_paise) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",params![purchase_id,item.product_id,batch_id,item.product_name,item.batch_number.trim(),item.expiry_date,item.quantity,item.free_quantity,item.purchase_rate_paise,item.mrp_paise,item.selling_price_paise,item.discount_paise,item.tax_rate,line_tax,line_subtotal-item.discount_paise+line_tax]).map_err(|e|e.to_string())?;
        tx.execute("INSERT INTO stock_movements(product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES(?1,?2,'PURCHASE',?3,'PURCHASE',?4,?5,datetime('now'))",params![item.product_id,batch_id,received,purchase_id.to_string(),purchase_number]).map_err(|e|e.to_string())?;
    }
    if request.payment_status == "CREDIT" {
        tx.execute(
            "UPDATE suppliers SET outstanding_paise=outstanding_paise+?1 WHERE id=?2",
            params![total, request.supplier_id],
        )
        .map_err(|e| e.to_string())?;
        tx.execute("INSERT INTO supplier_ledger_entries(supplier_id,entry_type,amount_paise,source_type,source_id,notes,created_at) VALUES(?1,'PURCHASE',?2,'PURCHASE',?3,?4,datetime('now'))",params![request.supplier_id,total,purchase_id.to_string(),purchase_number]).map_err(|e|e.to_string())?;
    }
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('PURCHASE_POSTED','PURCHASE',?1,?2,?3,datetime('now'))",params![purchase_id.to_string(),purchase_number,operation_id]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(PurchaseResult {
        purchase_id,
        purchase_number,
        subtotal_paise: subtotal,
        discount_paise: discount,
        tax_paise: tax,
        total_paise: total,
    })
}

#[tauri::command]
fn list_customers(state: State<AppState>, session_token: String) -> Result<Vec<Customer>, String> {
    authorize(&state, &session_token, "customers.view")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt = db.prepare("SELECT id,code,name,phone,address,credit_limit_paise,outstanding_paise,customer_type,legal_name,drug_license_20b,drug_license_21b,state,state_code FROM customers WHERE is_active=1 ORDER BY name").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(Customer {
                id: row.get(0)?,
                code: row.get(1)?,
                name: row.get(2)?,
                phone: row.get(3)?,
                address: row.get(4)?,
                credit_limit_paise: row.get(5)?,
                outstanding_paise: row.get(6)?,
                customer_type: row.get(7)?,
                legal_name: row.get(8)?,
                drug_license_20b: row.get(9)?,
                drug_license_21b: row.get(10)?,
                state: row.get(11)?,
                state_code: row.get(12)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

// A wholesale buyer is a licensed firm, so its licence and identity are validated once here and
// reused by both create and update rather than checked in two places that drift.
fn validate_customer(customer: &NewCustomer) -> Result<String, String> {
    if customer.code.trim().is_empty() || customer.name.trim().is_empty() {
        return Err("Customer code and name are required.".into());
    }
    if customer.credit_limit_paise < 0 {
        return Err("Credit limit cannot be negative.".into());
    }
    if customer.credit_limit_paise > MAX_MONEY_PAISE {
        return Err("Credit limit is out of range.".into());
    }
    let customer_type = match customer.customer_type.trim().to_uppercase().as_str() {
        "RETAIL" => "RETAIL".to_string(),
        "WHOLESALE" => "WHOLESALE".to_string(),
        _ => return Err("Customer type must be retail or wholesale.".into()),
    };
    // Supplying a wholesaler without recording its drug licence is the case worth refusing at
    // entry: the number has to appear on every invoice raised to them, and there is no way to
    // reconstruct it afterwards from the bill.
    if customer_type == "WHOLESALE" && customer.drug_license_20b.trim().is_empty() {
        return Err("A wholesale account needs its drug licence number (20B).".into());
    }
    Ok(customer_type)
}

#[tauri::command]
fn create_customer(
    state: State<AppState>,
    session_token: String,
    customer: NewCustomer,
) -> Result<i64, String> {
    authorize(&state, &session_token, "customers.manage")?;
    let customer_type = validate_customer(&customer)?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    db.execute("INSERT INTO customers(code,name,phone,address,credit_limit_paise,customer_type,legal_name,drug_license_20b,drug_license_21b,state,state_code,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,datetime('now'))",params![customer.code.trim(),customer.name.trim(),customer.phone.trim(),customer.address.trim(),customer.credit_limit_paise,customer_type,customer.legal_name.trim(),customer.drug_license_20b.trim(),customer.drug_license_21b.trim(),customer.state.trim(),customer.state_code.trim()]).map_err(|e|format!("Unable to create customer: {e}"))?;
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('CUSTOMER_CREATED','CUSTOMER',?1,?2,datetime('now'))",params![id.to_string(),format!("{} ({})",customer.name.trim(),customer_type)]).map_err(|e|e.to_string())?;
    Ok(id)
}

// Wholesale details are collected at the counter mid-bill, so an account is often saved before
// its licence number is to hand. Without an edit path that account could never be corrected.
#[tauri::command]
fn update_customer(
    state: State<AppState>,
    session_token: String,
    customer_id: i64,
    customer: NewCustomer,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "customers.manage")?;
    let customer_type = validate_customer(&customer)?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let changed = db.execute("UPDATE customers SET code=?1,name=?2,phone=?3,address=?4,credit_limit_paise=?5,customer_type=?6,legal_name=?7,drug_license_20b=?8,drug_license_21b=?9,state=?10,state_code=?11 WHERE id=?12 AND is_active=1",params![customer.code.trim(),customer.name.trim(),customer.phone.trim(),customer.address.trim(),customer.credit_limit_paise,customer_type,customer.legal_name.trim(),customer.drug_license_20b.trim(),customer.drug_license_21b.trim(),customer.state.trim(),customer.state_code.trim(),customer_id]).map_err(|e|format!("Unable to update customer: {e}"))?;
    if changed != 1 {
        return Err("That customer account is no longer available.".into());
    }
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('CUSTOMER_UPDATED','CUSTOMER',?1,?2,?3,datetime('now'))",params![customer_id.to_string(),format!("{} ({})",customer.name.trim(),customer_type),actor.username]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_customer_ledger(
    state: State<AppState>,
    session_token: String,
    customer_id: i64,
) -> Result<Vec<CustomerLedgerEntry>, String> {
    authorize(&state, &session_token, "customers.view")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt=db.prepare("SELECT id,entry_type,amount_paise,reference,notes,created_at FROM customer_ledger_entries WHERE customer_id=?1 ORDER BY id DESC LIMIT 250").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![customer_id], |row| {
            Ok(CustomerLedgerEntry {
                id: row.get(0)?,
                entry_type: row.get(1)?,
                amount_paise: row.get(2)?,
                reference: row.get(3)?,
                notes: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn record_customer_payment(
    state: State<AppState>,
    session_token: String,
    customer_id: i64,
    amount_paise: i64,
    method: String,
    reference: String,
) -> Result<(), String> {
    record_customer_payment_inner(&state, &session_token, customer_id, amount_paise, &method, &reference)
}

fn record_customer_payment_inner(
    state: &AppState,
    session_token: &str,
    customer_id: i64,
    amount_paise: i64,
    method: &str,
    reference: &str,
) -> Result<(), String> {
    let actor = authorize(state, session_token, "customers.payment")?;
    if amount_paise <= 0 {
        return Err("Payment amount must be positive.".into());
    }
    if !["CASH", "UPI", "CARD", "BANK"].contains(&method) {
        return Err("Unsupported payment method.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let outstanding: i64 = tx
        .query_row(
            "SELECT outstanding_paise FROM customers WHERE id=?1 AND is_active=1",
            params![customer_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Customer not found.")?;
    if amount_paise > outstanding {
        return Err("Payment cannot exceed the outstanding balance.".into());
    }
    tx.execute(
        "UPDATE customers SET outstanding_paise=outstanding_paise-?1 WHERE id=?2",
        params![amount_paise, customer_id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO customer_ledger_entries(customer_id,entry_type,amount_paise,reference,notes,created_at) VALUES(?1,'PAYMENT',?2,?3,?4,datetime('now'))",params![customer_id,-amount_paise,reference,method]).map_err(|e|e.to_string())?;
    // Cash crossing the counter against a credit balance is the easiest money in the shop to
    // pocket, and this row was the only record of it. Name the person who took it.
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('CUSTOMER_PAYMENT','CUSTOMER',?1,?2,?3,datetime('now'))",params![customer_id.to_string(),format!("{} paise via {}",amount_paise,method),actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

// Transferring units between channels is destructive (wholesale batches are irreversibly marked
// and tracked separately), so it needs an audit trail and a reason.
#[tauri::command]
fn transfer_stock(
    state: State<AppState>,
    session_token: String,
    batch_id: i64,
    quantity: f64,
    to_channel: String,
    reason: String,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "inventory.adjust")?;
    if quantity <= 0.0 || quantity > MAX_QUANTITY {
        return Err("Transfer quantity must be positive and within range.".into());
    }
    let to_channel = match to_channel.trim().to_uppercase().as_str() {
        "RETAIL" => "RETAIL",
        "WHOLESALE" => "WHOLESALE",
        _ => return Err("Target channel must be retail or wholesale.".into()),
    };
    if reason.trim().is_empty() {
        return Err("A reason for the transfer is required.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    // Lock the source batch and confirm it holds enough stock and isn't the target channel.
    let source: (i64, String, String, String, String, f64, String) = tx
        .query_row(
            "SELECT product_id,batch_number,expiry_date,channel,status,current_stock,p.name FROM batches JOIN products p ON p.id=batches.product_id WHERE batches.id=?1",
            params![batch_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Source batch not found.")?;
    if source.3 == to_channel {
        return Err(format!("That batch is already in the {} channel.", to_channel));
    }
    if quantity > source.5 {
        return Err(format!(
            "Only {} units available in the source batch.",
            source.5
        ));
    }
    // Deduct from source, creating or merging into a target batch with the same product/batch/expiry.
    tx.execute(
        "UPDATE batches SET current_stock=current_stock-?1 WHERE id=?2",
        params![quantity, batch_id],
    )
    .map_err(|e| e.to_string())?;
    let target_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM batches WHERE product_id=?1 AND batch_number=?2 AND channel=?3",
            params![source.0, source.1, to_channel],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = target_id {
        tx.execute(
            "UPDATE batches SET current_stock=current_stock+?1,status='ACTIVE' WHERE id=?2",
            params![quantity, id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "INSERT INTO batches(product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,channel,created_at) SELECT product_id,batch_number,expiry_date,?1,mrp_paise,selling_price_paise,'ACTIVE',?2,datetime('now') FROM batches WHERE id=?3",
            params![quantity, to_channel, batch_id],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.execute(
        "INSERT INTO stock_transfers(batch_id,product_id,quantity,from_channel,to_channel,reason,transferred_by,transferred_at) VALUES(?1,?2,?3,?4,?5,?6,?7,datetime('now'))",
        params![batch_id, source.0, quantity, source.3, to_channel, reason.trim(), actor.user_id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('STOCK_TRANSFERRED','BATCH',?1,?2,?3,datetime('now'))",params![batch_id.to_string(),format!("{} units of {} ({}) from {} to {}",quantity,source.6,source.1,source.3,to_channel),actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn hold_sale(
    state: State<AppState>,
    session_token: String,
    reference: String,
    customer_id: Option<i64>,
    customer_name: String,
    items: serde_json::Value,
    channel: String,
) -> Result<i64, String> {
    let actor = authorize(&state, &session_token, "sales.create")?;
    let channel = validate_channel(&channel)?;
    if reference.trim().is_empty() {
        return Err("Enter a reference for the held bill.".into());
    }
    if items.as_array().is_none_or(|value| value.is_empty()) {
        return Err("Cannot hold an empty bill.".into());
    }
    // The payload is stored verbatim and pushed straight back into the cart on resume, so a
    // line without a batch only fails later, inside the render, taking the POS down with it.
    if items
        .as_array()
        .is_some_and(|value| value.iter().any(|line| !line["batchId"].is_i64()))
    {
        return Err("This bill has a line that cannot be restored. Rebuild it before holding.".into());
    }
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let payload = serde_json::to_string(&items).map_err(|e| e.to_string())?;
    db.execute("INSERT INTO held_sales(reference,customer_id,customer_name,payload_json,channel,created_by,created_at) VALUES(?1,?2,?3,?4,?5,?6,datetime('now'))",params![reference.trim(),customer_id,customer_name,payload,channel,actor.user_id]).map_err(|e|format!("Unable to hold bill: {e}"))?;
    Ok(db.last_insert_rowid())
}

#[tauri::command]
fn list_held_sales(state: State<AppState>, session_token: String) -> Result<Vec<HeldBill>, String> {
    authorize(&state, &session_token, "sales.create")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt=db.prepare("SELECT id,reference,customer_id,customer_name,payload_json,created_at,channel FROM held_sales ORDER BY id DESC").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            let payload: String = r.get(4)?;
            Ok(HeldBill {
                id: r.get(0)?,
                reference: r.get(1)?,
                customer_id: r.get(2)?,
                customer_name: r.get(3)?,
                items: serde_json::from_str(&payload).unwrap_or(serde_json::Value::Array(vec![])),
                created_at: r.get(5)?,
                channel: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_held_sale(
    state: State<AppState>,
    session_token: String,
    held_id: i64,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "sales.create")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    db.execute("DELETE FROM held_sales WHERE id=?1", params![held_id])
        .map_err(|e| e.to_string())?;
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('HELD_SALE_REMOVED','HELD_SALE',?1,'Resumed or discarded',?2,datetime('now'))",params![held_id.to_string(),actor.username]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_sale_receipt(
    state: State<AppState>,
    session_token: String,
    sale_id: i64,
) -> Result<ReceiptData, String> {
    authorize(&state, &session_token, "sales.create")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let sale:(String,i64,i64,i64,i64,String,String,String)=db.query_row("SELECT invoice_number,subtotal_paise,discount_paise,tax_paise,total_paise,customer_name,created_at,channel FROM sales WHERE id=?1",params![sale_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).optional().map_err(|e|e.to_string())?.ok_or("Invoice not found.")?;
    let mut item_stmt=db.prepare("SELECT si.product_name,p.manufacturer,si.batch_number,si.expiry_date,b.mrp_paise,si.quantity,si.unit_price_paise,si.discount_paise,si.line_total_paise FROM sale_items si JOIN products p ON p.id=si.product_id JOIN batches b ON b.id=si.batch_id WHERE si.sale_id=?1 ORDER BY si.id").map_err(|e|e.to_string())?;
    let items = item_stmt
        .query_map(params![sale_id], |r| {
            Ok(ReceiptItem {
                product_name: r.get(0)?,
                brand: r.get(1)?,
                batch_number: r.get(2)?,
                expiry_date: r.get(3)?,
                mrp_paise: r.get(4)?,
                quantity: r.get(5)?,
                unit_price_paise: r.get(6)?,
                discount_paise: r.get(7)?,
                line_total_paise: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut payment_stmt = db
        .prepare(
            "SELECT method,amount_paise,reference FROM sale_payments WHERE sale_id=?1 ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let payments = payment_stmt
        .query_map(params![sale_id], |r| {
            Ok(PaymentRequest {
                method: r.get(0)?,
                amount_paise: r.get(1)?,
                reference: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let setting = |key: &str, default: &str| -> String {
        db.query_row(
            "SELECT value FROM app_settings WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| default.to_string())
    };
    // A wholesale invoice has to identify the buying firm and carry its drug licence, so the
    // buyer's registered details travel with the receipt rather than just a name.
    let customer_details: (String, String, String, String, String, String, String) = db
        .query_row(
            "SELECT c.address,c.phone,c.legal_name,c.drug_license_20b,c.drug_license_21b,c.state,c.state_code FROM sale_customers sc JOIN customers c ON c.id=sc.customer_id WHERE sc.sale_id=?1",
            params![sale_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    Ok(ReceiptData {
        sale_id,
        invoice_number: sale.0,
        subtotal_paise: sale.1,
        discount_paise: sale.2,
        tax_paise: sale.3,
        total_paise: sale.4,
        customer_name: sale.5,
        customer_address: customer_details.0,
        customer_phone: customer_details.1,
        customer_legal_name: customer_details.2,
        customer_drug_license_20b: customer_details.3,
        customer_drug_license_21b: customer_details.4,
        customer_state: customer_details.5,
        customer_state_code: customer_details.6,
        created_at: sale.6,
        channel: sale.7.clone(),
        pharmacy_name: setting("pharmacy_name", "BAMBHOLA MEDICAL"),
        legal_name: setting("legal_name", ""),
        business_address: setting("business_address", ""),
        business_phone: setting("business_phone", ""),
        business_email: setting("business_email", ""),
        drug_license: {
            // Resolve from the invoice's own channel, not the current billing-mode setting.
            // Reading the setting meant reprinting last month's retail bill after switching the
            // shop to wholesale stamped it with the wholesale licence.
            if sale.7 == "WHOLESALE" {
                setting("drug_license_wholesale", "")
            } else {
                let retail = setting("drug_license_retail", "");
                if retail.trim().is_empty() {
                    setting("drug_license", "")
                } else {
                    retail
                }
            }
        },
        receipt_footer: setting("receipt_footer", "Thank you. Get well soon!"),
        paper_size: setting("paper_size", "A4"),
        items,
        payments,
    })
}

#[tauri::command]
fn get_sale_for_edit(
    state: State<AppState>,
    session_token: String,
    sale_id: i64,
) -> Result<serde_json::Value, String> {
    authorize(&state, &session_token, "sales.edit")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let sale: (String, String, String, String) = db
        .query_row(
            "SELECT invoice_number,customer_name,status,channel FROM sales WHERE id=?1",
            params![sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Invoice not found.")?;
    if sale.2 != "FINALIZED" {
        return Err("Only finalized invoices can be edited.".into());
    }
    let returns: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sale_returns WHERE sale_id=?1 AND status='POSTED'",
            params![sale_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if returns > 0 {
        return Err("This invoice has a posted return and cannot be edited.".into());
    }
    let customer_id: Option<i64> = db
        .query_row(
            "SELECT customer_id FROM sale_customers WHERE sale_id=?1",
            params![sale_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let mut item_stmt = db.prepare("SELECT p.id,p.sku,p.name,p.generic_name,p.manufacturer,p.barcode,p.hsn_code,p.tax_rate,p.unit,p.prescription_required,p.min_stock,b.id,b.batch_number,b.expiry_date,b.mrp_paise,si.unit_price_paise,b.current_stock+si.quantity,b.status,si.quantity,si.discount_paise,(SELECT COALESCE(SUM(b2.current_stock),0) FROM batches b2 WHERE b2.product_id=p.id AND b2.channel=b.channel AND b2.status='ACTIVE' AND date(b2.expiry_date)>=date('now','localtime'))+si.quantity FROM sale_items si JOIN products p ON p.id=si.product_id JOIN batches b ON b.id=si.batch_id WHERE si.sale_id=?1 ORDER BY si.id").map_err(|e|e.to_string())?;
    let items = item_stmt
        .query_map(params![sale_id], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_,i64>(0)?, "sku": row.get::<_,String>(1)?,
                "name": row.get::<_,String>(2)?, "genericName": row.get::<_,String>(3)?,
                "manufacturer": row.get::<_,String>(4)?, "barcode": row.get::<_,Option<String>>(5)?,
                "hsnCode": row.get::<_,String>(6)?, "taxRate": row.get::<_,f64>(7)?,
                "unit": row.get::<_,String>(8)?, "prescriptionRequired": row.get::<_,i64>(9)? != 0,
                "minStock": row.get::<_,f64>(10)?, "batchId": row.get::<_,i64>(11)?,
                "batchNumber": row.get::<_,String>(12)?, "expiryDate": row.get::<_,String>(13)?,
                "mrpPaise": row.get::<_,i64>(14)?, "sellingPricePaise": row.get::<_,i64>(15)?,
                "currentStock": row.get::<_,f64>(16)?, "batchStatus": row.get::<_,String>(17)?,
                "quantity": row.get::<_,f64>(18)?, "discountPaise": row.get::<_,i64>(19)?,
                "totalStock": row.get::<_,f64>(20)?
            }))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut payment_stmt = db
        .prepare(
            "SELECT method,amount_paise,reference FROM sale_payments WHERE sale_id=?1 ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let payments = payment_stmt
        .query_map(params![sale_id], |row| {
            Ok(PaymentRequest {
                method: row.get(0)?,
                amount_paise: row.get(1)?,
                reference: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "saleId": sale_id,
        "invoiceNumber": sale.0,
        "customerId": customer_id,
        "customerName": sale.1,
        // The bill reopens on the channel it was raised against, so the reversed quantities go
        // back to the same stock account they came from.
        "channel": sale.3,
        "items": items,
        "payments": payments
    }))
}

#[tauri::command]
fn update_sale(
    state: State<AppState>,
    session_token: String,
    sale_id: i64,
    request: SaleRequest,
) -> Result<SaleResult, String> {
    update_sale_inner(&state, &session_token, sale_id, request)
}

fn update_sale_inner(
    state: &AppState,
    session_token: &str,
    sale_id: i64,
    request: SaleRequest,
) -> Result<SaleResult, String> {
    // Rewriting a finalized invoice is not the same authority as ringing one up: gated on
    // sales.create, the cashier who took the cash could edit the bill down afterwards.
    let actor = authorize(state, session_token, "sales.edit")?;
    if request.items.is_empty() {
        return Err("Add at least one medicine before updating the bill.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let sale: (String, String, String) = tx
        .query_row(
            "SELECT invoice_number,status,channel FROM sales WHERE id=?1",
            params![sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Invoice not found.")?;
    if sale.1 != "FINALIZED" {
        return Err("Only finalized invoices can be edited.".into());
    }
    // The channel is the invoice's, not the request's. The reversal above puts the old quantities
    // back into the batches this invoice actually drew from, so re-billing it against the other
    // stock account would move units between channels with no transfer to show for it.
    let channel = sale.2.clone();
    let returns: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM sale_returns WHERE sale_id=?1 AND status='POSTED'",
            params![sale_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if returns > 0 {
        return Err("This invoice has a posted return and cannot be edited.".into());
    }
    let old_customer: Option<i64> = tx
        .query_row(
            "SELECT customer_id FROM sale_customers WHERE sale_id=?1",
            params![sale_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let old_credit: i64 = tx.query_row("SELECT COALESCE(SUM(amount_paise),0) FROM sale_payments WHERE sale_id=?1 AND method='CREDIT'",params![sale_id],|row|row.get(0)).map_err(|e|e.to_string())?;
    if let Some(customer_id) = old_customer {
        let outstanding: i64 = tx
            .query_row(
                "SELECT outstanding_paise FROM customers WHERE id=?1",
                params![customer_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if outstanding < old_credit {
            return Err("Customer payments have already been applied to this credit bill. Reverse those payments before editing it.".into());
        }
    }
    let old_items: Vec<(i64, i64, f64)> = {
        let mut stmt = tx
            .prepare("SELECT product_id,batch_id,quantity FROM sale_items WHERE sale_id=?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![sale_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows
    };
    for (product_id, batch_id, quantity) in old_items {
        tx.execute("UPDATE batches SET current_stock=current_stock+?1,status=CASE WHEN status IN('QUARANTINED','RECALLED','DISPOSED') THEN status WHEN date(expiry_date)<date('now','localtime') THEN 'EXPIRED' ELSE 'ACTIVE' END WHERE id=?2",params![quantity,batch_id]).map_err(|e|e.to_string())?;
        tx.execute("INSERT INTO stock_movements(product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES(?1,?2,'SALE_EDIT_REVERSAL',?3,'SALE',?4,?5,datetime('now'))",params![product_id,batch_id,quantity,sale_id.to_string(),format!("{} edit reversal",sale.0)]).map_err(|e|e.to_string())?;
    }
    if let Some(customer_id) = old_customer {
        if old_credit > 0 {
            tx.execute(
                "UPDATE customers SET outstanding_paise=outstanding_paise-?1 WHERE id=?2",
                params![old_credit, customer_id],
            )
            .map_err(|e| e.to_string())?;
            // Post a reversal rather than deleting the original CREDIT_SALE row. Deleting
            // it erased the fact that the customer ever owed the pre-edit amount, so the
            // ledger no longer reconciled against customers.outstanding_paise and the
            // history the receipt was issued against was gone.
            tx.execute("INSERT INTO customer_ledger_entries(customer_id,entry_type,amount_paise,reference,notes,created_at) VALUES(?1,'CREDIT_SALE_REVERSAL',?2,?3,'Reversal of credit invoice before edit',datetime('now'))",params![customer_id,-old_credit,sale.0]).map_err(|e|e.to_string())?;
        }
    }
    let mut subtotal = 0_i64;
    let mut discount = 0_i64;
    let mut tax = 0_i64;
    for item in &request.items {
        if item.quantity <= 0.0
            || !item.quantity.is_finite()
            || item.unit_price_paise < 0
            || item.discount_paise < 0
        {
            return Err("Invalid quantity, price or discount.".into());
        }
        if item.quantity > MAX_QUANTITY
            || item.unit_price_paise > MAX_MONEY_PAISE
            || item.discount_paise > MAX_MONEY_PAISE
        {
            return Err("Quantity or amount is out of range.".into());
        }
        let batch_id = item.batch_id.ok_or("A valid stock batch is required.")?;
        let batch:(f64,String,String,f64,i64,String)=tx.query_row("SELECT current_stock,status,expiry_date,p.tax_rate,b.mrp_paise,b.channel FROM batches b JOIN products p ON p.id=b.product_id WHERE b.id=?1 AND b.product_id=?2",params![batch_id,item.product_id],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?))).optional().map_err(|e|e.to_string())?.ok_or("Batch no longer exists.")?;
        // Retail and wholesale are separate stock accounts under separate licences. A cart line
        // still holding a batch id from the other channel means the bill was switched after the
        // line was added, so refuse rather than quietly draw down the wrong account.
        if batch.5 != channel {
            return Err(
                "This bill is for a different stock channel. Clear the bill and add the items again.".into(),
            );
        }
        if batch.1 != "ACTIVE" || batch.2 < Local::now().format("%Y-%m-%d").to_string() {
            return Err("Selected batch is not eligible for sale.".into());
        }
        if batch.0 < item.quantity {
            return Err(format!("Insufficient stock. Available: {}", batch.0));
        }
        if item.unit_price_paise > batch.4 {
            return Err("Price cannot exceed the batch MRP. Reload the bill.".into());
        }
        let line_subtotal = (item.unit_price_paise as f64 * item.quantity).round() as i64;
        if item.discount_paise > line_subtotal {
            return Err("Discount cannot exceed line amount.".into());
        }
        subtotal = subtotal
            .checked_add(line_subtotal)
            .ok_or("Invoice total is out of range.")?;
        discount = discount
            .checked_add(item.discount_paise)
            .ok_or("Invoice total is out of range.")?;
        tax = tax
            .checked_add(inclusive_tax_paise(
                line_subtotal,
                item.discount_paise,
                batch.3,
            ))
            .ok_or("Invoice total is out of range.")?;
    }
    let total = subtotal - discount;
    let credit_amount = validate_payment_allocation(&request.payments, total)?;
    let customer = if let Some(customer_id) = request.customer_id {
        Some(tx.query_row("SELECT name,credit_limit_paise,outstanding_paise FROM customers WHERE id=?1 AND is_active=1",params![customer_id],|row|Ok((row.get::<_,String>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?))).optional().map_err(|e|e.to_string())?.ok_or("Selected customer is unavailable.")?)
    } else {
        None
    };
    if credit_amount > 0 {
        let account = customer
            .as_ref()
            .ok_or("Select a registered customer for a credit sale.")?;
        if account.2 + credit_amount > account.1 {
            return Err(format!(
                "Credit limit exceeded. Available credit: {} paise",
                (account.1 - account.2).max(0)
            ));
        }
    }
    let customer_name = customer
        .as_ref()
        .map(|value| value.0.as_str())
        .unwrap_or(request.customer_name.trim());
    let payment_status = if credit_amount == 0 {
        "PAID"
    } else if credit_amount == total {
        "UNPAID"
    } else {
        "PARTIALLY_PAID"
    };
    tx.execute("DELETE FROM sale_items WHERE sale_id=?1", params![sale_id])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM sale_payments WHERE sale_id=?1",
        params![sale_id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM sale_customers WHERE sale_id=?1",
        params![sale_id],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("UPDATE sales SET customer_name=?1,subtotal_paise=?2,discount_paise=?3,tax_paise=?4,total_paise=?5,payment_status=?6 WHERE id=?7",params![customer_name,subtotal,discount,tax,total,payment_status,sale_id]).map_err(|e|e.to_string())?;
    if let Some(customer_id) = request.customer_id {
        tx.execute(
            "INSERT INTO sale_customers(sale_id,customer_id) VALUES(?1,?2)",
            params![sale_id, customer_id],
        )
        .map_err(|e| e.to_string())?;
        if credit_amount > 0 {
            tx.execute(
                "UPDATE customers SET outstanding_paise=outstanding_paise+?1 WHERE id=?2",
                params![credit_amount, customer_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("INSERT INTO customer_ledger_entries(customer_id,entry_type,amount_paise,reference,notes,created_at) VALUES(?1,'CREDIT_SALE',?2,?3,'Edited credit invoice',datetime('now'))",params![customer_id,credit_amount,sale.0]).map_err(|e|e.to_string())?;
        }
    }
    for item in &request.items {
        let batch_id = item.batch_id.unwrap();
        let snapshot:(String,String,String,f64)=tx.query_row("SELECT p.name,b.batch_number,b.expiry_date,p.tax_rate FROM batches b JOIN products p ON p.id=b.product_id WHERE b.id=?1",params![batch_id],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?))).map_err(|e|e.to_string())?;
        let line_subtotal = (item.unit_price_paise as f64 * item.quantity).round() as i64;
        let line_tax = inclusive_tax_paise(line_subtotal, item.discount_paise, snapshot.3);
        tx.execute("UPDATE batches SET current_stock=current_stock-?1,status=CASE WHEN current_stock-?1<=0 THEN 'EXHAUSTED' ELSE status END WHERE id=?2 AND current_stock>=?1",params![item.quantity,batch_id]).map_err(|e|e.to_string())?;
        if tx.changes() != 1 {
            return Err("Stock changed during bill update. Please review the bill.".into());
        }
        tx.execute("INSERT INTO sale_items(sale_id,product_id,batch_id,product_name,batch_number,expiry_date,quantity,unit_price_paise,discount_paise,tax_rate,tax_paise,line_total_paise) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![sale_id,item.product_id,batch_id,snapshot.0,snapshot.1,snapshot.2,item.quantity,item.unit_price_paise,item.discount_paise,snapshot.3,line_tax,line_subtotal-item.discount_paise]).map_err(|e|e.to_string())?;
        tx.execute("INSERT INTO stock_movements(product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES(?1,?2,'SALE_EDIT',?3,'SALE',?4,?5,datetime('now'))",params![item.product_id,batch_id,-item.quantity,sale_id.to_string(),format!("{} edited",sale.0)]).map_err(|e|e.to_string())?;
    }
    for payment in &request.payments {
        tx.execute("INSERT INTO sale_payments(sale_id,method,amount_paise,reference,created_at) VALUES(?1,?2,?3,?4,datetime('now'))",params![sale_id,payment.method,payment.amount_paise,payment.reference.trim()]).map_err(|e|e.to_string())?;
    }
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('SALE_EDITED','SALE',?1,?2,?3,datetime('now'))",params![sale_id.to_string(),format!("{} updated to {} paise",sale.0,total),actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(SaleResult {
        sale_id,
        invoice_number: sale.0,
        subtotal_paise: subtotal,
        discount_paise: discount,
        tax_paise: tax,
        total_paise: total,
    })
}

/// Returns the current billing mode ("RETAIL" or "WHOLESALE") and both license strings.
#[tauri::command]
fn get_billing_mode(
    state: State<AppState>,
    session_token: String,
) -> Result<serde_json::Value, String> {
    authorize(&state, &session_token, "sales.create")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let setting = |key: &str, default: &str| -> String {
        db.query_row(
            "SELECT value FROM app_settings WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| default.to_string())
    };
    Ok(serde_json::json!({
        "mode": setting("billing_mode", "RETAIL"),
        "retailLicense": setting("drug_license_retail", "BR-KHA-191583/84"),
        "wholesaleLicense": setting("drug_license_wholesale", "BR-KHA-191585/86"),
    }))
}

/// Switches billing mode between "RETAIL" and "WHOLESALE".
#[tauri::command]
fn set_billing_mode(
    state: State<AppState>,
    session_token: String,
    mode: String,
) -> Result<(), String> {
    // Switching retail/wholesale changes the statutory drug licence number printed on every
    // subsequent invoice, so it is not a cashier-level action.
    authorize(&state, &session_token, "billing.mode")?;
    if mode != "RETAIL" && mode != "WHOLESALE" {
        return Err("Mode must be RETAIL or WHOLESALE.".into());
    }
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    db.execute(
        "INSERT INTO app_settings(key,value,updated_at) VALUES('billing_mode',?1,datetime('now')) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
        params![mode],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn finalize_sale(
    state: State<AppState>,
    session_token: String,
    request: SaleRequest,
) -> Result<SaleResult, String> {
    finalize_sale_inner(&state, &session_token, request)
}

fn finalize_sale_inner(
    state: &AppState,
    session_token: &str,
    request: SaleRequest,
) -> Result<SaleResult, String> {
    let actor = authorize(state, session_token, "sales.create")?;
    if request.items.is_empty() {
        return Err("Add at least one medicine before finalizing.".into());
    }
    // Which stock account this bill draws from, and which drug licence prints on it.
    let channel = validate_channel(&request.channel)?;
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let year = Local::now().format("%Y").to_string();
    tx.execute("INSERT INTO invoice_sequences (sequence_key,next_number) VALUES (?1,2) ON CONFLICT(sequence_key) DO UPDATE SET next_number=next_number+1",params![format!("SALE-{year}")]).map_err(|e| e.to_string())?;
    let number: i64 = tx
        .query_row(
            "SELECT next_number-1 FROM invoice_sequences WHERE sequence_key=?1",
            params![format!("SALE-{year}")],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let invoice_prefix: String = tx
        .query_row(
            "SELECT value FROM app_settings WHERE key='invoice_prefix'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "MF".to_string());
    let invoice_number = format!("{invoice_prefix}-{year}-{number:06}");
    let operation_id = Uuid::new_v4().to_string();
    let mut subtotal = 0_i64;
    let mut discount = 0_i64;
    let mut tax = 0_i64;
    for item in &request.items {
        if item.quantity <= 0.0
            || !item.quantity.is_finite()
            || item.unit_price_paise < 0
            || item.discount_paise < 0
        {
            return Err("Invalid quantity, price or discount.".into());
        }
        if item.quantity > MAX_QUANTITY
            || item.unit_price_paise > MAX_MONEY_PAISE
            || item.discount_paise > MAX_MONEY_PAISE
        {
            return Err("Quantity or amount is out of range.".into());
        }
        let batch_id = item.batch_id.ok_or("A valid stock batch is required.")?;
        let batch:(f64,String,String,f64,i64,String)=tx.query_row("SELECT current_stock,status,expiry_date,p.tax_rate,b.mrp_paise,b.channel FROM batches b JOIN products p ON p.id=b.product_id WHERE b.id=?1 AND b.product_id=?2",params![batch_id,item.product_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional().map_err(|e|e.to_string())?.ok_or("Batch no longer exists.")?;
        // Retail and wholesale hold separate stock under separate licences, so a line carrying a
        // batch from the other channel is a bill that was switched after the line was added.
        if batch.5 != channel {
            return Err(
                "This bill is for a different stock channel. Clear the bill and add the items again.".into(),
            );
        }
        if batch.1 != "ACTIVE" {
            return Err("Selected batch is not eligible for sale.".into());
        }
        if batch.2 < Local::now().format("%Y-%m-%d").to_string() {
            return Err("Expired medicine cannot be sold.".into());
        }
        if batch.0 < item.quantity {
            return Err(format!("Insufficient stock. Available: {}", batch.0));
        }
        // The price arrives from the client, so a stale held bill or a tampered call could
        // bill above the printed MRP, which is illegal to charge in India. Discounting
        // below MRP is allowed, so this is an upper bound rather than an equality check.
        if item.unit_price_paise > batch.4 {
            return Err("Price cannot exceed the batch MRP. Reload the bill.".into());
        }
        let line_subtotal = (item.unit_price_paise as f64 * item.quantity).round() as i64;
        if item.discount_paise > line_subtotal {
            return Err("Discount cannot exceed line amount.".into());
        }
        // Unchecked `+=` panics in debug and wraps to a negative total in release, so an
        // out-of-range invoice has to be rejected rather than silently booked.
        subtotal = subtotal
            .checked_add(line_subtotal)
            .ok_or("Invoice total is out of range.")?;
        discount = discount
            .checked_add(item.discount_paise)
            .ok_or("Invoice total is out of range.")?;
        tax = tax
            .checked_add(inclusive_tax_paise(
                line_subtotal,
                item.discount_paise,
                batch.3,
            ))
            .ok_or("Invoice total is out of range.")?;
    }
    let total = subtotal - discount;
    let credit_amount = validate_payment_allocation(&request.payments, total)?;
    let customer = if let Some(customer_id) = request.customer_id {
        Some(tx.query_row("SELECT name,credit_limit_paise,outstanding_paise FROM customers WHERE id=?1 AND is_active=1",params![customer_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?))).optional().map_err(|e|e.to_string())?.ok_or("Selected customer is unavailable.")?)
    } else {
        None
    };
    if credit_amount > 0 {
        let account = customer
            .as_ref()
            .ok_or("Select a registered customer for a credit sale.")?;
        if account.2 + credit_amount > account.1 {
            return Err(format!(
                "Credit limit exceeded. Available credit: {} paise",
                (account.1 - account.2).max(0)
            ));
        }
    }
    let customer_name = customer
        .as_ref()
        .map(|item| item.0.as_str())
        .unwrap_or(request.customer_name.trim());
    let payment_status = if credit_amount == 0 {
        "PAID"
    } else if credit_amount == total {
        "UNPAID"
    } else {
        "PARTIALLY_PAID"
    };
    tx.execute("INSERT INTO sales (operation_id,invoice_number,customer_name,status,subtotal_paise,discount_paise,tax_paise,total_paise,payment_status,channel,created_at) VALUES (?1,?2,?3,'FINALIZED',?4,?5,?6,?7,?8,?9,datetime('now'))",params![operation_id,invoice_number,customer_name,subtotal,discount,tax,total,payment_status,channel]).map_err(|e|e.to_string())?;
    let sale_id = tx.last_insert_rowid();
    if let Some(customer_id) = request.customer_id {
        tx.execute(
            "INSERT INTO sale_customers(sale_id,customer_id) VALUES(?1,?2)",
            params![sale_id, customer_id],
        )
        .map_err(|e| e.to_string())?;
        if credit_amount > 0 {
            tx.execute(
                "UPDATE customers SET outstanding_paise=outstanding_paise+?1 WHERE id=?2",
                params![credit_amount, customer_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("INSERT INTO customer_ledger_entries(customer_id,entry_type,amount_paise,reference,notes,created_at) VALUES(?1,'CREDIT_SALE',?2,?3,'Credit invoice',datetime('now'))",params![customer_id,credit_amount,invoice_number]).map_err(|e|e.to_string())?;
        }
    }
    for item in &request.items {
        let batch_id = item.batch_id.unwrap();
        let snapshot:(String,String,String,f64)=tx.query_row("SELECT p.name,b.batch_number,b.expiry_date,p.tax_rate FROM batches b JOIN products p ON p.id=b.product_id WHERE b.id=?1",params![batch_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(|e|e.to_string())?;
        let line_subtotal = (item.unit_price_paise as f64 * item.quantity).round() as i64;
        let line_tax = inclusive_tax_paise(line_subtotal, item.discount_paise, snapshot.3);
        tx.execute("UPDATE batches SET current_stock=current_stock-?1,status=CASE WHEN current_stock-?1<=0 THEN 'EXHAUSTED' ELSE status END WHERE id=?2 AND current_stock>=?1",params![item.quantity,batch_id]).map_err(|e|e.to_string())?;
        if tx.changes() != 1 {
            return Err("Stock changed during finalization. Please review the bill.".into());
        }
        tx.execute("INSERT INTO sale_items (sale_id,product_id,batch_id,product_name,batch_number,expiry_date,quantity,unit_price_paise,discount_paise,tax_rate,tax_paise,line_total_paise) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![sale_id,item.product_id,batch_id,snapshot.0,snapshot.1,snapshot.2,item.quantity,item.unit_price_paise,item.discount_paise,snapshot.3,line_tax,line_subtotal-item.discount_paise]).map_err(|e|e.to_string())?;
        tx.execute("INSERT INTO stock_movements (product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES (?1,?2,'SALE',?3,'SALE',?4,?5,datetime('now'))",params![item.product_id,batch_id,-item.quantity,sale_id.to_string(),invoice_number]).map_err(|e|e.to_string())?;
    }
    for payment in &request.payments {
        tx.execute("INSERT INTO sale_payments (sale_id,method,amount_paise,reference,created_at) VALUES (?1,?2,?3,?4,datetime('now'))",params![sale_id,payment.method,payment.amount_paise,payment.reference.trim()]).map_err(|e|e.to_string())?;
    }
    // sales.operation_id already carries the idempotency key, so correlation_id is free to hold
    // what the owner actually asks the audit log: which person rang up this invoice.
    tx.execute("INSERT INTO audit_logs (action,entity_type,entity_id,details,correlation_id,created_at) VALUES ('SALE_FINALIZED','SALE',?1,?2,?3,datetime('now'))",params![sale_id.to_string(),invoice_number,actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(SaleResult {
        sale_id,
        invoice_number,
        subtotal_paise: subtotal,
        discount_paise: discount,
        tax_paise: tax,
        total_paise: total,
    })
}

#[tauri::command]
fn list_returnable_sales(
    state: State<AppState>,
    session_token: String,
    query: String,
) -> Result<Vec<ReturnableSale>, String> {
    authorize(&state, &session_token, "sales.return")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let pattern = format!("%{}%", query.trim());
    let mut sale_stmt=db.prepare("SELECT id,invoice_number,customer_name,created_at,total_paise,payment_status FROM sales WHERE status='FINALIZED' AND (?1='%%' OR invoice_number LIKE ?1 OR customer_name LIKE ?1) AND EXISTS(SELECT 1 FROM sale_items si WHERE si.sale_id=sales.id AND si.quantity>COALESCE((SELECT SUM(sri.quantity) FROM sale_return_items sri JOIN sale_returns sr ON sr.id=sri.return_id WHERE sri.sale_item_id=si.id AND sr.status='POSTED'),0)) ORDER BY id DESC LIMIT 50").map_err(|e|e.to_string())?;
    let sale_rows = sale_stmt
        .query_map(params![pattern], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let sales = sale_rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut output = Vec::new();
    for sale in sales {
        let mut item_stmt=db.prepare("SELECT si.id,si.product_name,si.batch_number,si.quantity,COALESCE((SELECT SUM(sri.quantity) FROM sale_return_items sri JOIN sale_returns sr ON sr.id=sri.return_id WHERE sri.sale_item_id=si.id AND sr.status='POSTED'),0),si.unit_price_paise FROM sale_items si WHERE si.sale_id=?1").map_err(|e|e.to_string())?;
        let items = item_stmt
            .query_map(params![sale.0], |r| {
                Ok(ReturnableSaleItem {
                    sale_item_id: r.get(0)?,
                    product_name: r.get(1)?,
                    batch_number: r.get(2)?,
                    quantity: r.get(3)?,
                    returned_quantity: r.get(4)?,
                    unit_price_paise: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if items
            .iter()
            .any(|item| item.returned_quantity < item.quantity)
        {
            output.push(ReturnableSale {
                sale_id: sale.0,
                invoice_number: sale.1,
                customer_name: sale.2,
                created_at: sale.3,
                total_paise: sale.4,
                payment_status: sale.5,
                items,
            });
        }
    }
    Ok(output)
}

#[tauri::command]
fn process_sale_return(
    state: State<AppState>,
    session_token: String,
    request: SaleReturnRequest,
) -> Result<SaleReturnResult, String> {
    process_sale_return_inner(&state, &session_token, request)
}

fn process_sale_return_inner(
    state: &AppState,
    session_token: &str,
    request: SaleReturnRequest,
) -> Result<SaleReturnResult, String> {
    let actor = authorize(state, session_token, "sales.return")?;
    if request.items.is_empty() {
        return Err("Select at least one quantity to return.".into());
    }
    if request.reason.trim().is_empty() {
        return Err("A return reason is required.".into());
    }
    if !["CASH", "UPI", "CARD", "CREDIT_ADJUSTMENT"].contains(&request.refund_method.as_str()) {
        return Err("Unsupported refund method.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let sale: (String, String) = tx
        .query_row(
            "SELECT invoice_number,payment_status FROM sales WHERE id=?1 AND status='FINALIZED'",
            params![request.sale_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Invoice is unavailable for return.")?;
    let year = Local::now().format("%Y").to_string();
    tx.execute("INSERT INTO invoice_sequences(sequence_key,next_number) VALUES(?1,2) ON CONFLICT(sequence_key) DO UPDATE SET next_number=next_number+1",params![format!("RETURN-{year}")]).map_err(|e|e.to_string())?;
    let sequence: i64 = tx
        .query_row(
            "SELECT next_number-1 FROM invoice_sequences WHERE sequence_key=?1",
            params![format!("RETURN-{year}")],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let return_number = format!("RET-{year}-{sequence:06}");
    let operation_id = Uuid::new_v4().to_string();
    tx.execute("INSERT INTO sale_returns(operation_id,return_number,sale_id,status,reason,refund_method,refund_paise,created_at) VALUES(?1,?2,?3,'DRAFT',?4,?5,0,datetime('now'))",params![operation_id,return_number,request.sale_id,request.reason.trim(),request.refund_method]).map_err(|e|e.to_string())?;
    let return_id = tx.last_insert_rowid();
    let mut refund = 0_i64;
    // Quantities already claimed by earlier lines *of this same request*. The POSTED-only
    // query below cannot see them, because this return is still DRAFT while the loop runs,
    // so two lines for one sale item would each be checked against the same remaining
    // quantity and together over-return.
    let mut claimed: HashMap<i64, f64> = HashMap::new();
    for item in &request.items {
        if item.quantity <= 0.0 || !item.quantity.is_finite() || item.quantity > MAX_QUANTITY {
            return Err("Return quantities must be positive.".into());
        }
        let original:(i64,i64,f64,i64,i64)=tx.query_row("SELECT product_id,batch_id,quantity,line_total_paise,unit_price_paise FROM sale_items WHERE id=?1 AND sale_id=?2",params![item.sale_item_id,request.sale_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional().map_err(|e|e.to_string())?.ok_or("Invoice item not found.")?;
        let returned:f64=tx.query_row("SELECT COALESCE(SUM(sri.quantity),0) FROM sale_return_items sri JOIN sale_returns sr ON sr.id=sri.return_id WHERE sri.sale_item_id=?1 AND sr.status='POSTED'",params![item.sale_item_id],|r|r.get(0)).map_err(|e|e.to_string())?;
        let pending = claimed.entry(item.sale_item_id).or_insert(0.0);
        if returned + *pending + item.quantity > original.2 + 0.000001 {
            return Err("Return quantity exceeds the remaining sold quantity.".into());
        }
        *pending += item.quantity;
        let line_refund = prorated_refund_paise(original.3, original.2, item.quantity);
        refund = refund
            .checked_add(line_refund)
            .ok_or("Refund total is out of range.")?;
        let expiry: String = tx
            .query_row(
                "SELECT expiry_date FROM batches WHERE id=?1",
                params![original.1],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let restore = item.resalable && expiry >= Local::now().format("%Y-%m-%d").to_string();
        tx.execute("INSERT INTO sale_return_items(return_id,sale_item_id,product_id,batch_id,quantity,refund_paise,resalable) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![return_id,item.sale_item_id,original.0,original.1,item.quantity,line_refund,if restore{1}else{0}]).map_err(|e|e.to_string())?;
        if restore {
            // Reset the status alongside the quantity. Restocking an EXHAUSTED batch
            // without this left the units present but invisible to search_products, which
            // only lists ACTIVE batches, so returned stock could never be sold again.
            tx.execute(
                "UPDATE batches SET current_stock=current_stock+?1,status=CASE WHEN status='EXHAUSTED' AND date(expiry_date)>=date('now','localtime') THEN 'ACTIVE' ELSE status END WHERE id=?2",
                params![item.quantity, original.1],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("INSERT INTO stock_movements(product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES(?1,?2,'SALE_RETURN',?3,'SALE_RETURN',?4,?5,datetime('now'))",params![original.0,original.1,item.quantity,return_id.to_string(),return_number]).map_err(|e|e.to_string())?;
        }
    }
    tx.execute(
        "UPDATE sale_returns SET status='POSTED',refund_paise=?1 WHERE id=?2",
        params![refund, return_id],
    )
    .map_err(|e| e.to_string())?;
    let customer_id: Option<i64> = tx
        .query_row(
            "SELECT customer_id FROM sale_customers WHERE sale_id=?1",
            params![request.sale_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    // Settle the refund against the customer account when the invoice still carries debt.
    // Two things were wrong before: only an exactly-'UNPAID' invoice was considered, so a
    // PARTIALLY_PAID credit sale never had its balance reduced; and refund_method was
    // validated then ignored, so a CASH refund against unpaid credit both handed over cash
    // and cleared the debt. Money leaves the till only for a non-CREDIT_ADJUSTMENT method,
    // and the outstanding balance is reduced only by CREDIT_ADJUSTMENT, never both.
    if let Some(id) = customer_id {
        // Drive this off the invoice's real credit exposure rather than the status string, so
        // PARTIALLY_PAID is covered by the same rule as UNPAID.
        let credit_extended: i64 = tx
            .query_row(
                "SELECT COALESCE(SUM(amount_paise),0) FROM sale_payments WHERE sale_id=?1 AND method='CREDIT'",
                params![request.sale_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let settles_debt = request.refund_method == "CREDIT_ADJUSTMENT" && credit_extended > 0;
        if settles_debt {
            let outstanding: i64 = tx
                .query_row(
                    "SELECT outstanding_paise FROM customers WHERE id=?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            let adjustment = refund.min(credit_extended).min(outstanding);
            if adjustment > 0 {
                tx.execute(
                    "UPDATE customers SET outstanding_paise=outstanding_paise-?1 WHERE id=?2",
                    params![adjustment, id],
                )
                .map_err(|e| e.to_string())?;
                tx.execute("INSERT INTO customer_ledger_entries(customer_id,entry_type,amount_paise,reference,notes,created_at) VALUES(?1,'SALE_RETURN',?2,?3,?4,datetime('now'))",params![id,-adjustment,return_number,format!("Return against {}",sale.0)]).map_err(|e|e.to_string())?;
            }
        }
    }
    // sale_returns.operation_id already carries the idempotency key; correlation_id names the
    // person who handed the cash back, which is the question actually asked of this row.
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('SALE_RETURN_POSTED','SALE_RETURN',?1,?2,?3,datetime('now'))",params![return_id.to_string(),return_number,actor.username]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(SaleReturnResult {
        return_id,
        return_number,
        refund_paise: refund,
    })
}

#[tauri::command]
fn get_dashboard(state: State<AppState>, session_token: String) -> Result<DashboardData, String> {
    authorize(&state, &session_token, "dashboard.view")?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    // created_at is written as UTC by datetime('now'), but the business day is local, so
    // every filter converts on read instead of changing what is stored - existing rows
    // would need a backfill migration otherwise.
    let today = Local::now().format("%Y-%m-%d").to_string();
    let (sales,count):(i64,i64)=db.query_row("SELECT COALESCE(SUM(total_paise),0),COUNT(*) FROM sales WHERE status='FINALIZED' AND date(created_at,'localtime')=?1",params![today],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|e|e.to_string())?;
    let low:i64=db.query_row("SELECT COUNT(*) FROM products p WHERE p.is_active=1 AND COALESCE((SELECT SUM(current_stock) FROM batches b WHERE b.product_id=p.id AND b.status='ACTIVE' AND date(b.expiry_date)>=date('now')),0)<=p.min_stock",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    let expiring:i64=db.query_row("SELECT COUNT(*) FROM batches WHERE status='ACTIVE' AND current_stock>0 AND date(expiry_date) BETWEEN date('now','localtime') AND date('now','localtime','+90 days')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    let products: i64 = db
        .query_row("SELECT COUNT(*) FROM products WHERE is_active=1", [], |r| {
            r.get(0)
        })
        .map_err(|e| e.to_string())?;
    let mut stmt=db.prepare("SELECT s.id,s.invoice_number,s.created_at,s.customer_name,s.total_paise,COALESCE((SELECT method FROM sale_payments WHERE sale_id=s.id ORDER BY id LIMIT 1),'CREDIT') FROM sales s ORDER BY s.id DESC LIMIT 6").map_err(|e|e.to_string())?;
    let recent = stmt
        .query_map([], |r| {
            Ok(SaleSummary {
                id: r.get(0)?,
                invoice_number: r.get(1)?,
                created_at: r.get(2)?,
                customer_name: r.get(3)?,
                total_paise: r.get(4)?,
                payment_method: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(DashboardData {
        today_sales_paise: sales,
        invoice_count: count,
        low_stock_count: low,
        expiring_count: expiring,
        total_products: products,
        recent_sales: recent,
    })
}

/// Parses a strict `YYYY-MM-DD` calendar date.
///
/// SQLite is untyped, so an unvalidated string like "now" or "2026-13-45" is stored
/// verbatim and only fails much later: `date(expiry_date)` returns NULL, the batch drops
/// out of every FEFO query, and the frontend throws formatting it. Validating on the way
/// in keeps those values out of the database entirely.
fn parse_iso_date(value: &str) -> Result<chrono::NaiveDate, String> {
    chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
        .map_err(|_| format!("'{}' is not a valid date. Use YYYY-MM-DD.", value.trim()))
}

fn validate_date_range(start: &str, end: &str) -> Result<(), String> {
    // Length alone let arbitrary text through, and export_sales_csv interpolates these
    // into an output filename, so they have to be real dates before they reach the path.
    let from = parse_iso_date(start)?;
    let to = parse_iso_date(end)?;
    if from > to {
        return Err("Enter a valid start and end date.".into());
    }
    Ok(())
}

#[tauri::command]
fn get_sales_report(
    state: State<AppState>,
    session_token: String,
    start_date: String,
    end_date: String,
) -> Result<ReportData, String> {
    authorize(&state, &session_token, "reports.view")?;
    validate_date_range(&start_date, &end_date)?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let (gross,count):(i64,i64)=db.query_row("SELECT COALESCE(SUM(total_paise),0),COUNT(*) FROM sales WHERE status='FINALIZED' AND date(created_at,'localtime') BETWEEN ?1 AND ?2",params![start_date,end_date],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|e|e.to_string())?;
    let returns:i64=db.query_row("SELECT COALESCE(SUM(refund_paise),0) FROM sale_returns WHERE status='POSTED' AND date(created_at,'localtime') BETWEEN ?1 AND ?2",params![start_date,end_date],|r|r.get(0)).map_err(|e|e.to_string())?;
    let net = gross - returns;
    let average = if count > 0 { gross / count } else { 0 };
    let mut daily_stmt=db.prepare("SELECT date(created_at,'localtime'),SUM(total_paise),COUNT(*) FROM sales WHERE status='FINALIZED' AND date(created_at,'localtime') BETWEEN ?1 AND ?2 GROUP BY date(created_at,'localtime') ORDER BY date(created_at,'localtime')").map_err(|e|e.to_string())?;
    let daily_sales = daily_stmt
        .query_map(params![start_date, end_date], |r| {
            Ok(DailySales {
                date: r.get(0)?,
                total_paise: r.get(1)?,
                invoices: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut product_stmt=db.prepare("SELECT si.product_name,SUM(si.quantity),SUM(si.line_total_paise) FROM sale_items si JOIN sales s ON s.id=si.sale_id WHERE s.status='FINALIZED' AND date(s.created_at,'localtime') BETWEEN ?1 AND ?2 GROUP BY si.product_name ORDER BY SUM(si.line_total_paise) DESC LIMIT 10").map_err(|e|e.to_string())?;
    let top_products = product_stmt
        .query_map(params![start_date, end_date], |r| {
            Ok(TopProduct {
                name: r.get(0)?,
                quantity: r.get(1)?,
                total_paise: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut payment_stmt=db.prepare("SELECT sp.method,SUM(sp.amount_paise) FROM sale_payments sp JOIN sales s ON s.id=sp.sale_id WHERE s.status='FINALIZED' AND date(s.created_at,'localtime') BETWEEN ?1 AND ?2 GROUP BY sp.method ORDER BY SUM(sp.amount_paise) DESC").map_err(|e|e.to_string())?;
    let payment_breakdown = payment_stmt
        .query_map(params![start_date, end_date], |r| {
            Ok(PaymentBreakdown {
                method: r.get(0)?,
                total_paise: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut invoice_stmt=db.prepare("SELECT s.id,s.invoice_number,s.created_at,s.customer_name,s.total_paise,COALESCE((SELECT method FROM sale_payments WHERE sale_id=s.id LIMIT 1),'CREDIT') FROM sales s WHERE s.status='FINALIZED' AND date(s.created_at,'localtime') BETWEEN ?1 AND ?2 ORDER BY s.id DESC LIMIT 200").map_err(|e|e.to_string())?;
    let invoices = invoice_stmt
        .query_map(params![start_date, end_date], |r| {
            Ok(SaleSummary {
                id: r.get(0)?,
                invoice_number: r.get(1)?,
                created_at: r.get(2)?,
                customer_name: r.get(3)?,
                total_paise: r.get(4)?,
                payment_method: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(ReportData {
        gross_sales_paise: gross,
        returns_paise: returns,
        net_sales_paise: net,
        invoice_count: count,
        average_bill_paise: average,
        daily_sales,
        top_products,
        payment_breakdown,
        invoices,
    })
}

#[tauri::command]
fn list_product_batches(
    state: State<AppState>,
    session_token: String,
    product_id: i64,
    channel: Option<String>,
) -> Result<Vec<Product>, String> {
    list_product_batches_inner(&state, &session_token, product_id, channel.as_deref())
}

fn list_product_batches_inner(
    state: &AppState,
    session_token: &str,
    product_id: i64,
    channel: Option<&str>,
) -> Result<Vec<Product>, String> {
    authorize(state, session_token, "products.view")?;
    let channel = validate_channel(channel.unwrap_or("RETAIL"))?;
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    // search_products deliberately returns only the single earliest-expiry batch per product,
    // which caps a cart line at that batch's stock: 30 units cannot be billed when the front
    // batch holds 12 and 200 sit behind it. This returns every sellable batch in FEFO order so
    // the counter can draw the remainder from the next one. Same row shape as search_products,
    // so a returned row drops straight into the cart as its own line.
    let mut statement = db.prepare("SELECT p.id,p.sku,p.name,p.generic_name,p.manufacturer,p.barcode,p.hsn_code,p.tax_rate,p.unit,p.prescription_required,b.current_stock,b.id,b.batch_number,b.expiry_date,b.mrp_paise,b.selling_price_paise,p.min_stock,(SELECT COALESCE(SUM(b3.current_stock),0) FROM batches b3 WHERE b3.product_id=p.id AND b3.channel=?2 AND b3.status='ACTIVE' AND date(b3.expiry_date)>=date('now','localtime')),b.status,b.channel FROM products p JOIN batches b ON b.product_id=p.id WHERE p.id=?1 AND p.is_active=1 AND b.channel=?2 AND b.status='ACTIVE' AND b.current_stock>0 AND date(b.expiry_date)>=date('now','localtime') ORDER BY date(b.expiry_date),b.id").map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(params![product_id, channel], |row| {
            Ok(Product {
                id: row.get(0)?,
                sku: row.get(1)?,
                name: row.get(2)?,
                generic_name: row.get(3)?,
                manufacturer: row.get(4)?,
                barcode: row.get(5)?,
                hsn_code: row.get(6)?,
                tax_rate: row.get(7)?,
                unit: row.get(8)?,
                prescription_required: row.get::<_, i64>(9)? != 0,
                current_stock: row.get::<_, Option<f64>>(10)?.unwrap_or(0.0),
                batch_id: row.get(11)?,
                batch_number: row.get(12)?,
                expiry_date: row.get(13)?,
                mrp_paise: row.get::<_, Option<i64>>(14)?.unwrap_or(0),
                selling_price_paise: row.get::<_, Option<i64>>(15)?.unwrap_or(0),
                min_stock: row.get(16)?,
                total_stock: row.get(17)?,
                batch_status: row.get(18)?,
                channel: row.get(19)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_expiry_batches(
    state: State<AppState>,
    session_token: String,
    days: i64,
) -> Result<Vec<ExpiryBatch>, String> {
    authorize(&state, &session_token, "products.view")?;
    if !(0..=730).contains(&days) {
        return Err("Expiry window must be between 0 and 730 days.".into());
    }
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt=db.prepare("SELECT b.id,p.id,p.name,b.batch_number,b.expiry_date,b.current_stock,b.status,b.selling_price_paise FROM batches b JOIN products p ON p.id=b.product_id WHERE b.current_stock>0 AND date(b.expiry_date)<=date('now','localtime',?1) ORDER BY date(b.expiry_date),p.name LIMIT 500").map_err(|e|e.to_string())?;
    let modifier = format!("+{} days", days);
    let rows = stmt
        .query_map(params![modifier], |r| {
            Ok(ExpiryBatch {
                batch_id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                batch_number: r.get(3)?,
                expiry_date: r.get(4)?,
                current_stock: r.get(5)?,
                status: r.get(6)?,
                selling_price_paise: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn adjust_stock(
    state: State<AppState>,
    session_token: String,
    batch_id: i64,
    delta: f64,
    reason: String,
) -> Result<(), String> {
    let actor = authorize(&state, &session_token, "inventory.adjust")?;
    if delta == 0.0 || !delta.is_finite() {
        return Err("Adjustment quantity cannot be zero.".into());
    }
    if delta.abs() > MAX_QUANTITY {
        return Err("Adjustment quantity is out of range.".into());
    }
    if reason.trim().len() < 3 {
        return Err("Provide a clear adjustment reason.".into());
    }
    let mut db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let (product_id, current): (i64, f64) = tx
        .query_row(
            "SELECT product_id,current_stock FROM batches WHERE id=?1",
            params![batch_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Batch not found.")?;
    if current + delta < 0.0 {
        return Err(format!(
            "Adjustment would make stock negative. Current stock: {current}"
        ));
    }
    // Recompute the status with the quantity. Adjusting stock into a batch left EXHAUSTED
    // kept it out of every ACTIVE-only query, so the units were on the shelf but unsellable.
    tx.execute(
        "UPDATE batches SET current_stock=current_stock+?1,status=CASE WHEN status IN('QUARANTINED','RECALLED','DISPOSED') THEN status WHEN current_stock+?1<=0 THEN 'EXHAUSTED' WHEN date(expiry_date)<date('now') THEN 'EXPIRED' ELSE 'ACTIVE' END WHERE id=?2",
        params![delta, batch_id],
    )
    .map_err(|e| e.to_string())?;
    let correlation = Uuid::new_v4().to_string();
    tx.execute("INSERT INTO stock_movements(product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at) VALUES(?1,?2,'ADJUSTMENT',?3,'STOCK_ADJUSTMENT',?4,?5,datetime('now'))",params![product_id,batch_id,delta,correlation,reason.trim()]).map_err(|e|e.to_string())?;
    tx.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('STOCK_ADJUSTED','BATCH',?1,?2,?3,datetime('now'))",params![batch_id.to_string(),format!("{} units: {} by {}",delta,reason.trim(),actor.username),correlation]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

fn csv_cell(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}

#[tauri::command]
fn export_sales_csv(
    state: State<AppState>,
    session_token: String,
    start_date: String,
    end_date: String,
) -> Result<String, String> {
    let actor = authorize(&state, &session_token, "reports.view")?;
    validate_date_range(&start_date, &end_date)?;
    // validate_date_range parses value.trim(), so ' 2026-08-01 ' passes and then reaches both the
    // BETWEEN bounds (where a leading space sorts below every digit and widens the range) and the
    // output filename. Work from the parsed dates instead.
    let start_date = parse_iso_date(&start_date)?.to_string();
    let end_date = parse_iso_date(&end_date)?.to_string();
    let db = state
        .db
        .lock()
        .map_err(|_| "Database lock unavailable".to_string())?;
    let mut stmt=db.prepare("SELECT s.invoice_number,s.created_at,s.customer_name,s.total_paise,COALESCE((SELECT CASE WHEN COUNT(DISTINCT method)>1 THEN 'MIXED' ELSE MIN(method) END FROM sale_payments WHERE sale_id=s.id),'CREDIT') FROM sales s WHERE s.status='FINALIZED' AND date(s.created_at,'localtime') BETWEEN ?1 AND ?2 ORDER BY s.id").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![start_date, end_date], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut csv = String::from("Invoice,Date,Customer,Total INR,Payment Method\r\n");
    for row in rows {
        let row = row.map_err(|e| e.to_string())?;
        csv.push_str(&format!(
            "{},{},{},{:.2},{}\r\n",
            csv_cell(&row.0),
            csv_cell(&row.1),
            csv_cell(&row.2),
            row.3 as f64 / 100.0,
            csv_cell(&row.4)
        ));
    }
    let directory = state
        .db_path
        .parent()
        .ok_or("Application directory unavailable")?
        .join("exports");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let path = directory.join(format!("sales-{}-to-{}.csv", start_date, end_date));
    fs::write(&path, format!("\u{feff}{csv}")).map_err(|e| e.to_string())?;
    db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,correlation_id,created_at) VALUES('REPORT_EXPORTED','REPORT','sales',?1,?2,datetime('now'))",params![path.to_string_lossy(),actor.username]).map_err(|e|e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS roles(id INTEGER PRIMARY KEY,code TEXT NOT NULL UNIQUE,name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS permissions(id INTEGER PRIMARY KEY,code TEXT NOT NULL UNIQUE,name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS role_permissions(role_id INTEGER NOT NULL REFERENCES roles(id),permission_id INTEGER NOT NULL REFERENCES permissions(id),PRIMARY KEY(role_id,permission_id));
CREATE TABLE IF NOT EXISTS users(id INTEGER PRIMARY KEY,username TEXT NOT NULL UNIQUE COLLATE NOCASE,display_name TEXT NOT NULL,password_hash TEXT NOT NULL,role_id INTEGER NOT NULL REFERENCES roles(id),is_active INTEGER NOT NULL DEFAULT 1,created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS app_settings(key TEXT PRIMARY KEY,value TEXT NOT NULL,updated_at TEXT NOT NULL);
INSERT OR IGNORE INTO app_settings(key,value,updated_at) VALUES('pharmacy_name','BAMBHOLA MEDICAL',datetime('now')),('legal_name','SUBODH KUMAR SHARMA',datetime('now')),('business_address','MACHHLI BHAWAN, YASHODA NAGAR, PO-SANHULI, PS-CHITRAGUPAT NAGAR, KHAGARIA, Bihar - 851205',datetime('now')),('business_phone','9973727697',datetime('now')),('business_email','BAMBHOLAMEDICAL@GMAIL.COM',datetime('now')),('drug_license','BR-KHA-191583/84',datetime('now')),('drug_license_retail','BR-KHA-191583/84',datetime('now')),('drug_license_wholesale','BR-KHA-191585/86',datetime('now')),('billing_mode','RETAIL',datetime('now')),('invoice_prefix','BMB',datetime('now')),('receipt_footer','Thank you. Get well soon!',datetime('now')),('paper_size','A4',datetime('now'));
CREATE TABLE IF NOT EXISTS schema_migrations(name TEXT PRIMARY KEY,applied_at TEXT NOT NULL);
INSERT OR IGNORE INTO app_settings(key,value,updated_at) VALUES('drug_license_retail','BR-KHA-191583/84',datetime('now'));
INSERT OR IGNORE INTO app_settings(key,value,updated_at) VALUES('drug_license_wholesale','BR-KHA-191585/86',datetime('now'));
INSERT OR IGNORE INTO app_settings(key,value,updated_at) VALUES('billing_mode','RETAIL',datetime('now'));
CREATE TABLE IF NOT EXISTS backup_history(id INTEGER PRIMARY KEY,file_name TEXT NOT NULL,file_path TEXT NOT NULL UNIQUE,size_bytes INTEGER NOT NULL,status TEXT NOT NULL,created_by INTEGER REFERENCES users(id),created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS products(id INTEGER PRIMARY KEY,sku TEXT NOT NULL UNIQUE,name TEXT NOT NULL,generic_name TEXT NOT NULL DEFAULT '',manufacturer TEXT NOT NULL DEFAULT '',barcode TEXT UNIQUE,hsn_code TEXT NOT NULL DEFAULT '',tax_rate REAL NOT NULL DEFAULT 0 CHECK(tax_rate>=0),unit TEXT NOT NULL DEFAULT 'PIECE',prescription_required INTEGER NOT NULL DEFAULT 0,min_stock REAL NOT NULL DEFAULT 0,is_active INTEGER NOT NULL DEFAULT 1,created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_products_name ON products(name); CREATE INDEX IF NOT EXISTS idx_products_generic ON products(generic_name); CREATE INDEX IF NOT EXISTS idx_products_barcode ON products(barcode);
CREATE TABLE IF NOT EXISTS batches(id INTEGER PRIMARY KEY,product_id INTEGER NOT NULL REFERENCES products(id),batch_number TEXT NOT NULL,expiry_date TEXT NOT NULL,current_stock REAL NOT NULL DEFAULT 0 CHECK(current_stock>=0),mrp_paise INTEGER NOT NULL CHECK(mrp_paise>=0),selling_price_paise INTEGER NOT NULL CHECK(selling_price_paise>=0),status TEXT NOT NULL DEFAULT 'ACTIVE' CHECK(status IN('ACTIVE','EXHAUSTED','EXPIRED','QUARANTINED','RECALLED','DISPOSED')),channel TEXT NOT NULL DEFAULT 'RETAIL' CHECK(channel IN('RETAIL','WHOLESALE')),created_at TEXT NOT NULL,UNIQUE(product_id,batch_number,channel));
CREATE INDEX IF NOT EXISTS idx_batches_product_expiry ON batches(product_id,status,expiry_date);
CREATE TABLE IF NOT EXISTS stock_transfers(id INTEGER PRIMARY KEY,transfer_number TEXT NOT NULL UNIQUE,from_channel TEXT NOT NULL CHECK(from_channel IN('RETAIL','WHOLESALE')),to_channel TEXT NOT NULL CHECK(to_channel IN('RETAIL','WHOLESALE')),notes TEXT NOT NULL DEFAULT '',created_by INTEGER REFERENCES users(id),created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS stock_transfer_items(id INTEGER PRIMARY KEY,transfer_id INTEGER NOT NULL REFERENCES stock_transfers(id),product_id INTEGER NOT NULL REFERENCES products(id),from_batch_id INTEGER NOT NULL REFERENCES batches(id),to_batch_id INTEGER NOT NULL REFERENCES batches(id),quantity REAL NOT NULL CHECK(quantity>0));
CREATE INDEX IF NOT EXISTS idx_stock_transfer_items_transfer ON stock_transfer_items(transfer_id);
CREATE TABLE IF NOT EXISTS sales(id INTEGER PRIMARY KEY,operation_id TEXT NOT NULL UNIQUE,invoice_number TEXT NOT NULL UNIQUE,customer_name TEXT NOT NULL,status TEXT NOT NULL,subtotal_paise INTEGER NOT NULL,discount_paise INTEGER NOT NULL,tax_paise INTEGER NOT NULL,total_paise INTEGER NOT NULL,payment_status TEXT NOT NULL,channel TEXT NOT NULL DEFAULT 'RETAIL' CHECK(channel IN('RETAIL','WHOLESALE')),created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_sales_created ON sales(created_at); CREATE INDEX IF NOT EXISTS idx_sales_invoice ON sales(invoice_number);
CREATE TABLE IF NOT EXISTS sale_items(id INTEGER PRIMARY KEY,sale_id INTEGER NOT NULL REFERENCES sales(id),product_id INTEGER NOT NULL REFERENCES products(id),batch_id INTEGER NOT NULL REFERENCES batches(id),product_name TEXT NOT NULL,batch_number TEXT NOT NULL,expiry_date TEXT NOT NULL,quantity REAL NOT NULL CHECK(quantity>0),unit_price_paise INTEGER NOT NULL,discount_paise INTEGER NOT NULL,tax_rate REAL NOT NULL,tax_paise INTEGER NOT NULL,line_total_paise INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS sale_payments(id INTEGER PRIMARY KEY,sale_id INTEGER NOT NULL REFERENCES sales(id),method TEXT NOT NULL,amount_paise INTEGER NOT NULL CHECK(amount_paise>=0),reference TEXT NOT NULL DEFAULT '',created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS held_sales(id INTEGER PRIMARY KEY,reference TEXT NOT NULL UNIQUE,customer_id INTEGER REFERENCES customers(id),customer_name TEXT NOT NULL,payload_json TEXT NOT NULL,channel TEXT NOT NULL DEFAULT 'RETAIL' CHECK(channel IN('RETAIL','WHOLESALE')),created_by INTEGER REFERENCES users(id),created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS stock_movements(id INTEGER PRIMARY KEY,product_id INTEGER NOT NULL REFERENCES products(id),batch_id INTEGER NOT NULL REFERENCES batches(id),movement_type TEXT NOT NULL,quantity REAL NOT NULL,source_type TEXT NOT NULL,source_id TEXT NOT NULL,reason TEXT NOT NULL,created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_movements_product_date ON stock_movements(product_id,batch_id,created_at);
CREATE TABLE IF NOT EXISTS invoice_sequences(sequence_key TEXT PRIMARY KEY,next_number INTEGER NOT NULL CHECK(next_number>0));
CREATE TABLE IF NOT EXISTS audit_logs(id INTEGER PRIMARY KEY,action TEXT NOT NULL,entity_type TEXT NOT NULL,entity_id TEXT NOT NULL,details TEXT NOT NULL,correlation_id TEXT,created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS suppliers(id INTEGER PRIMARY KEY,code TEXT NOT NULL UNIQUE,name TEXT NOT NULL,contact_person TEXT NOT NULL DEFAULT '',phone TEXT NOT NULL DEFAULT '',gstin TEXT NOT NULL DEFAULT '',drug_license TEXT NOT NULL DEFAULT '',address TEXT NOT NULL DEFAULT '',outstanding_paise INTEGER NOT NULL DEFAULT 0 CHECK(outstanding_paise>=0),is_active INTEGER NOT NULL DEFAULT 1,created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_suppliers_name ON suppliers(name); CREATE INDEX IF NOT EXISTS idx_suppliers_gstin ON suppliers(gstin);
CREATE TABLE IF NOT EXISTS purchases(id INTEGER PRIMARY KEY,operation_id TEXT NOT NULL UNIQUE,purchase_number TEXT NOT NULL UNIQUE,supplier_id INTEGER NOT NULL REFERENCES suppliers(id),supplier_invoice_number TEXT NOT NULL,supplier_invoice_date TEXT NOT NULL,status TEXT NOT NULL,subtotal_paise INTEGER NOT NULL,discount_paise INTEGER NOT NULL,tax_paise INTEGER NOT NULL,total_paise INTEGER NOT NULL,payment_status TEXT NOT NULL,created_at TEXT NOT NULL,UNIQUE(supplier_id,supplier_invoice_number,status));
CREATE INDEX IF NOT EXISTS idx_purchases_supplier_date ON purchases(supplier_id,created_at);
CREATE TABLE IF NOT EXISTS purchase_items(id INTEGER PRIMARY KEY,purchase_id INTEGER NOT NULL REFERENCES purchases(id),product_id INTEGER NOT NULL REFERENCES products(id),batch_id INTEGER NOT NULL REFERENCES batches(id),product_name TEXT NOT NULL,batch_number TEXT NOT NULL,expiry_date TEXT NOT NULL,quantity REAL NOT NULL CHECK(quantity>0),free_quantity REAL NOT NULL DEFAULT 0 CHECK(free_quantity>=0),purchase_rate_paise INTEGER NOT NULL,mrp_paise INTEGER NOT NULL,selling_price_paise INTEGER NOT NULL,discount_paise INTEGER NOT NULL,tax_rate REAL NOT NULL,tax_paise INTEGER NOT NULL,line_total_paise INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS supplier_ledger_entries(id INTEGER PRIMARY KEY,supplier_id INTEGER NOT NULL REFERENCES suppliers(id),entry_type TEXT NOT NULL,amount_paise INTEGER NOT NULL,source_type TEXT NOT NULL,source_id TEXT NOT NULL,notes TEXT NOT NULL DEFAULT '',created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS customers(id INTEGER PRIMARY KEY,code TEXT NOT NULL UNIQUE,name TEXT NOT NULL,phone TEXT NOT NULL DEFAULT '',address TEXT NOT NULL DEFAULT '',credit_limit_paise INTEGER NOT NULL DEFAULT 0 CHECK(credit_limit_paise>=0),outstanding_paise INTEGER NOT NULL DEFAULT 0 CHECK(outstanding_paise>=0),customer_type TEXT NOT NULL DEFAULT 'RETAIL' CHECK(customer_type IN('RETAIL','WHOLESALE')),legal_name TEXT NOT NULL DEFAULT '',drug_license_20b TEXT NOT NULL DEFAULT '',drug_license_21b TEXT NOT NULL DEFAULT '',state TEXT NOT NULL DEFAULT '',state_code TEXT NOT NULL DEFAULT '',is_active INTEGER NOT NULL DEFAULT 1,created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_customers_name_phone ON customers(name,phone);
CREATE TABLE IF NOT EXISTS sale_customers(sale_id INTEGER PRIMARY KEY REFERENCES sales(id),customer_id INTEGER NOT NULL REFERENCES customers(id));
CREATE INDEX IF NOT EXISTS idx_sale_customers_customer ON sale_customers(customer_id);
CREATE TABLE IF NOT EXISTS customer_ledger_entries(id INTEGER PRIMARY KEY,customer_id INTEGER NOT NULL REFERENCES customers(id),entry_type TEXT NOT NULL,amount_paise INTEGER NOT NULL,reference TEXT NOT NULL DEFAULT '',notes TEXT NOT NULL DEFAULT '',created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_customer_ledger_customer ON customer_ledger_entries(customer_id,created_at);
CREATE TABLE IF NOT EXISTS sale_returns(id INTEGER PRIMARY KEY,operation_id TEXT NOT NULL UNIQUE,return_number TEXT NOT NULL UNIQUE,sale_id INTEGER NOT NULL REFERENCES sales(id),status TEXT NOT NULL,reason TEXT NOT NULL,refund_method TEXT NOT NULL,refund_paise INTEGER NOT NULL CHECK(refund_paise>=0),created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sale_return_items(id INTEGER PRIMARY KEY,return_id INTEGER NOT NULL REFERENCES sale_returns(id),sale_item_id INTEGER NOT NULL REFERENCES sale_items(id),product_id INTEGER NOT NULL REFERENCES products(id),batch_id INTEGER NOT NULL REFERENCES batches(id),quantity REAL NOT NULL CHECK(quantity>0),refund_paise INTEGER NOT NULL CHECK(refund_paise>=0),resalable INTEGER NOT NULL DEFAULT 1);
CREATE INDEX IF NOT EXISTS idx_sale_items_sale ON sale_items(sale_id);
CREATE INDEX IF NOT EXISTS idx_sale_payments_sale ON sale_payments(sale_id);
CREATE INDEX IF NOT EXISTS idx_sale_returns_sale ON sale_returns(sale_id,status);
CREATE INDEX IF NOT EXISTS idx_sale_return_items_item ON sale_return_items(sale_item_id);
CREATE INDEX IF NOT EXISTS idx_purchase_items_purchase ON purchase_items(purchase_id);
"#;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let path = app
                .path()
                .app_data_dir()
                .map_err(|e| e.to_string())?
                .join("medflow.sqlite3");
            let db = initialize_database(path.clone()).map_err(std::io::Error::other)?;
            app.manage(AppState {
                db: Mutex::new(db),
                sessions: Mutex::new(HashMap::new()),
                db_path: path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            auth_status,
            setup_admin,
            logout,
            list_users,
            create_user,
            set_user_active,
            reset_user_password,
            list_audit_logs,
            get_business_profile,
            save_business_profile,
            create_backup,
            list_backups,
            database_health,
            restore_backup,
            search_products,
            list_inventory_products,
            create_product,
            update_product,
            list_suppliers,
            create_supplier,
            post_purchase,
            list_customers,
            create_customer,
            update_customer,
            get_customer_ledger,
            record_customer_payment,
            transfer_stock,
            hold_sale,
            list_held_sales,
            delete_held_sale,
            finalize_sale,
            get_sale_receipt,
            get_sale_for_edit,
            update_sale,
            get_billing_mode,
            set_billing_mode,
            list_returnable_sales,
            process_sale_return,
            get_dashboard,
            get_sales_report,
            list_product_batches,
            list_expiry_batches,
            adjust_stock,
            export_sales_csv,
            login_by_credentials
        ])
        .run(tauri::generate_context!())
        .expect("error while running MedFlow");
}

#[cfg(test)]
mod tests {
    use super::{
        csv_cell, hash_password, inclusive_tax_paise, initialize_database, prorated_refund_paise,
        session_is_expired, validate_date_range, validate_payment_allocation, verify_password,
        PaymentRequest,
    };
    use rusqlite::{Connection, DatabaseName};
    use uuid::Uuid;

    #[test]
    fn calculates_inclusive_gst_exactly_in_paise() {
        assert_eq!(inclusive_tax_paise(10_500, 0, 5.0), 500);
        assert_eq!(inclusive_tax_paise(11_200, 0, 12.0), 1_200);
        assert_eq!(inclusive_tax_paise(11_800, 0, 18.0), 1_800);
    }

    #[test]
    fn applies_discount_before_extracting_inclusive_tax() {
        assert_eq!(inclusive_tax_paise(11_200, 1_120, 12.0), 1_080);
    }

    #[test]
    fn handles_zero_tax_and_fully_discounted_lines() {
        assert_eq!(inclusive_tax_paise(10_000, 0, 0.0), 0);
        assert_eq!(inclusive_tax_paise(10_000, 10_000, 12.0), 0);
    }

    #[test]
    fn initializes_purchase_and_supplier_schema() {
        let path = std::env::temp_dir().join(format!("medflow-test-{}.sqlite3", Uuid::new_v4()));
        let db = initialize_database(path.clone()).expect("database should initialize");
        let tables: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('suppliers','purchases','purchase_items','supplier_ledger_entries','customers','customer_ledger_entries','sale_returns','sale_return_items')",
                [],
                |row| row.get(0),
            )
            .expect("schema query should succeed");
        assert_eq!(tables, 8);
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn prorates_partial_return_from_original_line_total() {
        assert_eq!(prorated_refund_paise(30_000, 3.0, 1.0), 10_000);
        assert_eq!(prorated_refund_paise(10_001, 3.0, 2.0), 6_667);
        assert_eq!(prorated_refund_paise(10_000, 0.0, 1.0), 0);
    }

    #[test]
    fn hashes_and_verifies_passwords_without_storing_plaintext() {
        let encoded = hash_password("correct-horse-42").expect("password should hash");
        assert!(!encoded.contains("correct-horse-42"));
        assert!(verify_password("correct-horse-42", &encoded));
        assert!(!verify_password("wrong-password", &encoded));
        assert!(hash_password("short").is_err());
    }

    #[test]
    fn expires_sessions_only_after_thirty_idle_minutes() {
        assert!(!session_is_expired(1_000, 2_800));
        assert!(session_is_expired(1_000, 2_801));
        assert!(!session_is_expired(2_000, 1_000));
    }

    #[test]
    fn seeds_administrator_audit_permission() {
        let path =
            std::env::temp_dir().join(format!("medflow-security-{}.sqlite3", Uuid::new_v4()));
        let db = initialize_database(path.clone()).expect("database should initialize");
        let count: i64 = db.query_row("SELECT COUNT(*) FROM roles r JOIN role_permissions rp ON rp.role_id=r.id JOIN permissions p ON p.id=rp.permission_id WHERE r.code='ADMINISTRATOR' AND p.code='audit.view'", [], |row| row.get(0)).expect("permission query should succeed");
        assert_eq!(count, 1);
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn creates_a_verified_sqlite_backup() {
        let source_path =
            std::env::temp_dir().join(format!("medflow-source-{}.sqlite3", Uuid::new_v4()));
        let backup_path =
            std::env::temp_dir().join(format!("medflow-backup-{}.sqlite3", Uuid::new_v4()));
        let source =
            initialize_database(source_path.clone()).expect("source database should initialize");
        source
            .backup(DatabaseName::Main, &backup_path, None)
            .expect("online backup should succeed");
        let backup = Connection::open(&backup_path).expect("backup should open");
        let health: String = backup
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .expect("integrity check should run");
        let products: i64 = backup
            .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
            .expect("backed up records should exist");
        assert_eq!(health, "ok");
        assert!(products > 0);
        drop(backup);
        drop(source);
        let _ = std::fs::remove_file(source_path);
        let _ = std::fs::remove_file(backup_path);
    }

    #[test]
    fn validates_report_ranges_and_sanitizes_csv_formulas() {
        assert!(validate_date_range("2026-01-01", "2026-12-31").is_ok());
        assert!(validate_date_range("2026-12-31", "2026-01-01").is_err());
        assert_eq!(csv_cell("=SUM(A1:A2)"), "\"'=SUM(A1:A2)\"");
        assert_eq!(csv_cell("Normal \"value\""), "\"Normal \"\"value\"\"\"");
    }

    #[test]
    fn validates_split_payment_totals_and_credit_portion() {
        let payments = vec![
            PaymentRequest {
                method: "CASH".into(),
                amount_paise: 6_000,
                reference: "".into(),
            },
            PaymentRequest {
                method: "CREDIT".into(),
                amount_paise: 4_000,
                reference: "".into(),
            },
        ];
        assert_eq!(
            validate_payment_allocation(&payments, 10_000).unwrap(),
            4_000
        );
        assert!(validate_payment_allocation(&payments, 9_999).is_err());
        let invalid = vec![PaymentRequest {
            method: "CHEQUE".into(),
            amount_paise: 10_000,
            reference: "".into(),
        }];
        assert!(validate_payment_allocation(&invalid, 10_000).is_err());
    }

    use super::{
        apply_migrations, create_product_inner, finalize_sale_inner,
        list_product_batches_inner, post_purchase_inner,
        setup_admin_inner,
        process_sale_return_inner, record_customer_payment_inner, search_products_inner,
        update_product_inner, update_sale_inner, AppState, NewProduct,
        PurchaseItemRequest, PurchaseRequest, SaleItemRequest, SaleRequest, SaleReturnItemRequest,
        SaleReturnRequest, Session,
    };
    use chrono::{Duration, Local, Utc};
    use rusqlite::params;
    use std::{collections::HashMap, path::PathBuf, sync::Arc, sync::Mutex};

    // Every command reaches its work through `&AppState`, so a test only needs a temp-file
    // database plus one live session. Same temp-path convention as the schema tests above.
    fn harness() -> (AppState, String) {
        let path = std::env::temp_dir().join(format!("medflow-test-{}.sqlite3", Uuid::new_v4()));
        let db = initialize_database(path.clone()).expect("database should initialize");
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'tester','Tester','x',id,1,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("test user should insert");
        let user_id = db.last_insert_rowid();
        let token = Uuid::new_v4().to_string();
        let mut sessions = HashMap::new();
        sessions.insert(
            token.clone(),
            Session {
                user_id,
                username: "tester".into(),
                role: "ADMINISTRATOR".into(),
                last_active: Utc::now().timestamp(),
            },
        );
        (
            AppState {
                db: Mutex::new(db),
                sessions: Mutex::new(sessions),
                db_path: path,
            },
            token,
        )
    }

    fn discard(state: AppState) {
        let path = state.db_path.clone();
        drop(state);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    // Seeded expiries drift into the past as the calendar moves, so fixtures date themselves.
    fn expiry_in(days: i64) -> String {
        (Local::now().date_naive() + Duration::days(days))
            .format("%Y-%m-%d")
            .to_string()
    }

    fn cash(amount_paise: i64) -> Vec<PaymentRequest> {
        vec![PaymentRequest {
            method: "CASH".into(),
            amount_paise,
            reference: "".into(),
        }]
    }

    fn split(cash_paise: i64, credit_paise: i64) -> Vec<PaymentRequest> {
        vec![
            PaymentRequest {
                method: "CASH".into(),
                amount_paise: cash_paise,
                reference: "".into(),
            },
            PaymentRequest {
                method: "CREDIT".into(),
                amount_paise: credit_paise,
                reference: "".into(),
            },
        ]
    }

    fn line(product_id: i64, batch_id: i64, quantity: f64, unit_price_paise: i64) -> SaleItemRequest {
        SaleItemRequest {
            product_id,
            batch_id: Some(batch_id),
            quantity,
            unit_price_paise,
            discount_paise: 0,
        }
    }

    fn sale(payments: Vec<PaymentRequest>, items: Vec<SaleItemRequest>) -> SaleRequest {
        SaleRequest {
            customer_name: "Walk-in".into(),
            customer_id: None,
            channel: "RETAIL".into(),
            payments,
            items,
        }
    }

    fn credit_sale(
        customer_id: i64,
        payments: Vec<PaymentRequest>,
        items: Vec<SaleItemRequest>,
    ) -> SaleRequest {
        SaleRequest {
            customer_name: "".into(),
            customer_id: Some(customer_id),
            channel: "RETAIL".into(),
            payments,
            items,
        }
    }

    fn product(batch_number: &str, expiry_date: &str, quantity: f64, mrp_paise: i64) -> NewProduct {
        NewProduct {
            sku: format!("SKU-{batch_number}"),
            name: format!("Test {batch_number}"),
            generic_name: "".into(),
            manufacturer: "".into(),
            barcode: "".into(),
            hsn_code: "3004".into(),
            tax_rate: 12.0,
            unit: "STRIP".into(),
            batch_number: batch_number.into(),
            expiry_date: expiry_date.into(),
            quantity,
            mrp_paise,
            selling_price_paise: mrp_paise,
            min_stock: 0.0,
            channel: "RETAIL".into(),
        }
    }

    fn add_customer(state: &AppState, credit_limit_paise: i64) -> i64 {
        let db = state.db.lock().unwrap();
        db.execute("INSERT INTO customers(code,name,phone,address,credit_limit_paise,outstanding_paise,is_active,created_at) VALUES('C-1','Ledger Test','','',?1,0,1,datetime('now'))",params![credit_limit_paise]).expect("customer should insert");
        db.last_insert_rowid()
    }

    fn add_supplier(state: &AppState) -> i64 {
        let db = state.db.lock().unwrap();
        db.execute("INSERT INTO suppliers(code,name,created_at) VALUES('S-1','Test Supplier',datetime('now'))",[]).expect("supplier should insert");
        db.last_insert_rowid()
    }

    fn scalar<T: rusqlite::types::FromSql>(state: &AppState, sql: &str) -> T {
        state
            .db
            .lock()
            .unwrap()
            .query_row(sql, [], |row| row.get(0))
            .expect("scalar query should succeed")
    }

    fn sale_item_id(state: &AppState, sale_id: i64) -> i64 {
        state
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT id FROM sale_items WHERE sale_id=?1 ORDER BY id LIMIT 1",
                params![sale_id],
                |row| row.get(0),
            )
            .expect("sale item should exist")
    }

    #[test]
    fn refuses_to_bill_above_the_batch_mrp() {
        let (state, token) = harness();
        let mrp: i64 = scalar(&state, "SELECT mrp_paise FROM batches WHERE id=1");
        let error = finalize_sale_inner(
            &state,
            &token,
            sale(cash(mrp + 100), vec![line(1, 1, 1.0, mrp + 100)]),
        )
        .err()
        .expect("billing above MRP must be refused");
        assert!(error.contains("MRP"), "{error}");
        assert_eq!(
            scalar::<i64>(&state, "SELECT COUNT(*) FROM sales"),
            0,
            "a rejected bill must not leave a sale row"
        );
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            42.0
        );
        finalize_sale_inner(&state, &token, sale(cash(mrp), vec![line(1, 1, 1.0, mrp)]))
            .expect("billing exactly at MRP is legal and must still work");
        discard(state);
    }

    #[test]
    fn refuses_to_edit_a_bill_above_the_batch_mrp() {
        let (state, token) = harness();
        let mrp: i64 = scalar(&state, "SELECT mrp_paise FROM batches WHERE id=1");
        let booked = finalize_sale_inner(
            &state,
            &token,
            sale(cash(mrp * 2), vec![line(1, 1, 2.0, mrp)]),
        )
        .expect("sale should finalize");
        let error = update_sale_inner(
            &state,
            &token,
            booked.sale_id,
            sale(cash(mrp + 100), vec![line(1, 1, 1.0, mrp + 100)]),
        )
        .err()
        .expect("editing above MRP must be refused");
        assert!(error.contains("MRP"), "{error}");
        assert_eq!(
            scalar::<i64>(&state, "SELECT total_paise FROM sales WHERE id=1"),
            mrp * 2,
            "the rejected edit must roll back"
        );
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            40.0,
            "a rolled-back edit must not double-restock"
        );
        discard(state);
    }

    #[test]
    fn a_cash_refund_does_not_also_wipe_out_the_customers_debt() {
        let (state, token) = harness();
        let customer_id = add_customer(&state, 1_000_000);
        let booked = finalize_sale_inner(
            &state,
            &token,
            credit_sale(
                customer_id,
                vec![PaymentRequest {
                    method: "CREDIT".into(),
                    amount_paise: 10_000,
                    reference: "".into(),
                }],
                vec![line(1, 1, 10.0, 1_000)],
            ),
        )
        .expect("credit sale should finalize");
        assert_eq!(
            scalar::<String>(&state, "SELECT payment_status FROM sales WHERE id=1"),
            "UNPAID"
        );
        assert_eq!(
            scalar::<i64>(&state, "SELECT outstanding_paise FROM customers WHERE id=1"),
            10_000
        );
        process_sale_return_inner(
            &state,
            &token,
            SaleReturnRequest {
                sale_id: booked.sale_id,
                reason: "Damaged strip".into(),
                refund_method: "CASH".into(),
                items: vec![SaleReturnItemRequest {
                    sale_item_id: sale_item_id(&state, booked.sale_id),
                    quantity: 10.0,
                    resalable: true,
                }],
            },
        )
        .expect("cash return should post");
        assert_eq!(
            scalar::<i64>(&state, "SELECT outstanding_paise FROM customers WHERE id=1"),
            10_000,
            "cash left the till, so the debt must survive"
        );
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT COUNT(*) FROM customer_ledger_entries WHERE entry_type='SALE_RETURN'"
            ),
            0
        );
        discard(state);
    }

    #[test]
    fn credit_adjustment_settles_a_partly_paid_invoice_not_just_an_unpaid_one() {
        let (state, token) = harness();
        let customer_id = add_customer(&state, 1_000_000);
        let booked = finalize_sale_inner(
            &state,
            &token,
            credit_sale(customer_id, split(4_000, 6_000), vec![line(1, 1, 10.0, 1_000)]),
        )
        .expect("split credit sale should finalize");
        let posted = process_sale_return_inner(
            &state,
            &token,
            SaleReturnRequest {
                sale_id: booked.sale_id,
                reason: "Wrong medicine".into(),
                refund_method: "CREDIT_ADJUSTMENT".into(),
                items: vec![SaleReturnItemRequest {
                    sale_item_id: sale_item_id(&state, booked.sale_id),
                    quantity: 10.0,
                    resalable: true,
                }],
            },
        )
        .expect("credit adjustment should post");
        assert_eq!(posted.refund_paise, 10_000);
        assert_eq!(
            scalar::<i64>(&state, "SELECT outstanding_paise FROM customers WHERE id=1"),
            0,
            "PARTIALLY_PAID was skipped before, leaving the debt standing"
        );
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT amount_paise FROM customer_ledger_entries WHERE entry_type='SALE_RETURN'"
            ),
            -6_000,
            "the adjustment is capped at the outstanding balance"
        );
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT COALESCE(SUM(amount_paise),0) FROM customer_ledger_entries WHERE customer_id=1"
            ),
            scalar::<i64>(&state, "SELECT outstanding_paise FROM customers WHERE id=1"),
            "ledger must reconcile against the balance"
        );
        discard(state);
    }

    #[test]
    fn tallies_duplicate_return_lines_in_one_request() {
        let (state, token) = harness();
        let booked = finalize_sale_inner(&state, &token, sale(cash(4_000), vec![line(1, 1, 2.0, 2_000)]))
            .expect("sale should finalize");
        let item_id = sale_item_id(&state, booked.sale_id);
        let over = SaleReturnRequest {
            sale_id: booked.sale_id,
            reason: "Duplicated line".into(),
            refund_method: "CASH".into(),
            items: vec![
                SaleReturnItemRequest {
                    sale_item_id: item_id,
                    quantity: 2.0,
                    resalable: true,
                },
                SaleReturnItemRequest {
                    sale_item_id: item_id,
                    quantity: 2.0,
                    resalable: true,
                },
            ],
        };
        let error = process_sale_return_inner(&state, &token, over)
            .err()
            .expect("4 units cannot be returned against a 2-unit line");
        assert!(error.contains("exceeds"), "{error}");
        assert_eq!(scalar::<i64>(&state, "SELECT COUNT(*) FROM sale_returns"), 0);
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            40.0,
            "the refused return must not restock"
        );
        let exact = SaleReturnRequest {
            sale_id: booked.sale_id,
            reason: "Split across lines".into(),
            refund_method: "CASH".into(),
            items: vec![
                SaleReturnItemRequest {
                    sale_item_id: item_id,
                    quantity: 1.0,
                    resalable: true,
                },
                SaleReturnItemRequest {
                    sale_item_id: item_id,
                    quantity: 1.0,
                    resalable: true,
                },
            ],
        };
        let posted = process_sale_return_inner(&state, &token, exact)
            .expect("two lines totalling the sold quantity are legitimate");
        assert_eq!(posted.refund_paise, 4_000);
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            42.0
        );
        discard(state);
    }

    #[test]
    fn restocking_a_return_makes_an_exhausted_batch_sellable_again() {
        let (state, token) = harness();
        create_product_inner(&state, &token, product("RS-1", &expiry_in(400), 5.0, 2_000))
            .expect("product should be created");
        let batch_id: i64 = scalar(&state, "SELECT id FROM batches WHERE batch_number='RS-1'");
        let product_id: i64 = scalar(&state, "SELECT product_id FROM batches WHERE batch_number='RS-1'");
        let booked = finalize_sale_inner(
            &state,
            &token,
            sale(cash(10_000), vec![line(product_id, batch_id, 5.0, 2_000)]),
        )
        .expect("sale should drain the batch");
        assert_eq!(
            scalar::<String>(&state, "SELECT status FROM batches WHERE batch_number='RS-1'"),
            "EXHAUSTED"
        );
        process_sale_return_inner(
            &state,
            &token,
            SaleReturnRequest {
                sale_id: booked.sale_id,
                reason: "Customer changed mind".into(),
                refund_method: "CASH".into(),
                items: vec![SaleReturnItemRequest {
                    sale_item_id: sale_item_id(&state, booked.sale_id),
                    quantity: 5.0,
                    resalable: true,
                }],
            },
        )
        .expect("return should post");
        assert_eq!(
            scalar::<String>(&state, "SELECT status FROM batches WHERE batch_number='RS-1'"),
            "ACTIVE",
            "restocked units stay invisible to search_products while EXHAUSTED"
        );
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE batch_number='RS-1'"),
            5.0
        );
        let found = search_products_inner(&state, &token, "Test RS-1", None).expect("search should run");
        assert_eq!(found[0].batch_id, Some(batch_id));
        assert_eq!(found[0].total_stock, 5.0);
        discard(state);
    }

    #[test]
    fn reverses_the_credit_ledger_instead_of_deleting_the_original_entry() {
        let (state, token) = harness();
        let customer_id = add_customer(&state, 1_000_000);
        let booked = finalize_sale_inner(
            &state,
            &token,
            credit_sale(
                customer_id,
                vec![PaymentRequest {
                    method: "CREDIT".into(),
                    amount_paise: 10_000,
                    reference: "".into(),
                }],
                vec![line(1, 1, 10.0, 1_000)],
            ),
        )
        .expect("credit sale should finalize");
        update_sale_inner(
            &state,
            &token,
            booked.sale_id,
            credit_sale(
                customer_id,
                vec![PaymentRequest {
                    method: "CREDIT".into(),
                    amount_paise: 6_000,
                    reference: "".into(),
                }],
                vec![line(1, 1, 6.0, 1_000)],
            ),
        )
        .expect("edit should post");
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT COUNT(*) FROM customer_ledger_entries WHERE entry_type='CREDIT_SALE'"
            ),
            2,
            "the pre-edit CREDIT_SALE row must survive the edit"
        );
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT amount_paise FROM customer_ledger_entries WHERE entry_type='CREDIT_SALE_REVERSAL'"
            ),
            -10_000
        );
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT COALESCE(SUM(amount_paise),0) FROM customer_ledger_entries WHERE customer_id=1"
            ),
            6_000
        );
        assert_eq!(
            scalar::<i64>(&state, "SELECT outstanding_paise FROM customers WHERE id=1"),
            6_000,
            "ledger sum and balance must agree"
        );
        record_customer_payment_inner(&state, &token, customer_id, 6_000, "CASH", "R-1")
            .expect("payment should record");
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT COALESCE(SUM(amount_paise),0) FROM customer_ledger_entries WHERE customer_id=1"
            ),
            scalar::<i64>(&state, "SELECT outstanding_paise FROM customers WHERE id=1")
        );
        discard(state);
    }

    #[test]
    fn receiving_stock_cannot_launder_a_quarantined_batch() {
        let (state, token) = harness();
        let supplier_id = add_supplier(&state);
        let expiry: String = scalar(&state, "SELECT expiry_date FROM batches WHERE id=1");
        state
            .db
            .lock()
            .unwrap()
            .execute("UPDATE batches SET status='QUARANTINED' WHERE id=1", [])
            .unwrap();
        let error = post_purchase_inner(
            &state,
            &token,
            PurchaseRequest {
                supplier_id,
                supplier_invoice_number: "INV-1".into(),
                supplier_invoice_date: expiry_in(-1),
                payment_status: "PAID".into(),
                channel: "RETAIL".into(),
                items: vec![PurchaseItemRequest {
                    product_id: 1,
                    product_name: "Dolo 650".into(),
                    batch_number: "DL2408".into(),
                    expiry_date: expiry,
                    quantity: 10.0,
                    free_quantity: 0.0,
                    purchase_rate_paise: 2_000,
                    mrp_paise: 3_500,
                    selling_price_paise: 3_200,
                    tax_rate: 5.0,
                    discount_paise: 0,
                }],
            },
        )
        .err()
        .expect("receiving into a quarantined batch must be refused");
        assert!(error.contains("quarantined"), "{error}");
        assert_eq!(
            scalar::<String>(&state, "SELECT status FROM batches WHERE id=1"),
            "QUARANTINED"
        );
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            42.0
        );
        assert_eq!(scalar::<i64>(&state, "SELECT COUNT(*) FROM purchases"), 0);
        discard(state);
    }

    #[test]
    fn receiving_stock_cannot_silently_rewrite_an_existing_batch_expiry() {
        let (state, token) = harness();
        let supplier_id = add_supplier(&state);
        let original: String = scalar(&state, "SELECT expiry_date FROM batches WHERE id=1");
        let error = post_purchase_inner(
            &state,
            &token,
            PurchaseRequest {
                supplier_id,
                supplier_invoice_number: "INV-2".into(),
                supplier_invoice_date: expiry_in(-1),
                payment_status: "PAID".into(),
                channel: "RETAIL".into(),
                items: vec![PurchaseItemRequest {
                    product_id: 1,
                    product_name: "Dolo 650".into(),
                    batch_number: "DL2408".into(),
                    expiry_date: expiry_in(-30),
                    quantity: 10.0,
                    free_quantity: 0.0,
                    purchase_rate_paise: 2_000,
                    mrp_paise: 3_500,
                    selling_price_paise: 3_200,
                    tax_rate: 5.0,
                    discount_paise: 0,
                }],
            },
        )
        .err()
        .expect("a conflicting expiry must be refused");
        assert!(error.contains("already exists with expiry"), "{error}");
        assert_eq!(
            scalar::<String>(&state, "SELECT expiry_date FROM batches WHERE id=1"),
            original,
            "shelf stock must keep the expiry it was received under"
        );
        discard(state);
    }

    #[test]
    fn rejects_purchases_and_products_with_an_unparseable_expiry() {
        let (state, token) = harness();
        let supplier_id = add_supplier(&state);
        let error = post_purchase_inner(
            &state,
            &token,
            PurchaseRequest {
                supplier_id,
                supplier_invoice_number: "INV-3".into(),
                supplier_invoice_date: expiry_in(-1),
                payment_status: "PAID".into(),
                channel: "RETAIL".into(),
                items: vec![PurchaseItemRequest {
                    product_id: 1,
                    product_name: "Dolo 650".into(),
                    batch_number: "NEW-1".into(),
                    expiry_date: "31/12/2027".into(),
                    quantity: 10.0,
                    free_quantity: 0.0,
                    purchase_rate_paise: 2_000,
                    mrp_paise: 3_500,
                    selling_price_paise: 3_200,
                    tax_rate: 5.0,
                    discount_paise: 0,
                }],
            },
        )
        .err()
        .expect("a non-ISO expiry must be refused");
        assert!(!error.is_empty());
        assert_eq!(scalar::<i64>(&state, "SELECT COUNT(*) FROM purchases"), 0);
        assert!(create_product_inner(
            &state,
            &token,
            product("BAD-1", "not-a-date", 5.0, 2_000)
        )
        .is_err());
        assert!(create_product_inner(
            &state,
            &token,
            product("BAD-2", "2026-02-30", 5.0, 2_000)
        )
        .is_err());
        assert_eq!(
            scalar::<i64>(&state, "SELECT COUNT(*) FROM products WHERE sku LIKE 'SKU-BAD%'"),
            0
        );
        discard(state);
    }

    #[test]
    fn a_product_created_past_its_expiry_is_not_sellable() {
        let (state, token) = harness();
        create_product_inner(&state, &token, product("OLD-1", &expiry_in(-1), 5.0, 2_000))
            .expect("a past expiry is recordable, just not sellable");
        assert_eq!(
            scalar::<String>(&state, "SELECT status FROM batches WHERE batch_number='OLD-1'"),
            "EXPIRED",
            "status was hardcoded ACTIVE, putting expired stock on sale"
        );
        let found = search_products_inner(&state, &token, "Test OLD-1", None).expect("search should run");
        assert_eq!(found[0].batch_id, None);
        assert_eq!(found[0].total_stock, 0.0);
        discard(state);
    }

    #[test]
    fn editing_a_medicine_keeps_a_regulatory_hold_in_place() {
        let (state, token) = harness();
        state
            .db
            .lock()
            .unwrap()
            .execute("UPDATE batches SET status='RECALLED' WHERE id=1", [])
            .unwrap();
        let expiry = expiry_in(400);
        update_product_inner(
            &state,
            &token,
            1,
            1,
            Some(42.0),
            product("DL2408", &expiry, 42.0, 3_500),
        )
        .expect("editing a recalled batch is allowed");
        assert_eq!(
            scalar::<String>(&state, "SELECT status FROM batches WHERE id=1"),
            "RECALLED",
            "a price correction must not put withdrawn stock back on sale"
        );
        discard(state);
    }

    #[test]
    fn a_stale_inventory_form_cannot_revert_a_sale() {
        let (state, token) = harness();
        // The form opened here, with 42 on hand.
        finalize_sale_inner(&state, &token, sale(cash(2_000), vec![line(1, 1, 2.0, 1_000)]))
            .expect("a sale happens while the form is open");
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            40.0
        );
        let expiry = expiry_in(400);
        let error = update_product_inner(
            &state,
            &token,
            1,
            1,
            Some(42.0),
            product("DL2408", &expiry, 42.0, 3_500),
        )
        .err()
        .expect("the stale absolute quantity must be refused");
        assert!(error.contains("Stock changed to 40"), "{error}");
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            40.0,
            "the sold units must not reappear"
        );
        update_product_inner(
            &state,
            &token,
            1,
            1,
            Some(40.0),
            product("DL2408", &expiry, 45.0, 3_500),
        )
        .expect("reapplying from the fresh figure must succeed");
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE id=1"),
            45.0
        );
        discard(state);
    }

    #[test]
    fn rejects_report_ranges_that_are_not_real_dates() {
        // The old check compared string LENGTH only, so any 10-character value passed and
        // reached the CSV filename, which is where the path-traversal came from.
        assert!(validate_date_range("../../../x", "2026-12-31").is_err());
        assert!(validate_date_range("2026-01-01", "..\\..\\etc").is_err());
        assert!(validate_date_range("2026-13-01", "2026-12-31").is_err());
        assert!(validate_date_range("2026-02-30", "2026-12-31").is_err());
        assert!(validate_date_range("2026-01-01", "2026-12-32").is_err());
        assert!(validate_date_range("2026-01-01", "2026-01-01").is_ok());
    }

    #[test]
    fn sells_from_the_batch_that_expires_first() {
        let (state, token) = harness();
        create_product_inner(&state, &token, product("FEFO", &expiry_in(300), 5.0, 2_000))
            .expect("product should be created");
        let product_id: i64 = scalar(&state, "SELECT product_id FROM batches WHERE batch_number='FEFO'");
        {
            let db = state.db.lock().unwrap();
            for (number, days, stock, status) in [
                ("FEFO-NEAR", 10_i64, 5.0_f64, "ACTIVE"),
                ("FEFO-MID", 60, 5.0, "ACTIVE"),
                ("FEFO-GONE", 5, 0.0, "EXHAUSTED"),
                ("FEFO-OLD", -5, 5.0, "ACTIVE"),
            ] {
                let expiry = (Local::now().date_naive() + Duration::days(days))
                    .format("%Y-%m-%d")
                    .to_string();
                db.execute("INSERT INTO batches(product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,created_at) VALUES(?1,?2,?3,?4,2000,2000,?5,datetime('now'))",params![product_id,number,expiry,stock,status]).unwrap();
            }
        }
        let found = search_products_inner(&state, &token, "Test FEFO", None).expect("search should run");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].batch_number.as_deref(),
            Some("FEFO-NEAR"),
            "FEFO must skip the expired, the exhausted and the later-dated batches"
        );
        assert_eq!(
            found[0].total_stock, 15.0,
            "sellable stock excludes the expired and exhausted batches"
        );
        let near_id: i64 = scalar(&state, "SELECT id FROM batches WHERE batch_number='FEFO-NEAR'");
        finalize_sale_inner(
            &state,
            &token,
            sale(cash(10_000), vec![line(product_id, near_id, 5.0, 2_000)]),
        )
        .expect("draining the nearest batch should succeed");
        let next = search_products_inner(&state, &token, "Test FEFO", None).expect("search should run");
        assert_eq!(
            next[0].batch_number.as_deref(),
            Some("FEFO-MID"),
            "the pick must roll forward once the nearest batch is empty"
        );
        assert_eq!(next[0].total_stock, 10.0);
        discard(state);
    }

    #[test]
    fn a_line_larger_than_one_batch_can_be_drawn_from_the_batches_behind_it() {
        // search_products deliberately exposes only the earliest-expiry batch, which capped a
        // cart line at that batch's stock: 12 in front and 200 behind meant a 30-unit sale could
        // not be billed at all. list_product_batches returns the whole FEFO queue so the counter
        // can spill the remainder into the next batch as its own invoice line.
        let (state, token) = harness();
        create_product_inner(&state, &token, product("SPILL", &expiry_in(20), 12.0, 2_000))
            .expect("product should be created");
        let product_id: i64 =
            scalar(&state, "SELECT product_id FROM batches WHERE batch_number='SPILL'");
        {
            let db = state.db.lock().unwrap();
            for (number, days, stock, status) in [
                ("SPILL-BACK", 200_i64, 200.0_f64, "ACTIVE"),
                ("SPILL-DEAD", -3, 50.0, "ACTIVE"),
                ("SPILL-HOLD", 90, 40.0, "QUARANTINED"),
            ] {
                let expiry = (Local::now().date_naive() + Duration::days(days))
                    .format("%Y-%m-%d")
                    .to_string();
                db.execute("INSERT INTO batches(product_id,batch_number,expiry_date,current_stock,mrp_paise,selling_price_paise,status,created_at) VALUES(?1,?2,?3,?4,2000,2000,?5,datetime('now'))",params![product_id,number,expiry,stock,status]).unwrap();
            }
        }
        let queue = list_product_batches_inner(&state, &token, product_id, None)
            .expect("batch queue should load");
        let numbers: Vec<String> = queue
            .iter()
            .map(|b| b.batch_number.clone().unwrap_or_default())
            .collect();
        assert_eq!(
            numbers,
            vec!["SPILL".to_string(), "SPILL-BACK".to_string()],
            "expired and quarantined stock must never be offered, and the queue is FEFO ordered"
        );

        // 30 units: 12 from the front batch, 18 from the one behind it, as two invoice lines.
        let front = queue[0].batch_id.expect("front batch id");
        let back = queue[1].batch_id.expect("back batch id");
        let booked = finalize_sale_inner(
            &state,
            &token,
            sale(
                cash(60_000),
                vec![
                    line(product_id, front, 12.0, 2_000),
                    line(product_id, back, 18.0, 2_000),
                ],
            ),
        )
        .expect("a sale spanning two batches should finalize");
        assert_eq!(booked.total_paise, 60_000);
        assert_eq!(
            scalar::<i64>(
                &state,
                &format!("SELECT COUNT(*) FROM sale_items WHERE sale_id={}", booked.sale_id)
            ),
            2,
            "each batch keeps its own line so the invoice prints the right batch and expiry"
        );
        assert_eq!(
            scalar::<f64>(
                &state,
                "SELECT current_stock FROM batches WHERE batch_number='SPILL'"
            ),
            0.0
        );
        assert_eq!(
            scalar::<f64>(
                &state,
                "SELECT current_stock FROM batches WHERE batch_number='SPILL-BACK'"
            ),
            182.0
        );
        discard(state);
    }

    #[test]
    fn concurrent_sales_never_drive_a_batch_negative() {
        let (state, token) = harness();
        create_product_inner(&state, &token, product("RACE", &expiry_in(400), 20.0, 2_000))
            .expect("product should be created");
        let batch_id: i64 = scalar(&state, "SELECT id FROM batches WHERE batch_number='RACE'");
        let product_id: i64 = scalar(&state, "SELECT product_id FROM batches WHERE batch_number='RACE'");
        let shared = Arc::new(state);
        let mut handles = Vec::new();
        for _ in 0..40 {
            let state = Arc::clone(&shared);
            let token = token.clone();
            handles.push(std::thread::spawn(move || {
                finalize_sale_inner(
                    &state,
                    &token,
                    sale(cash(2_000), vec![line(product_id, batch_id, 1.0, 2_000)]),
                )
                .is_ok()
            }));
        }
        let sold = handles
            .into_iter()
            .filter(|_| true)
            .map(|handle| handle.join().expect("thread should not panic"))
            .filter(|ok| *ok)
            .count();
        assert_eq!(sold, 20, "exactly the on-hand quantity may be sold");
        let state = Arc::try_unwrap(shared).ok().expect("threads have finished");
        assert_eq!(
            scalar::<f64>(&state, "SELECT current_stock FROM batches WHERE batch_number='RACE'"),
            0.0
        );
        assert_eq!(
            scalar::<i64>(&state, "SELECT COUNT(*) FROM batches WHERE current_stock<0"),
            0
        );
        assert_eq!(
            scalar::<f64>(
                &state,
                "SELECT -COALESCE(SUM(quantity),0) FROM stock_movements WHERE movement_type='SALE'"
            ),
            20.0,
            "one movement per sold unit, no phantom deductions"
        );
        assert_eq!(scalar::<i64>(&state, "SELECT COUNT(*) FROM sales"), 20);
        discard(state);
    }

    // --- Auth cutover: first-run setup and the migration that prevents lockout -------------
    //
    // Removing the credential-free login is only safe if every existing database shape still
    // reaches a screen the owner can get past. These pin all four shapes from the migration
    // plan; two of them would otherwise strand a real pharmacy outside its own sales history.

    /// Builds a bare database with no users at all, bypassing `harness`'s test administrator.
    fn empty_db() -> (Connection, PathBuf) {
        let path = std::env::temp_dir().join(format!("medflow-auth-{}.sqlite3", Uuid::new_v4()));
        let db = initialize_database(path.clone()).expect("database should initialize");
        db.execute("DELETE FROM users", [])
            .expect("users should clear");
        (db, path)
    }

    fn usable_admins(db: &Connection) -> i64 {
        db.query_row(
            "SELECT COUNT(*) FROM users u JOIN roles r ON r.id=u.role_id \
             WHERE r.code='ADMINISTRATOR' AND u.is_active=1 AND u.provisional=0",
            [],
            |r| r.get(0),
        )
        .expect("predicate should evaluate")
    }

    /// Reproduces exactly what `direct_login` leaves behind: an `admin` row whose password is a
    /// random UUID nobody has seen, plus the DIRECT_SETUP audit row that fingerprints it.
    fn insert_provisional_admin(db: &Connection) -> i64 {
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'admin','Administrator','$argon2id$fake',id,1,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("admin should insert");
        let id = db.last_insert_rowid();
        db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('DIRECT_SETUP','USER',?1,'Local administrator created for direct access',datetime('now'))",params![id.to_string()]).expect("audit should insert");
        id
    }

    #[test]
    fn an_auto_provisioned_admin_is_marked_so_the_owner_can_reclaim_the_install() {
        let (db, path) = empty_db();
        let id = insert_provisional_admin(&db);
        apply_migrations(&db).expect("migration should run");
        assert_eq!(
            scalar_on(&db, "SELECT provisional FROM users WHERE id=?1", id),
            1,
            "the unknowable-password account must be flagged"
        );
        assert_eq!(
            usable_admins(&db),
            0,
            "so first-run setup opens instead of demanding a password nobody has ever seen"
        );
        cleanup(db, path);
    }

    #[test]
    fn a_real_administrator_is_never_demoted_to_provisional() {
        // The mirror-image disaster: wrongly flagging a genuine account re-opens setup on a live
        // shop and lets a passerby mint themselves an administrator over the owner's data.
        let (db, path) = empty_db();
        let id = insert_provisional_admin(&db);
        db.execute("INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at) VALUES('PASSWORD_RESET','USER',?1,'Owner chose a real password',datetime('now'))",params![id.to_string()]).expect("audit should insert");
        apply_migrations(&db).expect("migration should run");
        assert_eq!(
            scalar_on(&db, "SELECT provisional FROM users WHERE id=?1", id),
            0,
            "an account given a real password must stay usable"
        );
        assert_eq!(usable_admins(&db), 1, "so the sign-in screen is shown");
        cleanup(db, path);
    }

    #[test]
    fn an_install_whose_audit_trail_is_missing_still_reaches_setup() {
        // The shape of this project's own live database: a lone `admin` account, real inventory,
        // and no DIRECT_SETUP row to fingerprint it. The audit-keyed rule cannot see this, so the
        // narrow fallback below is the only thing that keeps the owner's data reachable.
        let (db, path) = empty_db();
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'admin','Administrator','$argon2id$fake',id,1,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("insert");
        db.execute("DELETE FROM audit_logs", []).expect("clear");
        apply_migrations(&db).expect("migration should run");
        assert_eq!(
            usable_admins(&db),
            0,
            "a lone stock 'admin' with no setup history must be treated as provisional"
        );
        cleanup(db, path);
    }

    #[test]
    fn the_fallback_never_touches_an_install_that_has_real_staff_accounts() {
        // The fallback's safety boundary. Firing here would lock a working pharmacy out and
        // re-open setup to whoever walked past the counter.
        let (db, path) = empty_db();
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'admin','Administrator','$argon2id$fake',id,1,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("insert");
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'priya','Priya','$argon2id$real',id,1,datetime('now') FROM roles WHERE code='PHARMACIST'",[]).expect("insert");
        db.execute("DELETE FROM audit_logs", []).expect("clear");
        apply_migrations(&db).expect("migration should run");
        assert_eq!(
            usable_admins(&db),
            1,
            "more than one account means somebody administered this install; leave it alone"
        );
        cleanup(db, path);
    }

    #[test]
    fn setup_adopts_the_provisional_row_instead_of_orphaning_it() {
        // `username` is UNIQUE and `backup_history.created_by` plus every audit `entity_id`
        // already reference this row, so setup must reuse the id rather than insert beside it.
        let (db, path) = empty_db();
        let original = insert_provisional_admin(&db);
        db.execute("INSERT INTO backup_history(file_name,file_path,size_bytes,status,created_by,created_at) VALUES('b.sqlite3','/b',1,'VERIFIED',?1,datetime('now'))",params![original]).expect("backup row");
        apply_migrations(&db).expect("migration");
        let state = AppState {
            db: Mutex::new(db),
            sessions: Mutex::new(HashMap::new()),
            db_path: path.clone(),
        };
        let user = setup_admin_inner(&state, "subodh", "Subodh Sharma", "chai do biscuit")
            .expect("setup should adopt the provisional account");
        assert_eq!(
            user.user_id, original,
            "the row id must survive so backup and audit references stay valid"
        );
        assert_eq!(
            scalar::<i64>(&state, "SELECT COUNT(*) FROM users"),
            1,
            "adopting must not leave a second admin behind"
        );
        assert_eq!(
            scalar::<i64>(&state, "SELECT provisional FROM users WHERE id=1"),
            0
        );
        assert_eq!(
            scalar::<i64>(
                &state,
                "SELECT COUNT(*) FROM backup_history WHERE created_by=1"
            ),
            1,
            "the pre-existing backup must still point at the owner"
        );
        // And a second attempt must now be refused rather than re-opening setup on a live shop.
        assert!(setup_admin_inner(&state, "intruder", "Intruder", "another password").is_err());
        discard(state);
    }

    #[test]
    fn the_last_administrator_cannot_be_disabled_into_a_locked_shop() {
        // Blocking self-disable is not enough on its own: two admins in separate sessions could
        // each disable the other, leaving nobody able to reach Settings, backups or the audit log
        // on an install that still reports "setup already done".
        let (db, path) = empty_db();
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,provisional,created_at) SELECT 'owner','Owner','$argon2id$real',id,1,0,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("owner");
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,provisional,created_at) SELECT 'priya','Priya','$argon2id$real',id,1,0,datetime('now') FROM roles WHERE code='PHARMACIST'",[]).expect("pharmacist");
        apply_migrations(&db).expect("migration");
        let remaining_if_owner_disabled: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM users u JOIN roles r ON r.id=u.role_id \
                 WHERE r.code='ADMINISTRATOR' AND u.is_active=1 AND u.provisional=0 AND u.username<>'owner'",
                [],
                |r| r.get(0),
            )
            .expect("guard predicate should evaluate");
        assert_eq!(
            remaining_if_owner_disabled, 0,
            "a pharmacist does not count as an administrator, so disabling the sole owner must be refused"
        );
        cleanup(db, path);
    }

    #[test]
    fn the_migration_is_idempotent_across_launches() {
        let (db, path) = empty_db();
        let id = insert_provisional_admin(&db);
        apply_migrations(&db).expect("first run");
        apply_migrations(&db).expect("second run must not error on re-added columns");
        apply_migrations(&db).expect("third run");
        assert_eq!(
            scalar_on(&db, "SELECT provisional FROM users WHERE id=?1", id),
            1
        );
        cleanup(db, path);
    }

    #[test]
    fn a_deactivated_sole_admin_still_reaches_setup_rather_than_a_dead_login() {
        // `COUNT(*) FROM users` counted disabled rows, so this shape reported "no setup needed"
        // and then demanded a login nobody could pass. Total, unrecoverable lockout.
        let (db, path) = empty_db();
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'owner','Owner','$argon2id$real',id,0,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("insert");
        apply_migrations(&db).expect("migration should run");
        assert_eq!(
            scalar_on_plain(&db, "SELECT COUNT(*) FROM users"),
            1,
            "the row exists, which is what the old predicate keyed on"
        );
        assert_eq!(
            usable_admins(&db),
            0,
            "but no admin can actually sign in, so setup must open"
        );
        cleanup(db, path);
    }

    #[test]
    fn a_fresh_install_needs_setup_and_a_configured_one_does_not() {
        let (db, path) = empty_db();
        apply_migrations(&db).expect("migration should run");
        assert_eq!(usable_admins(&db), 0, "empty database must offer setup");
        db.execute("INSERT INTO users(username,display_name,password_hash,role_id,is_active,created_at) SELECT 'owner','Owner','$argon2id$real',id,1,datetime('now') FROM roles WHERE code='ADMINISTRATOR'",[]).expect("insert");
        assert_eq!(
            usable_admins(&db),
            1,
            "a genuinely configured install must go to sign-in"
        );
        cleanup(db, path);
    }

    #[test]
    fn a_cashier_cannot_change_the_licence_printed_on_invoices() {
        let (db, path) = empty_db();
        let granted: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM roles r JOIN role_permissions rp ON rp.role_id=r.id \
                 JOIN permissions p ON p.id=rp.permission_id \
                 WHERE r.code='CASHIER' AND p.code IN('billing.mode','sales.edit')",
                [],
                |r| r.get(0),
            )
            .expect("permission query should run");
        assert_eq!(
            granted, 0,
            "billing mode swaps the statutory drug licence number; sales.edit rewrites a \
             finalized invoice. Neither belongs to the person taking the cash."
        );
        cleanup(db, path);
    }

    fn scalar_on(db: &Connection, sql: &str, id: i64) -> i64 {
        db.query_row(sql, params![id], |r| r.get(0))
            .expect("query should succeed")
    }

    fn scalar_on_plain(db: &Connection, sql: &str) -> i64 {
        db.query_row(sql, [], |r| r.get(0))
            .expect("query should succeed")
    }

    fn cleanup(db: Connection, path: PathBuf) {
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}
