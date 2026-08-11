"""
Migration rehearsal — split_batches_by_channel + channel column additions.

Run this ONCE against a COPY of the live database before deploying the new
build. It exercises the same migration that the Rust code will run on first
launch, and prints a pass/fail summary you can check without opening the app.

Usage:
    python scripts/migration_rehearsal.py <path-to-copy-of-live.sqlite>

Typical live DB location (Windows):
    %LOCALAPPDATA%\com.medflow.app\medflow.sqlite
    %APPDATA%\com.medflow.app\medflow.sqlite

Copy it first — this script does NOT modify the original:
    copy "%LOCALAPPDATA%\com.medflow.app\medflow.sqlite" rehearsal.sqlite
    python scripts/migration_rehearsal.py rehearsal.sqlite
"""

import sqlite3
import sys
import shutil
import os

CHANNEL_CHECK = ("RETAIL", "WHOLESALE")


def fail(msg: str) -> None:
    print(f"  FAIL  {msg}")
    sys.exit(1)


def ok(msg: str) -> None:
    print(f"  OK    {msg}")


def column_exists(cur: sqlite3.Cursor, table: str, column: str) -> bool:
    cur.execute(f"PRAGMA table_info({table})")
    return any(row[1] == column for row in cur.fetchall())


def main() -> None:
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(1)

    src = sys.argv[1]
    if not os.path.exists(src):
        fail(f"Database not found: {src}")

    # Work on a second copy so the rehearsal itself is non-destructive
    work = src + ".rehearsal"
    shutil.copy2(src, work)
    print(f"Working copy: {work}")

    con = sqlite3.connect(work)
    cur = con.cursor()

    # ── Pre-migration checks ────────────────────────────────────────────────
    print("\n[1] Pre-migration snapshot")
    cur.execute("SELECT COUNT(*) FROM batches")
    batch_count_before = cur.fetchone()[0]
    ok(f"batches before: {batch_count_before}")

    cur.execute("SELECT COUNT(*) FROM sales")
    sale_count = cur.fetchone()[0]
    ok(f"sales: {sale_count}")

    cur.execute("SELECT COUNT(*) FROM sale_items")
    sale_items_count = cur.fetchone()[0]
    ok(f"sale_items: {sale_items_count}")

    already_migrated = column_exists(cur, "batches", "channel")
    if already_migrated:
        print("  INFO  batches.channel already exists — checking post-migration state")
    else:
        print("  INFO  batches.channel missing — simulating split_batches_by_channel")

    # ── Simulate the migration ──────────────────────────────────────────────
    if not already_migrated:
        print("\n[2] Running split_batches_by_channel simulation")
        con.execute("PRAGMA foreign_keys=OFF")
        con.execute("BEGIN")
        con.execute("""
            CREATE TABLE batches_new(
                id INTEGER PRIMARY KEY,
                product_id INTEGER NOT NULL REFERENCES products(id),
                batch_number TEXT NOT NULL,
                expiry_date TEXT,
                current_stock REAL NOT NULL DEFAULT 0,
                mrp_paise INTEGER NOT NULL DEFAULT 0,
                selling_price_paise INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'ACTIVE'
                    CHECK(status IN('ACTIVE','EXPIRED','QUARANTINED')),
                channel TEXT NOT NULL DEFAULT 'RETAIL'
                    CHECK(channel IN('RETAIL','WHOLESALE')),
                created_at TEXT NOT NULL,
                UNIQUE(product_id, batch_number, channel)
            )
        """)
        con.execute("""
            INSERT INTO batches_new
            SELECT id, product_id, batch_number, expiry_date,
                   current_stock, mrp_paise, selling_price_paise,
                   status, 'RETAIL', created_at
            FROM batches
        """)
        cur.execute("SELECT COUNT(*) FROM batches_new")
        batch_count_after = cur.fetchone()[0]
        if batch_count_after != batch_count_before:
            con.rollback()
            fail(f"Row count changed: {batch_count_before} → {batch_count_after}")

        # Foreign key check before committing
        cur.execute("PRAGMA foreign_key_check(batches_new)")
        fk_errors = cur.fetchall()
        if fk_errors:
            con.rollback()
            fail(f"Foreign key violations after migration: {fk_errors[:5]}")
        ok(f"foreign_key_check passed — {batch_count_after} rows migrated")

        con.execute("DROP TABLE batches")
        con.execute("ALTER TABLE batches_new RENAME TO batches")
        con.execute("COMMIT")
        con.execute("PRAGMA foreign_keys=ON")
        ok("table rebuilt and renamed")

    # ── Post-migration checks ───────────────────────────────────────────────
    print("\n[3] Post-migration integrity")

    if not column_exists(cur, "batches", "channel"):
        fail("batches.channel column not found after migration")
    ok("batches.channel column present")

    cur.execute("SELECT DISTINCT channel FROM batches")
    channels = {row[0] for row in cur.fetchall()}
    if not channels.issubset(CHANNEL_CHECK):
        fail(f"Unexpected channel values: {channels}")
    ok(f"all channel values valid: {channels}")

    # All sale_items still resolve to a batch
    cur.execute("""
        SELECT COUNT(*) FROM sale_items si
        WHERE NOT EXISTS (SELECT 1 FROM batches b WHERE b.id = si.batch_id)
    """)
    dangling = cur.fetchone()[0]
    if dangling:
        fail(f"{dangling} sale_items reference missing batch rows")
    ok("all sale_items → batches FK intact")

    # All purchase_items still resolve
    cur.execute("""
        SELECT COUNT(*) FROM purchase_items pi
        WHERE NOT EXISTS (SELECT 1 FROM batches b WHERE b.id = pi.batch_id)
    """)
    dangling = cur.fetchone()[0]
    if dangling:
        fail(f"{dangling} purchase_items reference missing batch rows")
    ok("all purchase_items → batches FK intact")

    # stock_movements still resolve
    cur.execute("""
        SELECT COUNT(*) FROM stock_movements sm
        WHERE sm.batch_id IS NOT NULL
          AND NOT EXISTS (SELECT 1 FROM batches b WHERE b.id = sm.batch_id)
    """)
    dangling = cur.fetchone()[0]
    if dangling:
        fail(f"{dangling} stock_movements reference missing batch rows")
    ok("all stock_movements → batches FK intact")

    con.close()
    os.remove(work)
    print(f"\n✓ Rehearsal passed — safe to deploy to the live database.\n")


if __name__ == "__main__":
    main()
