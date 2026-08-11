    use super::{
        create_product_inner, finalize_sale_inner, post_purchase_inner,
        process_sale_return_inner, record_customer_payment_inner, search_products_inner,
        update_product_inner, update_sale_inner, AppState, NewProduct, PurchaseItemRequest,
        PurchaseRequest, SaleItemRequest, SaleRequest, SaleReturnItemRequest, SaleReturnRequest,
        Session,
    };
    use chrono::{Duration, Local, Utc};
    use rusqlite::params;
    use std::{collections::HashMap, sync::Arc, sync::Mutex};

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
        let found = search_products_inner(&state, &token, "Test RS-1").expect("search should run");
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
        let found = search_products_inner(&state, &token, "Test OLD-1").expect("search should run");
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
        let found = search_products_inner(&state, &token, "Test FEFO").expect("search should run");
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
        let next = search_products_inner(&state, &token, "Test FEFO").expect("search should run");
        assert_eq!(
            next[0].batch_number.as_deref(),
            Some("FEFO-MID"),
            "the pick must roll forward once the nearest batch is empty"
        );
        assert_eq!(next[0].total_stock, 10.0);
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
}
