"""One-time, idempotent importer for Vyapar .vyp SQLite backups."""

from __future__ import annotations

import argparse
import sqlite3
from collections import defaultdict
from datetime import date, datetime
from pathlib import Path


def paise(value: object) -> int:
    return max(0, round(float(value or 0) * 100))


def normalized_unit(name: object, short_name: object) -> str:
    raw = str(short_name or name or "PIECE").strip().upper()
    aliases = {
        "BTL": "BOTTLE",
        "PCS": "PIECE",
        "NOS": "PIECE",
        "TBS": "TABLET",
        "PAC": "PACK",
        "CTN": "CARTON",
        "GM": "GRAM",
        "KG": "KILOGRAM",
        "LTR": "LITRE",
        "ML": "MILLILITRE",
    }
    return aliases.get(raw, raw or "PIECE")


def expiry_value(value: object) -> tuple[str, bool]:
    text = str(value or "").strip()[:10]
    if not text:
        return "2099-12-31", True
    try:
        return date.fromisoformat(text).isoformat(), False
    except ValueError:
        return "2099-12-31", True


def batch_plan(item: sqlite3.Row, rows: list[sqlite3.Row]) -> list[dict[str, object]]:
    grouped: dict[str, dict[str, object]] = {}
    for row in rows:
        number = str(row["ist_batch_number"] or "").strip() or f"VYP-{item['item_id']:05d}"
        expiry, missing = expiry_value(row["ist_expiry_date"])
        current = grouped.setdefault(
            number,
            {"number": number, "quantity": 0.0, "mrp": 0.0, "expiry": expiry, "missing": missing},
        )
        current["quantity"] = float(current["quantity"]) + float(row["ist_current_quantity"] or 0)
        current["mrp"] = max(float(current["mrp"]), float(row["ist_mrp"] or 0))
        if not missing and (bool(current["missing"]) or expiry > str(current["expiry"])):
            current["expiry"] = expiry
            current["missing"] = False

    if not grouped:
        grouped[f"VYP-{item['item_id']:05d}"] = {
            "number": f"VYP-{item['item_id']:05d}",
            "quantity": 0.0,
            "mrp": 0.0,
            "expiry": "2099-12-31",
            "missing": True,
        }

    batches = list(grouped.values())
    target = max(0.0, float(item["item_stock_quantity"] or 0))
    for batch in batches:
        batch["quantity"] = max(0.0, float(batch["quantity"]))
    allocated = sum(float(batch["quantity"]) for batch in batches)
    if allocated > target and allocated > 0:
        ratio = target / allocated
        for batch in batches:
            batch["quantity"] = float(batch["quantity"]) * ratio
    elif allocated < target:
        preferred = max(batches, key=lambda batch: (not bool(batch["missing"]), str(batch["expiry"])))
        preferred["quantity"] = float(preferred["quantity"]) + target - allocated

    sale_paise = paise(item["item_sale_unit_price"])
    item_mrp_paise = paise(item["item_mrp"])
    today = date.today().isoformat()
    for batch in batches:
        quantity = round(float(batch["quantity"]), 3)
        batch["quantity"] = quantity
        batch["mrp_paise"] = max(sale_paise, item_mrp_paise, paise(batch["mrp"]))
        if quantity <= 0:
            batch["status"] = "EXHAUSTED"
        elif bool(batch["missing"]):
            batch["status"] = "QUARANTINED"
        elif str(batch["expiry"]) < today:
            batch["status"] = "EXPIRED"
        else:
            batch["status"] = "ACTIVE"
    return batches


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()

    source = sqlite3.connect(f"file:{args.source.as_posix()}?mode=ro", uri=True)
    source.row_factory = sqlite3.Row
    items = source.execute(
        """SELECT i.*,u.unit_name,u.unit_short_name,COALESCE(t.tax_rate,0) tax_rate
           FROM kb_items i
           LEFT JOIN kb_item_units u ON u.unit_id=i.base_unit_id
           LEFT JOIN kb_tax_code t ON t.tax_code_id=i.item_tax_id
           WHERE i.item_is_active=1 ORDER BY i.item_id"""
    ).fetchall()
    parties = source.execute(
        "SELECT * FROM kb_names WHERE name_type=1 AND name_is_active=1 ORDER BY name_id"
    ).fetchall()
    tracking: dict[int, list[sqlite3.Row]] = defaultdict(list)
    for row in source.execute("SELECT * FROM kb_item_stock_tracking ORDER BY ist_item_id,ist_id"):
        tracking[int(row["ist_item_id"])].append(row)

    planned_batches = sum(len(batch_plan(item, tracking[int(item["item_id"])])) for item in items)
    quarantined = sum(
        1
        for item in items
        for batch in batch_plan(item, tracking[int(item["item_id"])])
        if batch["status"] == "QUARANTINED"
    )
    print(f"Plan: {len(items)} items, {planned_batches} batches, {len(parties)} customers")
    print(f"Safety: {quarantined} batches quarantined because expiry is missing")
    if not args.apply:
        print("Dry run only; pass --apply to import.")
        return

    destination = sqlite3.connect(args.destination)
    destination.row_factory = sqlite3.Row
    destination.execute("PRAGMA foreign_keys=ON")
    backup_dir = args.destination.parent / "backups"
    backup_dir.mkdir(parents=True, exist_ok=True)
    backup_path = (
        backup_dir / f"medflow.pre-vyapar-{datetime.now().strftime('%Y%m%d-%H%M%S')}.sqlite3"
    ).resolve()
    backup = sqlite3.connect(backup_path)
    destination.backup(backup)
    backup.close()
    destination.execute(
        """INSERT INTO backup_history(file_name,file_path,size_bytes,status,created_by,created_at)
           VALUES(?,?,?,'VERIFIED',NULL,datetime('now'))""",
        (backup_path.name, str(backup_path), backup_path.stat().st_size),
    )
    destination.commit()

    imported_products = imported_batches = imported_customers = 0
    skipped_products = skipped_customers = 0
    try:
        destination.execute("BEGIN IMMEDIATE")
        for item in items:
            sku = f"VYP-{int(item['item_id']):05d}"
            if destination.execute("SELECT 1 FROM products WHERE sku=?", (sku,)).fetchone():
                skipped_products += 1
                continue
            destination.execute(
                """INSERT INTO products
                   (sku,name,generic_name,manufacturer,barcode,hsn_code,tax_rate,unit,
                    prescription_required,min_stock,is_active,created_at)
                   VALUES(?,?,?,?,NULL,?,?,?,?,?,?,?)""",
                (
                    sku,
                    str(item["item_name"] or "").strip(),
                    "",
                    "",
                    str(item["item_hsn_sac_code"] or "").strip(),
                    max(0.0, float(item["tax_rate"] or 0)),
                    normalized_unit(item["unit_name"], item["unit_short_name"]),
                    0,
                    max(0.0, float(item["item_min_stock_quantity"] or 0)),
                    1,
                    str(item["item_date_created"] or datetime.now().isoformat()),
                ),
            )
            product_id = destination.execute("SELECT last_insert_rowid()").fetchone()[0]
            imported_products += 1
            sale_paise = paise(item["item_sale_unit_price"])
            for batch in batch_plan(item, tracking[int(item["item_id"])]):
                destination.execute(
                    """INSERT INTO batches
                       (product_id,batch_number,expiry_date,current_stock,mrp_paise,
                        selling_price_paise,status,created_at)
                       VALUES(?,?,?,?,?,?,?,datetime('now'))""",
                    (
                        product_id,
                        batch["number"],
                        batch["expiry"],
                        batch["quantity"],
                        batch["mrp_paise"],
                        sale_paise,
                        batch["status"],
                    ),
                )
                batch_id = destination.execute("SELECT last_insert_rowid()").fetchone()[0]
                destination.execute(
                    """INSERT INTO stock_movements
                       (product_id,batch_id,movement_type,quantity,source_type,source_id,reason,created_at)
                       VALUES(?,?, 'OPENING',?,'VYAPAR_IMPORT',?,'Imported from Vyapar backup',datetime('now'))""",
                    (product_id, batch_id, batch["quantity"], f"{item['item_id']}:{batch['number']}"),
                )
                imported_batches += 1

        for party in parties:
            code = f"VYP-C-{int(party['name_id']):05d}"
            if destination.execute("SELECT 1 FROM customers WHERE code=?", (code,)).fetchone():
                skipped_customers += 1
                continue
            outstanding = paise(party["amount"])
            configured_limit = paise(party["credit_limit"]) if int(party["credit_limit_enabled"] or 0) else 0
            credit_limit = max(configured_limit, outstanding)
            destination.execute(
                """INSERT INTO customers
                   (code,name,phone,address,credit_limit_paise,outstanding_paise,is_active,created_at)
                   VALUES(?,?,?,?,?,?,1,?)""",
                (
                    code,
                    str(party["full_name"] or "").strip(),
                    str(party["phone_number"] or "").strip(),
                    str(party["address"] or "").strip(),
                    credit_limit,
                    outstanding,
                    str(party["date_created"] or datetime.now().isoformat()),
                ),
            )
            customer_id = destination.execute("SELECT last_insert_rowid()").fetchone()[0]
            if outstanding:
                destination.execute(
                    """INSERT INTO customer_ledger_entries
                       (customer_id,entry_type,amount_paise,reference,notes,created_at)
                       VALUES(?,'OPENING_BALANCE',?,'VYAPAR_IMPORT','Opening balance imported from Vyapar',datetime('now'))""",
                    (customer_id, outstanding),
                )
            imported_customers += 1

        destination.execute(
            """INSERT INTO audit_logs(action,entity_type,entity_id,details,created_at)
               VALUES('VYAPAR_IMPORT','DATABASE','-',?,datetime('now'))""",
            (
                f"Imported {imported_products} products, {imported_batches} batches and "
                f"{imported_customers} customers; skipped {skipped_products} products and "
                f"{skipped_customers} customers already present",
            ),
        )
        destination.commit()
    except Exception:
        destination.rollback()
        raise
    finally:
        destination.close()
        source.close()

    print(f"Backup: {backup_path}")
    print(
        f"Imported: {imported_products} products, {imported_batches} batches, "
        f"{imported_customers} customers"
    )
    print(f"Skipped existing: {skipped_products} products, {skipped_customers} customers")


if __name__ == "__main__":
    main()
