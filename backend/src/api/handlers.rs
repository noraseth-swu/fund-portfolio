use super::AppState;
use super::auth::AuthUser;
use crate::db::repository::Repository;
use crate::domain::{
    CalculationEngine, HoldingPosition, Platform, PlatformSummary, Transaction, TransactionType,
    UserSettings,
};
use crate::sync::SyncService;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct CreateTransactionPayload {
    pub proj_id: String,
    pub fund_abbr: Option<String>,
    pub platform: String,
    pub trans_type: String,
    pub trans_date: String, // YYYY-MM-DD
    pub units: Decimal,
    pub unit_price: Decimal,
    pub total_amount: Option<Decimal>,
    pub fee: Option<Decimal>,
    pub note: Option<String>,
    #[serde(default)]
    pub allow_duplicate: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
}

async fn build_migration_health_payload(pool: &crate::db::DbPool) -> (bool, serde_json::Value) {
    match crate::db::pending_startup_migrations(pool).await {
        Ok(pending_migrations) => {
            let migrations_ok = pending_migrations.is_empty();
            let payload = serde_json::json!({
                "status": if migrations_ok { "ok" } else { "degraded" },
                "service": "fund-portfolio-api",
                "migrations_ok": migrations_ok,
                "pending_migrations": pending_migrations,
                "timestamp": chrono::Utc::now().to_rfc3339()
            });
            (migrations_ok, payload)
        }
        Err(err) => {
            tracing::warn!("Health migration check failed: {}", err);
            let payload = serde_json::json!({
                "status": "degraded",
                "service": "fund-portfolio-api",
                "migrations_ok": false,
                "pending_migrations": [],
                "migration_check_error": "Migration status check failed",
                "timestamp": chrono::Utc::now().to_rfc3339()
            });
            (false, payload)
        }
    }
}

/// GET /api/health — คืน HTTP 200 เสมอเมื่อเซิร์ฟเวอร์ทำงานได้ (ใช้ status: "degraded" แทน 503 เพื่อไม่ให้ container depends_on ล่มทั้งเว็บ)
pub async fn health_check(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let (_ok, payload) = build_migration_health_payload(&state.pool).await;
    (StatusCode::OK, Json(payload))
}

/// GET /api/health/migrations — endpoint เฉพาะสำหรับตรวจสถานะ migration (คืน 503 หากยังค้างหรือตรวจสอบไม่ได้)
pub async fn migration_health_check(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let (ok, payload) = build_migration_health_payload(&state.pool).await;
    let status = if ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(payload))
}

/// GET /api/transaction-types — ส่งออกชุดคำพ้องประเภทธุรกรรมต้นฉบับให้ frontend
pub async fn get_transaction_types() -> impl IntoResponse {
    let val: serde_json::Value =
        serde_json::from_str(TransactionType::aliases_json()).unwrap_or_else(|_| serde_json::json!({}));
    Json(val)
}

/// GET /api/brokers
/// ดึง Master Data รายชื่อโบรกเกอร์ ตัวแทนจำหน่าย และ บลจ. จาก SEC
pub async fn get_brokers(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let list = Repository::get_all_brokers(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(list))
}

/// GET /api/portfolio
/// คำนวณสรุปพอร์ตการลงทุนเฉพาะของ user_id ที่ส่งมากับ Token (รวมทั้งกองทุนรวม หุ้น และ PVD Snapshot)
pub async fn get_portfolio(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let txs = Repository::get_all_transactions(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut nav_map = Repository::get_latest_nav_map(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // โหลดราคาหุ้นและอัตราแลกเปลี่ยนล่าสุดจาก stock_prices ก่อน เพื่อให้ CalculationEngine มีราคาตลาด THB ที่ถูกต้อง
    let mut price_map: HashMap<String, (Decimal, String, String)> = HashMap::new();
    if let Ok(stock_prices_rows) =
        sqlx::query("SELECT ticker, price, currency, quote_date FROM stock_prices")
            .fetch_all(&state.pool)
            .await
    {
        for row in stock_prices_rows {
            let t: String = row.get("ticker");
            let p_str: String = row.get("price");
            let c: String = row.get("currency");
            let qd: String = row.get("quote_date");
            if let Ok(p) = Decimal::from_str(&p_str) {
                price_map.insert(t, (p, c, qd));
            }
        }
    }

    // หากยังไม่เคยมีราคาหุ้นในตาราง stock_prices ให้ trigger sync ทันที
    if price_map.is_empty() {
        let _ = SyncService::sync_stock_prices(&state.pool).await;
        if let Ok(fresh_rows) =
            sqlx::query("SELECT ticker, price, currency, quote_date FROM stock_prices")
                .fetch_all(&state.pool)
                .await
        {
            for row in fresh_rows {
                let t: String = row.get("ticker");
                let p_str: String = row.get("price");
                let c: String = row.get("currency");
                let qd: String = row.get("quote_date");
                if let Ok(p) = Decimal::from_str(&p_str) {
                    price_map.insert(t, (p, c, qd));
                }
            }
        }
    }

    let usd_thb_rate = price_map
        .get("USDTHB")
        .or_else(|| price_map.get("THB=X"))
        .map(|(p, _, _)| *p)
        .unwrap_or_else(|| Decimal::from_str("34.00").unwrap());

    // นำราคาหุ้นต่างประเทศที่แปลงเป็น THB แล้วใส่ลงใน nav_map เพื่อให้ CalculationEngine คำนวณมูลค่าหุ้นได้แม่นยำ
    for (ticker, (price_usd, _, qd)) in &price_map {
        let price_thb = *price_usd * usd_thb_rate;
        nav_map.insert(
            ticker.clone(),
            (ticker.clone(), None, price_thb, Some(qd.clone())),
        );
        nav_map.insert(
            format!("{}:{}", ticker, ticker),
            (ticker.clone(), None, price_thb, Some(qd.clone())),
        );
    }

    // กรองเฉพาะรายการกองทุนรวมเพื่อส่งให้ CalculationEngine (คัดแยกหุ้น tx_stk_ ออก เพื่อป้องกันการคำนวณซ้ำซ้อน)
    let fund_txs: Vec<Transaction> = txs
        .into_iter()
        .filter(|t| !t.id.starts_with("tx_stk_"))
        .collect();

    let mut summary = CalculationEngine::calculate_portfolio(fund_txs, &nav_map);

    // รวมข้อมูลกองทุนสำรองเลี้ยงชีพ (PVD Latest Position Snapshot)
    if let Ok(pvd_positions) = Repository::get_pvd_positions(&state.pool, &auth.user_id).await {
        for pvd in pvd_positions {
            summary.total_cost += pvd.cost;
            summary.market_value += pvd.market_value;
            summary.total_unrealized_pl += pvd.unrealized_pl;

            let entry =
                summary
                    .platforms
                    .entry("KBANK_PVD".to_string())
                    .or_insert(PlatformSummary {
                        platform: "KBANK_PVD".to_string(),
                        total_cost: Decimal::ZERO,
                        market_value: Decimal::ZERO,
                        unrealized_pl: Decimal::ZERO,
                        unrealized_pl_pct: Decimal::ZERO,
                        realized_pl: Decimal::ZERO,
                        allocation_pct: Decimal::ZERO,
                    });
            entry.total_cost += pvd.cost;
            entry.market_value += pvd.market_value;
            entry.unrealized_pl += pvd.unrealized_pl;

            summary.holdings.push(HoldingPosition {
                proj_id: pvd.policy_code.clone(),
                fund_abbr: pvd.policy_code,
                fund_name_th: Some(pvd.policy_name),
                platform: "KBANK_PVD".to_string(),
                total_units: pvd.units,
                avg_cost: if pvd.units > Decimal::ZERO {
                    (pvd.cost / pvd.units).round_dp(4)
                } else {
                    Decimal::ZERO
                },
                total_cost: pvd.cost,
                current_nav: pvd.nav,
                nav_date: Some(pvd.as_of_date),
                asset_type: "PVD".to_string(),
                market_value: pvd.market_value,
                unrealized_pl: pvd.unrealized_pl,
                unrealized_pl_pct: pvd.unrealized_pl_pct,
                realized_pl: Decimal::ZERO,
                total_dividend: Decimal::ZERO,
                currency: None,
                price_foreign: None,
                avg_cost_foreign: None,
                exchange_rate: None,
            });
        }
    }

    // รวมข้อมูลหุ้นต่างประเทศ (US Stocks from stock_transactions)
    if let Ok(stock_rows) = sqlx::query(
        r#"
        SELECT ticker, company_name, platform, trans_type, trans_date, shares, price_usd, total_thb, fee_thb
        FROM stock_transactions
        WHERE user_id = ?1
        ORDER BY trans_date ASC
        "#
    )
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await
    {
        struct StockTracker {
            ticker: String,
            name: String,
            platform: String,
            shares: Decimal,
            cost_thb: Decimal,
            cost_usd: Decimal,
            last_price_usd: Decimal,
            last_date: String,
        }
        let mut trackers: HashMap<String, StockTracker> = HashMap::new();
        for row in stock_rows {
            let ticker: String = row.get("ticker");
            let name: String = row.get("company_name");
            let platform: String = row.get("platform");
            let trans_type: String = row.get("trans_type");
            let trans_date: String = row.get("trans_date");
            let shares: Decimal = Decimal::from_str(&row.get::<String, _>("shares")).unwrap_or(Decimal::ZERO);
            let price_usd: Decimal = Decimal::from_str(&row.get::<String, _>("price_usd")).unwrap_or(Decimal::ZERO);
            let total_thb: Decimal = Decimal::from_str(&row.get::<String, _>("total_thb")).unwrap_or(Decimal::ZERO);
            let fee_thb: Decimal = Decimal::from_str(&row.get::<String, _>("fee_thb")).unwrap_or(Decimal::ZERO);

            let entry = trackers.entry(ticker.clone()).or_insert_with(|| StockTracker {
                ticker: ticker.clone(),
                name: if name.is_empty() { ticker.clone() } else { name },
                platform: platform.clone(),
                shares: Decimal::ZERO,
                cost_thb: Decimal::ZERO,
                cost_usd: Decimal::ZERO,
                last_price_usd: price_usd,
                last_date: trans_date.clone(),
            });

            if trans_type.to_uppercase() == "BUY" {
                entry.shares += shares;
                entry.cost_thb += total_thb + fee_thb;
                entry.cost_usd += shares * price_usd;
            } else if trans_type.to_uppercase() == "SELL" && entry.shares > Decimal::ZERO {
                let avg_thb = entry.cost_thb / entry.shares;
                let avg_usd = entry.cost_usd / entry.shares;
                entry.shares -= shares;
                entry.cost_thb -= avg_thb * shares;
                entry.cost_usd -= avg_usd * shares;
            }
            entry.last_price_usd = price_usd;
            entry.last_date = trans_date;
        }

        for (_, st) in trackers {
            if st.shares > Decimal::ZERO {
                // หาราคาปัจจุบัน และวันที่ราคา จาก stock_prices (fallback เป็นราคาในรายการล่าสุด)
                let (current_price_usd, quote_date) = if let Some((p, _, d)) = price_map.get(&st.ticker) {
                    (*p, d.clone())
                } else {
                    (st.last_price_usd, st.last_date.clone())
                };

                // คำนวณราคาปัจจุบันและมูลค่าตลาดเป็นเงินบาท (THB)
                let current_price_thb = current_price_usd * usd_thb_rate;
                let market_val_thb = st.shares * current_price_thb;
                let unrealized_pl_thb = market_val_thb - st.cost_thb;
                let unrealized_pl_pct = if st.cost_thb > Decimal::ZERO {
                    ((unrealized_pl_thb / st.cost_thb) * Decimal::from(100)).round_dp(2)
                } else {
                    Decimal::ZERO
                };

                let avg_cost_usd = if st.shares > Decimal::ZERO {
                    (st.cost_usd / st.shares).round_dp(4)
                } else {
                    Decimal::ZERO
                };

                let avg_cost_thb = if st.shares > Decimal::ZERO {
                    (st.cost_thb / st.shares).round_dp(4)
                } else {
                    Decimal::ZERO
                };

                summary.total_cost += st.cost_thb;
                summary.market_value += market_val_thb;
                summary.total_unrealized_pl += unrealized_pl_thb;

                let entry = summary.platforms.entry(st.platform.clone()).or_insert(PlatformSummary {
                    platform: st.platform.clone(),
                    total_cost: Decimal::ZERO,
                    market_value: Decimal::ZERO,
                    unrealized_pl: Decimal::ZERO,
                    unrealized_pl_pct: Decimal::ZERO,
                    realized_pl: Decimal::ZERO,
                    allocation_pct: Decimal::ZERO,
                });
                entry.total_cost += st.cost_thb;
                entry.market_value += market_val_thb;
                entry.unrealized_pl += unrealized_pl_thb;

                summary.holdings.push(HoldingPosition {
                    proj_id: st.ticker.clone(),
                    fund_abbr: st.ticker.clone(),
                    fund_name_th: Some(format!("หุ้นสหรัฐฯ ({})", st.name)),
                    platform: st.platform,
                    total_units: st.shares.round_dp(4),
                    avg_cost: avg_cost_thb,
                    total_cost: st.cost_thb.round_dp(2),
                    current_nav: current_price_usd.round_dp(4),
                    nav_date: Some(quote_date),
                    asset_type: "STOCK".to_string(),
                    market_value: market_val_thb.round_dp(2),
                    unrealized_pl: unrealized_pl_thb.round_dp(2),
                    unrealized_pl_pct,
                    realized_pl: Decimal::ZERO,
                    total_dividend: Decimal::ZERO,
                    currency: Some("USD".to_string()),
                    price_foreign: Some(current_price_usd.round_dp(4)),
                    avg_cost_foreign: Some(avg_cost_usd),
                    exchange_rate: Some(usd_thb_rate.round_dp(4)),
                });
            }
        }
    }

    // คำนวณสัดส่วน % ภาพรวมใหม่
    if summary.total_cost > Decimal::ZERO {
        summary.total_unrealized_pl_pct =
            ((summary.total_unrealized_pl / summary.total_cost) * Decimal::from(100)).round_dp(2);
    }
    if summary.market_value > Decimal::ZERO {
        for plat in summary.platforms.values_mut() {
            plat.allocation_pct =
                ((plat.market_value / summary.market_value) * Decimal::from(100)).round_dp(2);
            if plat.total_cost > Decimal::ZERO {
                plat.unrealized_pl_pct =
                    ((plat.unrealized_pl / plat.total_cost) * Decimal::from(100)).round_dp(2);
            }
        }
    }

    Ok(Json(summary))
}

/// GET /api/transactions
/// ดึงประวัติธุรกรรมเฉพาะของ user_id
pub async fn get_transactions(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let txs = Repository::get_all_transactions(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(txs))
}

/// POST /api/transactions
/// บันทึกรายการ ซื้อ / ขาย / ปันผล ใหม่ ผูกกับ user_id
pub async fn create_transaction(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateTransactionPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let fee = payload.fee.unwrap_or(Decimal::ZERO);

    let trans_type = TransactionType::try_from_str(&payload.trans_type)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let total_amount = payload.total_amount.unwrap_or_else(|| {
        Transaction::compute_total_amount(&trans_type, payload.units, payload.unit_price, fee)
    });

    let base_key = Transaction::compute_idempotency_key(
        &auth.user_id,
        &payload.platform,
        &payload.proj_id,
        payload.fund_abbr.as_deref(),
        &payload.trans_date,
        trans_type.as_str(),
        &payload.units,
        &total_amount,
        payload.note.as_deref(),
    );
    let idempotency_key = if payload.allow_duplicate.unwrap_or(false) {
        format!("{}:dup:{}", base_key, Uuid::new_v4())
    } else {
        base_key
    };

    let tx = Transaction {
        id: Uuid::new_v4().to_string(),
        idempotency_key: Some(idempotency_key),
        proj_id: payload.proj_id,
        fund_abbr: payload.fund_abbr,
        platform: Platform::from_str(&payload.platform),
        trans_type,
        trans_date: payload.trans_date,
        units: payload.units,
        unit_price: payload.unit_price,
        total_amount,
        fee,
        note: payload.note,
    };

    let inserted = Repository::insert_transaction(&state.pool, &auth.user_id, &tx)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if !inserted {
        return Err((
            StatusCode::CONFLICT,
            serde_json::json!({
                "success": false,
                "inserted": false,
                "duplicate": true,
                "message": "Duplicate transaction detected"
            })
            .to_string(),
        ));
    }

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "success": true,
            "inserted": true,
            "transaction": tx
        })),
    ))
}

/// POST /api/transactions/batch
/// บันทึกรายการธุรกรรมหลายรายการพร้อมกัน (นำเข้าจากไฟล์ CSV หรือ Statement พร้อมระบบป้องกันซ้ำ)
pub async fn create_transactions_batch(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payloads): Json<Vec<CreateTransactionPayload>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut txs = Vec::with_capacity(payloads.len());

    for payload in payloads {
        let fee = payload.fee.unwrap_or(Decimal::ZERO);

        let trans_type = TransactionType::try_from_str(&payload.trans_type)
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

        let total_amount = payload.total_amount.unwrap_or_else(|| {
            Transaction::compute_total_amount(&trans_type, payload.units, payload.unit_price, fee)
        });

        let idempotency_key = Transaction::compute_idempotency_key(
            &auth.user_id,
            &payload.platform,
            &payload.proj_id,
            payload.fund_abbr.as_deref(),
            &payload.trans_date,
            trans_type.as_str(),
            &payload.units,
            &total_amount,
            payload.note.as_deref(),
        );

        txs.push(Transaction {
            id: Uuid::new_v4().to_string(),
            idempotency_key: Some(idempotency_key),
            proj_id: payload.proj_id,
            fund_abbr: payload.fund_abbr,
            platform: Platform::from_str(&payload.platform),
            trans_type,
            trans_date: payload.trans_date,
            units: payload.units,
            unit_price: payload.unit_price,
            total_amount,
            fee,
            note: payload.note,
        });
    }

    let (inserted_count, skipped_count) =
        Repository::insert_transactions_batch(&state.pool, &auth.user_id, &txs)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "success": true,
            "inserted_count": inserted_count,
            "skipped_count": skipped_count
        })),
    ))
}

/// PUT /api/transactions/:id
/// แก้ไขรายการธุรกรรม (เฉพาะรายการที่เป็นของ user_id นั้น)
pub async fn update_transaction(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<CreateTransactionPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let fee = payload.fee.unwrap_or(Decimal::ZERO);

    let trans_type = TransactionType::try_from_str(&payload.trans_type)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let total_amount = payload.total_amount.unwrap_or_else(|| {
        Transaction::compute_total_amount(&trans_type, payload.units, payload.unit_price, fee)
    });

    let resolved_proj_id = Repository::resolve_project_id(&state.pool, &payload.proj_id)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| payload.proj_id.clone());

    let idempotency_key = Transaction::compute_idempotency_key(
        &auth.user_id,
        &payload.platform,
        &resolved_proj_id,
        payload.fund_abbr.as_deref(),
        &payload.trans_date,
        trans_type.as_str(),
        &payload.units,
        &total_amount,
        payload.note.as_deref(),
    );

    let tx = Transaction {
        id: id.clone(),
        idempotency_key: Some(idempotency_key),
        proj_id: resolved_proj_id,
        fund_abbr: payload.fund_abbr,
        platform: Platform::from_str(&payload.platform),
        trans_type,
        trans_date: payload.trans_date,
        units: payload.units,
        unit_price: payload.unit_price,
        total_amount,
        fee,
        note: payload.note,
    };

    let updated = Repository::update_transaction(&state.pool, &auth.user_id, &id, &tx)
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("UNIQUE constraint failed") {
                (
                    StatusCode::CONFLICT,
                    "Updated transaction matches an existing duplicate transaction".to_string(),
                )
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, msg)
            }
        })?;

    if updated {
        Ok(Json(serde_json::json!({
            "success": true,
            "message": "Transaction updated",
            "transaction": tx
        })))
    } else {
        Err((StatusCode::NOT_FOUND, "Transaction not found".to_string()))
    }
}

/// DELETE /api/transactions/:id
/// ลบรายการธุรกรรม (เฉพาะรายการที่เป็นของ user_id นั้น)
pub async fn delete_transaction(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let deleted = Repository::delete_transaction(&state.pool, &auth.user_id, &id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if deleted {
        Ok(Json(
            serde_json::json!({ "success": true, "message": "Transaction deleted" }),
        ))
    } else {
        Err((StatusCode::NOT_FOUND, "Transaction not found".to_string()))
    }
}

#[derive(Debug, Deserialize)]
pub struct BulkDeletePayload {
    pub ids: Vec<String>,
}

/// POST /api/transactions/bulk-delete
/// ลบรายการธุรกรรมหลายรายการพร้อมกันในคราวเดียว
pub async fn bulk_delete_transactions(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<BulkDeletePayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let count = Repository::delete_transactions_bulk(&state.pool, &auth.user_id, &payload.ids)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "success": true,
        "deleted_count": count,
        "message": format!("Deleted {} transactions", count)
    })))
}

/// GET /api/funds/search?q=...
/// ค้นหารายชื่อกองทุนจากฐานข้อมูลภายใน (Public/Global catalog)
pub async fn search_funds(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SearchQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let q = query.q.unwrap_or_default();
    let limit = query.limit.unwrap_or(20);

    let results = Repository::search_funds(&state.pool, &q, limit)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(results))
}

/// POST /api/funds/sync
/// Trigger การดึงราคา NAV ล่าสุดจาก SEC API และราคาหุ้นสหรัฐฯ / อัตราแลกเปลี่ยนจาก Yahoo Finance ทันที
pub async fn trigger_sync(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let count = SyncService::sync_held_funds(&state.pool, &state.api_key)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let stock_count = SyncService::sync_stock_prices(&state.pool)
        .await
        .unwrap_or(0);

    let latest_fund_date =
        sqlx::query_scalar::<_, String>("SELECT MAX(nav_date) FROM fund_nav_history")
            .fetch_optional(&state.pool)
            .await
            .unwrap_or(None);

    let latest_stock_date =
        sqlx::query_scalar::<_, String>("SELECT MAX(quote_date) FROM stock_prices")
            .fetch_optional(&state.pool)
            .await
            .unwrap_or(None);

    let latest_date = match (latest_fund_date, latest_stock_date) {
        (Some(f), Some(s)) => Some(std::cmp::max(f, s)),
        (Some(f), None) => Some(f),
        (None, Some(s)) => Some(s),
        (None, None) => None,
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "updated_funds_count": count + stock_count,
        "latest_nav_date": latest_date
    })))
}

#[derive(Debug, Deserialize)]
pub struct ParseStatementRequest {
    pub pdf_base64: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ParsedTransactionItem {
    pub trans_date: String,
    pub platform: String,
    pub fund_abbr: String,
    pub trans_type: String,
    pub units: f64,
    pub unit_price: f64,
    pub fee: f64,
    pub note: Option<String>,
}

/// POST /api/parse/statement
/// วิเคราะห์ไฟล์เอกสาร PDF หรือข้อความ Statement / ใบยืนยันรายการกองทุนรวมด้วย Gemini AI
pub async fn parse_statement(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
    Json(payload): Json<ParseStatementRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    // Fast-path: ใช้ Deterministic Parser ก่อนสำหรับ Historical Statement (KBank / TTB) โดยไม่ต้องใช้ Gemini Token
    if let Some(ref raw_text) = payload.text
        && let Some(parsed) =
            crate::api::statement_reconcile::parse_statement_deterministic(raw_text)
    {
        let active_txs: Vec<serde_json::Value> = parsed
            .transactions
            .into_iter()
            .filter(|tx| !tx.is_cancelled)
            .map(|tx| {
                serde_json::json!({
                    "trans_date": tx.trans_date,
                    "platform": tx.platform,
                    "fund_abbr": tx.fund_abbr,
                    "trans_type": tx.trans_type,
                    "units": tx.units,
                    "unit_price": tx.unit_price,
                    "fee": tx.fee,
                    "note": tx.note,
                })
            })
            .collect();
        return Ok(Json(serde_json::json!({
            "success": true,
            "count": active_txs.len(),
            "transactions": active_txs,
            "parser_mode": parsed.parser_mode,
        })));
    }

    if state.gemini_api_key.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "GEMINI_API_KEY is not configured on the server. Please add it to your backend/.env file.".to_string(),
        ));
    }

    let client = reqwest::Client::new();
    let model =
        std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-flash-latest".to_string());
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        model
    );

    let system_instructions = r#"Precision financial statement parser for Thai Mutual Funds (KBank, SCBAM, ttb, Dime!, InnovestX, Krungsri, BBLAM, etc.).
Extract all mutual fund transactions (subscription/buy, redemption/sell, dividend, switching).
RULES:
1. fund_abbr: COMPLETE fund name or ticker. Never truncate. Preserve exact unitholder share class suffixes (e.g. 'SCBS&P500E', 'NDQ(E)', 'SCBNDQ(E)', 'K-FIXEDPLUS-A', 'ES-USTECH').
2. platform: The asset management company (AMC) or distributing broker (e.g. 'SCB' for บลจ. ไทยพาณิชย์ / SCBAM, 'KBANK' for บลจ. กสิกรไทย, 'TTB' for TTB / Eastspring, 'DIME' for Dime!).
   CRITICAL: 'ผู้ดูแลผลประโยชน์ / Fund Supervisor / Custodian' is merely the custodian bank, NOT the platform! For example, if a statement is issued by SCB Asset Management (บลจ. ไทยพาณิชย์), the platform MUST strictly be 'SCB', even if 'ผู้ดูแลผลประโยชน์' is ธนาคารกสิกรไทย (KBank).
3. trans_type: 'BUY', 'SELL', or 'DIVIDEND' (SUBSCRIPTION=BUY, REDEMPTION=SELL, SWITCH IN=BUY, SWITCH OUT=SELL).
4. trans_date: 'YYYY-MM-DD' (convert Buddhist Era 25xx to CE 20xx e.g. 2567->2024).
5. note: Only short transaction ref or empty string.

OUTPUT FORMAT:
Return a JSON 2D array of rows conforming strictly to:
[
  [trans_date: string, platform: string, fund_abbr: string, trans_type: string, units: number, unit_price: number, fee: number, note: string]
]
Return empty array [] if no transactions found."#;

    let mut parts = Vec::new();

    if let Some(pdf_b64) = payload.pdf_base64
        && !pdf_b64.trim().is_empty()
    {
        parts.push(serde_json::json!({
            "inlineData": {
                "mimeType": "application/pdf",
                "data": pdf_b64.trim()
            }
        }));
    }

    if let Some(t) = payload.text
        && !t.trim().is_empty()
    {
        parts.push(serde_json::json!({
            "text": t.trim()
        }));
    }

    let request_body = serde_json::json!({
        "systemInstruction": {
            "parts": [{
                "text": system_instructions
            }]
        },
        "contents": [{
            "parts": parts
        }],
        "generationConfig": {
            "responseMimeType": "application/json",
            "thinkingConfig": {
                "thinkingBudget": 0
            }
        }
    });

    let res = client
        .post(&url)
        .header("x-goog-api-key", &state.gemini_api_key)
        .json(&request_body)
        .send()
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to call Gemini API: {}", e),
            )
        })?;

    if !res.status().is_success() {
        let err_text = res.text().await.unwrap_or_default();
        return Err((
            StatusCode::BAD_GATEWAY,
            format!("Gemini API error: {}", err_text),
        ));
    }

    let resp_json: serde_json::Value = res.json().await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to parse Gemini response: {}", e),
        )
    })?;

    let candidate_text = resp_json["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "No response generated by Gemini".to_string(),
            )
        })?;

    // Deserialise candidate JSON: First try compact 2D array, then fallback to Vec<ParsedTransactionItem> or { transactions: ... }
    let parsed: Vec<ParsedTransactionItem> = if let Ok(rows) =
        serde_json::from_str::<Vec<Vec<serde_json::Value>>>(candidate_text)
    {
        rows.into_iter()
            .filter_map(|row| {
                if row.len() >= 6 {
                    let date = row
                        .first()
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let mut platform = row
                        .get(1)
                        .and_then(|v| v.as_str())
                        .unwrap_or("OTHER")
                        .to_string();
                    let fund_abbr = row
                        .get(2)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();

                    // Sanity check: prevent custodian bank (e.g. KBank as fund supervisor) from overriding SCB/TTB platform
                    let upper_fund = fund_abbr.to_uppercase();
                    if (upper_fund.starts_with("SCB")
                        || upper_fund.starts_with("SP500E")
                        || upper_fund.starts_with("NDQ("))
                        && platform == "KBANK"
                    {
                        platform = "SCB".to_string();
                    } else if (upper_fund.starts_with("ES-")
                        || upper_fund.starts_with("TMB")
                        || upper_fund.starts_with("TTB"))
                        && platform == "KBANK"
                    {
                        platform = "TTB".to_string();
                    }
                    let trans_type = row
                        .get(3)
                        .and_then(|v| v.as_str())
                        .unwrap_or("BUY")
                        .to_string();
                    let units = row
                        .get(4)
                        .and_then(|v| {
                            v.as_f64()
                                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                        })
                        .unwrap_or(0.0);
                    let unit_price = row
                        .get(5)
                        .and_then(|v| {
                            v.as_f64()
                                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                        })
                        .unwrap_or(0.0);
                    let fee = row
                        .get(6)
                        .and_then(|v| {
                            v.as_f64()
                                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                        })
                        .unwrap_or(0.0);
                    let note = row.get(7).and_then(|v| v.as_str()).map(|s| s.to_string());

                    if !fund_abbr.trim().is_empty() {
                        Some(ParsedTransactionItem {
                            trans_date: date,
                            platform,
                            fund_abbr,
                            trans_type,
                            units,
                            unit_price,
                            fee,
                            note,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect()
    } else if let Ok(items) = serde_json::from_str::<Vec<ParsedTransactionItem>>(candidate_text) {
        items
    } else {
        #[derive(Deserialize)]
        struct Wrapper {
            transactions: Vec<ParsedTransactionItem>,
        }
        if let Ok(wrapper) = serde_json::from_str::<Wrapper>(candidate_text) {
            wrapper.transactions
        } else {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                format!(
                    "Failed to parse structured transactions from Gemini output: {}",
                    candidate_text
                ),
            ));
        }
    };

    let usage = resp_json.get("usageMetadata").map(|u| {
        let prompt_tokens = u
            .get("promptTokenCount")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let candidates_tokens = u
            .get("candidatesTokenCount")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let thoughts_tokens = u
            .get("thoughtsTokenCount")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let total_tokens = u
            .get("totalTokenCount")
            .and_then(|v| v.as_i64())
            .unwrap_or(prompt_tokens + candidates_tokens + thoughts_tokens);

        serde_json::json!({
            "prompt_tokens": prompt_tokens,
            "candidates_tokens": candidates_tokens,
            "thoughts_tokens": thoughts_tokens,
            "total_tokens": total_tokens,
        })
    });

    Ok(Json(serde_json::json!({
        "success": true,
        "count": parsed.len(),
        "transactions": parsed,
        "usage": usage,
    })))
}

#[derive(Debug, Deserialize, Serialize)]
pub struct UserSettingsPayload {
    pub gmail_account: Option<String>,
    pub gmail_app_password: Option<String>,
    pub dob_day: Option<String>,
    pub dob_month: Option<String>,
    pub dob_year_ce: Option<String>,
    pub dob_year_be: Option<String>,
    pub national_id_last5: Option<String>,
    pub custom_pdf_passwords: Option<String>,
    pub auto_sync_enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct TestEmailPayload {
    pub gmail_account: Option<String>,
    pub gmail_app_password: Option<String>,
}

/// GET /api/settings/profile
pub async fn get_user_settings(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut settings = Repository::get_user_settings(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Mask password in response for security
    if settings.gmail_app_password.is_some() {
        settings.gmail_app_password = Some("********".to_string());
    }

    Ok(Json(settings))
}

/// POST /api/settings/profile
pub async fn update_user_settings(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UserSettingsPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let settings = UserSettings {
        user_id: auth.user_id.clone(),
        gmail_account: payload.gmail_account,
        gmail_app_password: payload.gmail_app_password,
        dob_day: payload.dob_day,
        dob_month: payload.dob_month,
        dob_year_ce: payload.dob_year_ce,
        dob_year_be: payload.dob_year_be,
        national_id_last5: payload.national_id_last5,
        custom_pdf_passwords: payload.custom_pdf_passwords,
        auto_sync_enabled: payload.auto_sync_enabled.unwrap_or(false),
        last_sync_at: None,
    };

    Repository::upsert_user_settings(&state.pool, &settings)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut current = Repository::get_user_settings(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if current.gmail_app_password.is_some() {
        current.gmail_app_password = Some("********".to_string());
    }

    Ok(Json(current))
}

/// POST /api/email/test-connection
fn python_executable() -> &'static str {
    if cfg!(windows) { "python" } else { "python3" }
}

fn resolve_db_path() -> String {
    let db_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite:portfolio.db".to_string());
    let trimmed = db_url
        .strip_prefix("sqlite://")
        .or_else(|| db_url.strip_prefix("sqlite:"))
        .unwrap_or(&db_url);
    trimmed
        .split('?')
        .next()
        .unwrap_or("portfolio.db")
        .to_string()
}

fn user_sync_paths(user_id: &str) -> (String, String, String) {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(user_id.as_bytes());
    let digest = hasher.finalize();
    let hex_prefix: String = digest.iter().take(8).map(|b| format!("{:02x}", b)).collect();
    (
        format!("sync_progress_{}.json", hex_prefix),
        format!("sync_progress_{}.bin", hex_prefix),
        format!("email_sync_{}.log", hex_prefix),
    )
}

pub async fn test_email_connection(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<TestEmailPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let settings = Repository::get_user_settings(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let gmail = payload
        .gmail_account
        .or(settings.gmail_account)
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "กรุณากรอก Gmail Account".to_string(),
            )
        })?;

    let app_pwd = payload
        .gmail_app_password
        .filter(|p| p != "********" && !p.is_empty())
        .or(settings.gmail_app_password)
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "กรุณากรอก Gmail App Password".to_string(),
            )
        })?;

    let output = tokio::process::Command::new(python_executable())
        .args(["scripts/email_harvester.py", "--action", "test", "--gmail", &gmail])
        .env("HARVESTER_APP_PASSWORD", &app_pwd)
        .output()
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to spawn harvester: {e}"),
            )
        })?;

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    if let Ok(json_res) = serde_json::from_str::<serde_json::Value>(stdout_str.trim()) {
        Ok(Json(json_res))
    } else {
        let stderr_str = String::from_utf8_lossy(&output.stderr);
        Err((
            StatusCode::BAD_GATEWAY,
            format!("Error running email harvester: {stdout_str} {stderr_str}"),
        ))
    }
}

#[allow(dead_code)]
fn parse_proc_stat_is_alive(stat: &str) -> bool {
    let Some(close_paren_idx) = stat.rfind(')') else {
        return false;
    };
    let after_comm = stat[close_paren_idx + 1..].trim_start();
    let Some(state_char) = after_comm.chars().next() else {
        return false;
    };
    !matches!(state_char, 'Z' | 'X')
}

async fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        let out = tokio::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .await;
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout);
            return s.contains(&pid.to_string()) && !s.contains("No tasks");
        }
        false
    }
    #[cfg(not(windows))]
    {
        let stat_path = format!("/proc/{pid}/stat");
        match tokio::fs::read_to_string(&stat_path).await {
            Ok(stat) => parse_proc_stat_is_alive(&stat),
            Err(_) => false,
        }
    }
}

fn extract_last_error_line(log_tail: &[String]) -> Option<String> {
    log_tail
        .iter()
        .rev()
        .find(|line| {
            line.contains("[ERROR]")
                || line.contains("Traceback")
                || line.contains("DependencyError")
        })
        .map(|line| line.trim().to_string())
}

fn reconcile_progress_with_process_state(
    progress_val: &mut serde_json::Value,
    is_running: bool,
    log_tail: &[String],
) {
    let Some(obj) = progress_val.as_object_mut() else {
        return;
    };

    let file_is_running = obj
        .get("is_running")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let file_completed = obj
        .get("completed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let file_cancelled = obj
        .get("cancelled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if is_running {
        obj.insert("is_running".to_string(), serde_json::json!(true));
    } else if file_is_running {
        obj.insert("is_running".to_string(), serde_json::json!(false));
        if !file_completed {
            obj.insert("completed".to_string(), serde_json::json!(false));
            if !file_cancelled {
                obj.insert("failed".to_string(), serde_json::json!(true));
                let has_error_msg = obj
                    .get("error_message")
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                if !has_error_msg && let Some(err_line) = extract_last_error_line(log_tail) {
                    obj.insert("error_message".to_string(), serde_json::json!(err_line));
                }
            }
        }
    }

    if !log_tail.is_empty() {
        obj.insert("log_tail".to_string(), serde_json::json!(log_tail));
    }
}

fn decode_sync_progress_with_json_fallback(
    bin_bytes: &[u8],
    json_fallback: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let s = crate::codec::BinaryEnvelopeCodec::decode_sync_progress(bin_bytes)?;
    let mut broker: Option<String> = None;
    let mut email_index: Option<u32> = None;
    let mut total_emails = s.total_emails;

    // Extract [BROKER] [curr/total] from status_text if present e.g. "[TTB] [12/167]"
    if let Some(rest) = s.status_text.strip_prefix('[')
        && let Some((b_str, after_b)) = rest.split_once(']')
    {
        broker = Some(b_str.trim().to_string());
        if let Some(start_idx) = after_b.find('[')
            && let Some(end_idx) = after_b[start_idx..].find(']')
        {
            let counts = &after_b[start_idx + 1..start_idx + end_idx];
            if let Some((curr, tot)) = counts.split_once('/') {
                if let Ok(c) = curr.trim().parse::<u32>() {
                    email_index = Some(c);
                }
                if let Ok(t) = tot.trim().parse::<u32>() {
                    total_emails = t;
                }
            }
        }
    }

    let mut val = serde_json::json!({
        "is_running": s.is_running,
        "completed": s.completed,
        "cancelled": s.cancelled,
        "failed": false,
        "emails_scanned": s.emails_scanned,
        "total_emails": total_emails,
        "attachments_found": s.attachments_found,
        "new_tx_count": s.new_tx_count,
        "skipped_tx_count": s.skipped_tx_count,
        "transactions_inserted": s.new_tx_count,
        "transactions_skipped": s.skipped_tx_count,
        "status_text": s.status_text,
        "recent_logs": s.recent_logs,
        "codec": "binary_envelope_v1"
    });
    if let Some(b) = broker {
        val["broker"] = serde_json::json!(b);
    }
    if let Some(idx) = email_index {
        val["email_index"] = serde_json::json!(idx);
    }

    if let Some(json_obj) = json_fallback.and_then(|v| v.as_object())
        && let Some(val_obj) = val.as_object_mut()
    {
        if !val_obj.contains_key("broker")
            && let Some(b) = json_obj.get("broker").filter(|v| !v.is_null())
        {
            val_obj.insert("broker".to_string(), b.clone());
        }
        for key in [
            "broker_index",
            "total_brokers",
            "tokens_used",
            "error_message",
        ] {
            if let Some(v) = json_obj.get(key).filter(|v| !v.is_null()) {
                val_obj.insert(key.to_string(), v.clone());
            }
        }
        if !s.is_running
            && !s.completed
            && !s.cancelled
            && json_obj.get("failed").and_then(|v| v.as_bool()) == Some(true)
        {
            val_obj.insert("failed".to_string(), serde_json::json!(true));
        }
    }

    Ok(val)
}

/// POST /api/email/sync/start
/// สั่งเริ่มการสแกนอีเมลในโหมด Background Process (Async) พร้อมบันทึก PID
pub async fn start_email_sync(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut pid_guard = state.email_sync_pids.lock().await;

    if let Some(&pid) = pid_guard.get(&auth.user_id) {
        if is_pid_alive(pid).await {
            return Ok(Json(serde_json::json!({
                "already_running": true,
                "message": "การสแกนกำลังทำงานอยู่แล้ว",
                "pid": pid
            })));
        } else {
            pid_guard.remove(&auth.user_id);
        }
    }

    let settings = Repository::get_user_settings(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let gmail = settings.gmail_account.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "ยังไม่ได้ตั้งค่า Gmail Account ใน Settings".to_string(),
        )
    })?;
    let app_pwd = settings.gmail_app_password.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "ยังไม่ได้ตั้งค่า Gmail App Password ใน Settings".to_string(),
        )
    })?;

    let dob_day = settings.dob_day.unwrap_or_else(|| "01".to_string());
    let dob_month = settings.dob_month.unwrap_or_else(|| "01".to_string());
    let dob_year_ce = settings.dob_year_ce.unwrap_or_else(|| "1980".to_string());
    let dob_year_be = settings.dob_year_be.unwrap_or_else(|| "2523".to_string());
    let national_id_last5 = settings.national_id_last5.unwrap_or_default();

    let initial_progress = serde_json::json!({
        "is_running": true,
        "completed": false,
        "cancelled": false,
        "failed": false,
        "user_id": auth.user_id,
        "broker": "STARTING",
        "broker_index": 0,
        "total_brokers": 5,
        "email_index": 0,
        "total_emails": 0,
        "current_subject": "",
        "current_attachment": "",
        "emails_scanned": 0,
        "attachments_found": 0,
        "transactions_inserted": 0,
        "transactions_skipped": 0,
        "tokens_used": { "prompt_tokens": 0, "candidates_tokens": 0, "total_tokens": 0 },
        "status_text": "กำลังเริ่มต้นระบบและเชื่อมต่อ Gmail...",
        "started_at": chrono::Utc::now().with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap()).to_rfc3339(),
        "recent_logs": ["กำลังเริ่มต้นกระบวนการสแกนอีเมล..."]
    });
    let (progress_json_path, progress_bin_path, log_path) = user_sync_paths(&auth.user_id);
    let _ = tokio::fs::write(&progress_json_path, initial_progress.to_string()).await;
    let initial_bin =
        crate::codec::BinaryEnvelopeCodec::encode_sync_progress(&crate::codec::SyncProgressState {
            is_running: true,
            completed: false,
            cancelled: false,
            status_text: "กำลังเริ่มต้นระบบและเชื่อมต่อ Gmail...".to_string(),
            recent_logs: vec!["กำลังเริ่มต้นกระบวนการสแกนอีเมล...".to_string()],
            updated_at_unix_sec: chrono::Utc::now().timestamp(),
            ..Default::default()
        });
    let _ = tokio::fs::write(&progress_bin_path, &initial_bin).await;

    let db_path = resolve_db_path();
    let mut child = tokio::process::Command::new(python_executable())
        .args([
            "scripts/email_harvester.py",
            "--action",
            "sync",
            "--user-id",
            &auth.user_id,
            "--gmail",
            &gmail,
            "--db-path",
            &db_path,
            "--max-emails",
            "0",
            "--concurrency",
            "5",
        ])
        .env("HARVESTER_APP_PASSWORD", &app_pwd)
        .env("HARVESTER_GEMINI_API_KEY", &state.gemini_api_key)
        .env("HARVESTER_DOB_DAY", &dob_day)
        .env("HARVESTER_DOB_MONTH", &dob_month)
        .env("HARVESTER_DOB_YEAR_CE", &dob_year_ce)
        .env("HARVESTER_DOB_YEAR_BE", &dob_year_be)
        .env("HARVESTER_NATIONAL_ID_LAST5", &national_id_last5)
        .env("HARVESTER_PROGRESS_FILE", &progress_json_path)
        .env("HARVESTER_PROGRESS_BIN_FILE", &progress_bin_path)
        .env("HARVESTER_LOG_FILE", &log_path)
        .spawn()
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to spawn harvester: {e}"),
            )
        })?;

    let pid = child.id().unwrap_or(0);
    pid_guard.insert(auth.user_id.clone(), pid);
    drop(pid_guard);

    let state_clone = Arc::clone(&state);
    let uid_clone = auth.user_id.clone();
    tokio::spawn(async move {
        let exit_res = child.wait().await;
        tracing::info!(
            "[email_sync] Child process (PID {}, user {}) exited: {:?}",
            pid,
            uid_clone,
            exit_res
        );
        let mut guard = state_clone.email_sync_pids.lock().await;
        if guard.get(&uid_clone).copied() == Some(pid) {
            guard.remove(&uid_clone);
        }
    });

    Ok(Json(serde_json::json!({
        "started": true,
        "pid": pid,
        "message": "เริ่มการสแกนอีเมลเรียบร้อยแล้ว"
    })))
}

/// GET /api/email/sync/status
/// ตรวจสอบสถานะ ความคืบหน้า และ log ล่าสุดของการสแกนอีเมล
pub async fn get_email_sync_status(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut pid_guard = state.email_sync_pids.lock().await;
    let mut is_running = false;
    if let Some(&pid) = pid_guard.get(&auth.user_id) {
        if is_pid_alive(pid).await {
            is_running = true;
        } else {
            pid_guard.remove(&auth.user_id);
        }
    }

    let (progress_json_path, progress_bin_path, log_path) = user_sync_paths(&auth.user_id);
    let json_fallback_val =
        if let Ok(content) = tokio::fs::read_to_string(&progress_json_path).await {
            serde_json::from_str::<serde_json::Value>(&content).ok()
        } else {
            None
        };

    // Dual-Mode Reading: Prioritize fast Binary Envelope, fallback to JSON
    let mut progress_val = if let Ok(bin_bytes) = tokio::fs::read(&progress_bin_path).await {
        match decode_sync_progress_with_json_fallback(&bin_bytes, json_fallback_val.as_ref()) {
            Ok(val) => val,
            Err(e) => {
                tracing::warn!(
                    "[BinaryEnvelope] Failed to decode {} ({e}), trying JSON",
                    progress_bin_path
                );
                json_fallback_val.unwrap_or_else(|| serde_json::json!({}))
            }
        }
    } else if let Some(json_val) = json_fallback_val {
        json_val
    } else {
        serde_json::json!({
            "is_running": false,
            "completed": false,
            "failed": false,
            "status_text": "ยังไม่มีการสแกน"
        })
    };

    let tail_lines: Vec<String> =
        if let Ok(log_content) = tokio::fs::read_to_string(&log_path).await {
            let lines: Vec<&str> = log_content.lines().collect();
            lines
                .into_iter()
                .rev()
                .take(15)
                .rev()
                .map(|s| s.to_string())
                .collect()
        } else {
            Vec::new()
        };

    reconcile_progress_with_process_state(&mut progress_val, is_running, &tail_lines);

    Ok(Json(progress_val))
}

/// POST /api/email/sync/cancel
/// สั่งยกเลิก (Force Kill) กระบวนการสแกนอีเมลที่กำลังทำงานอยู่
pub async fn cancel_email_sync(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut pid_guard = state.email_sync_pids.lock().await;

    if let Some(pid) = pid_guard.remove(&auth.user_id) {
        tracing::warn!("[!] Cancelling email sync process with PID {}", pid);
        #[cfg(windows)]
        {
            let _ = tokio::process::Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .output()
                .await;
        }
        #[cfg(not(windows))]
        {
            let _ = tokio::process::Command::new("kill")
                .args(["-9", &pid.to_string()])
                .output()
                .await;
        }
    }

    let (progress_json_path, progress_bin_path, _) = user_sync_paths(&auth.user_id);
    let cancelled_status_text = "การสแกนถูกยกเลิกโดยผู้ใช้งาน";
    let cancelled_log_line = "🛑 การสแกนอีเมลถูกยกเลิกโดยผู้ใช้";

    let mut progress_val =
        if let Ok(content) = tokio::fs::read_to_string(&progress_json_path).await {
            serde_json::from_str::<serde_json::Value>(&content).unwrap_or(serde_json::json!({}))
        } else {
            serde_json::json!({})
        };

    if let Some(obj) = progress_val.as_object_mut() {
        obj.insert("is_running".to_string(), serde_json::json!(false));
        obj.insert("completed".to_string(), serde_json::json!(false));
        obj.insert("cancelled".to_string(), serde_json::json!(true));
        obj.insert("failed".to_string(), serde_json::json!(false));
        obj.insert(
            "status_text".to_string(),
            serde_json::json!(cancelled_status_text),
        );
        if let Some(logs) = obj.get_mut("recent_logs").and_then(|v| v.as_array_mut()) {
            logs.push(serde_json::json!(cancelled_log_line));
        } else {
            obj.insert(
                "recent_logs".to_string(),
                serde_json::json!([cancelled_log_line]),
            );
        }
    }
    let _ = tokio::fs::write(&progress_json_path, progress_val.to_string()).await;

    let mut bin_state = if let Ok(bin_bytes) = tokio::fs::read(&progress_bin_path).await {
        crate::codec::BinaryEnvelopeCodec::decode_sync_progress(&bin_bytes).unwrap_or_default()
    } else {
        crate::codec::SyncProgressState {
            emails_scanned: progress_val
                .get("emails_scanned")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            total_emails: progress_val
                .get("total_emails")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            attachments_found: progress_val
                .get("attachments_found")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            new_tx_count: progress_val
                .get("transactions_inserted")
                .or_else(|| progress_val.get("new_tx_count"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            skipped_tx_count: progress_val
                .get("transactions_skipped")
                .or_else(|| progress_val.get("skipped_tx_count"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32,
            ..Default::default()
        }
    };
    bin_state.is_running = false;
    bin_state.completed = false;
    bin_state.cancelled = true;
    bin_state.updated_at_unix_sec = chrono::Utc::now().timestamp();
    bin_state.status_text = cancelled_status_text.to_string();
    bin_state.recent_logs.push(cancelled_log_line.to_string());
    if bin_state.recent_logs.len() > 25 {
        let start = bin_state.recent_logs.len() - 25;
        bin_state.recent_logs = bin_state.recent_logs.split_off(start);
    }
    let bin_bytes = crate::codec::BinaryEnvelopeCodec::encode_sync_progress(&bin_state);
    let _ = tokio::fs::write(&progress_bin_path, &bin_bytes).await;

    Ok(Json(serde_json::json!({
        "cancelled": true,
        "message": "ยกเลิกการสแกนอีเมลเรียบร้อยแล้ว"
    })))
}

/// GET /api/email/sync/cache/stats
/// ดึงสถิติจำนวนอีเมลและไฟล์แนบที่เคยประมวลผลแล้วในแคช
pub async fn get_sync_cache_stats(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let stats = Repository::get_sync_cache_stats(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(stats))
}

#[derive(Debug, Deserialize)]
pub struct ResetCachePayload {
    pub broker: Option<String>,
    pub clear_attachments: Option<bool>,
    pub clear_pending: Option<bool>,
}

/// POST /api/email/sync/cache/reset
/// ล้างแคชประวัติการสแกนอีเมล (เพื่อให้ระบบสามารถสแกนอีเมลฉบับเก่าซ้ำใหม่ได้)
pub async fn reset_sync_cache(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ResetCachePayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let result = Repository::reset_sync_cache(
        &state.pool,
        &auth.user_id,
        payload.broker.as_deref(),
        payload.clear_attachments.unwrap_or(true),
        payload.clear_pending.unwrap_or(false),
    )
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(result))
}

#[derive(Debug, Deserialize)]
pub struct CacheListQuery {
    pub broker: Option<String>,
    pub limit: Option<i64>,
}

/// GET /api/email/sync/cache/list
/// ดึงรายการอีเมลในแคช
pub async fn list_cached_emails(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Query(query): Query<CacheListQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let list = Repository::list_cached_emails(
        &state.pool,
        &auth.user_id,
        query.broker.as_deref(),
        query.limit.unwrap_or(100),
    )
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(list))
}

/// DELETE /api/email/sync/cache/:message_id
/// ลบอีเมลฉบับเดียวออกจากแคช
pub async fn delete_cached_email(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(message_id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let deleted = Repository::delete_cached_email(&state.pool, &auth.user_id, &message_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({ "deleted": deleted })))
}

/// GET /api/email/sync/brokers
pub async fn get_email_brokers(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let brokers = Repository::get_email_broker_configs(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(brokers))
}

/// PUT /api/email/sync/brokers
pub async fn update_email_brokers(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(brokers): Json<Vec<crate::db::schema::EmailBrokerConfig>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    Repository::update_email_broker_configs(&state.pool, &brokers)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let updated = Repository::get_email_broker_configs(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(updated))
}

/// POST /api/email/sync/brokers/reset
pub async fn reset_email_brokers(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let reset = Repository::reset_email_broker_configs(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(reset))
}

/// POST /api/email/sync
pub async fn sync_email_statements(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let settings = Repository::get_user_settings(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let gmail = settings.gmail_account.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "ยังไม่ได้ตั้งค่า Gmail Account ใน Settings".to_string(),
        )
    })?;
    let app_pwd = settings.gmail_app_password.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "ยังไม่ได้ตั้งค่า Gmail App Password ใน Settings".to_string(),
        )
    })?;

    let dob_day = settings.dob_day.unwrap_or_else(|| "01".to_string());
    let dob_month = settings.dob_month.unwrap_or_else(|| "01".to_string());
    let dob_year_ce = settings.dob_year_ce.unwrap_or_else(|| "1980".to_string());
    let dob_year_be = settings.dob_year_be.unwrap_or_else(|| "2523".to_string());
    let national_id_last5 = settings.national_id_last5.unwrap_or_default();

    let db_path = resolve_db_path();
    let (progress_json_path, progress_bin_path, log_path) = user_sync_paths(&auth.user_id);
    let output = tokio::process::Command::new(python_executable())
        .args([
            "scripts/email_harvester.py",
            "--action",
            "sync",
            "--user-id",
            &auth.user_id,
            "--gmail",
            &gmail,
            "--db-path",
            &db_path,
            "--max-emails",
            "0", // 0 = Full sweep from oldest to newest with Checkpoint & Resume cache!
            "--concurrency",
            "5",
        ])
        .env("HARVESTER_APP_PASSWORD", &app_pwd)
        .env("HARVESTER_GEMINI_API_KEY", &state.gemini_api_key)
        .env("HARVESTER_DOB_DAY", &dob_day)
        .env("HARVESTER_DOB_MONTH", &dob_month)
        .env("HARVESTER_DOB_YEAR_CE", &dob_year_ce)
        .env("HARVESTER_DOB_YEAR_BE", &dob_year_be)
        .env("HARVESTER_NATIONAL_ID_LAST5", &national_id_last5)
        .env("HARVESTER_PROGRESS_FILE", &progress_json_path)
        .env("HARVESTER_PROGRESS_BIN_FILE", &progress_bin_path)
        .env("HARVESTER_LOG_FILE", &log_path)
        .output()
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to spawn harvester: {e}"),
            )
        })?;

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    if let Ok(json_res) = serde_json::from_str::<serde_json::Value>(stdout_str.trim()) {
        Ok(Json(json_res))
    } else {
        let stderr_str = String::from_utf8_lossy(&output.stderr);
        Err((
            StatusCode::BAD_GATEWAY,
            format!("Error running email sync: {stdout_str} {stderr_str}"),
        ))
    }
}

// ==========================================
// Staged Import (Review Before Commit) APIs
// ==========================================

#[derive(Debug, Deserialize)]
pub struct NavByDateQuery {
    pub proj_id: String,
    pub date: String,
    pub fund_abbr: Option<String>,
}

static SEC_ON_DEMAND_COOLDOWN: std::sync::LazyLock<
    tokio::sync::Mutex<HashMap<String, std::time::Instant>>,
> = std::sync::LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

fn should_refresh_nav_from_sec(
    has_local_data: bool,
    is_exact_match: bool,
    target_bound: &str,
    max_db_date: Option<&str>,
    cooldown_elapsed: bool,
) -> bool {
    if !has_local_data {
        return true;
    }
    if is_exact_match || !cooldown_elapsed {
        return false;
    }
    match max_db_date {
        Some(max_dt) => target_bound > max_dt,
        None => true,
    }
}

async fn resolve_sec_proj_id_for_nav(pool: &crate::db::DbPool, raw_id: &str) -> String {
    let trimmed = raw_id.trim();
    if let Ok(Some(pid)) = sqlx::query_scalar::<_, String>(
        "SELECT proj_id FROM fund_aliases WHERE UPPER(alias) = UPPER(?1) LIMIT 1",
    )
    .bind(trimmed)
    .fetch_optional(pool)
    .await
    {
        return pid;
    }

    if let Ok(Some(row)) = sqlx::query(
        "SELECT proj_id FROM funds WHERE UPPER(proj_abbr_name) = UPPER(?1) OR proj_id = ?1 LIMIT 1",
    )
    .bind(trimmed)
    .fetch_optional(pool)
    .await
    {
        return row.get::<String, _>("proj_id");
    }

    trimmed.to_string()
}

async fn maybe_refresh_nav_from_sec(
    state: &AppState,
    raw_proj_id: &str,
    has_local_data: bool,
    is_exact_match: bool,
    target_bound: &str,
) -> Option<String> {
    if state.api_key.is_empty() {
        return None;
    }

    let trimmed = raw_proj_id.trim();
    let sec_proj_id = resolve_sec_proj_id_for_nav(&state.pool, trimmed).await;

    let max_db_date: Option<String> =
        sqlx::query_scalar("SELECT MAX(nav_date) FROM fund_nav_history WHERE proj_id = ?1")
            .bind(&sec_proj_id)
            .fetch_optional(&state.pool)
            .await
            .ok()
            .flatten();

    let cooldown_elapsed = {
        let map = SEC_ON_DEMAND_COOLDOWN.lock().await;
        map.get(&sec_proj_id)
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(60))
    };

    if !should_refresh_nav_from_sec(
        has_local_data,
        is_exact_match,
        target_bound,
        max_db_date.as_deref(),
        cooldown_elapsed,
    ) {
        return None;
    }

    {
        let mut map = SEC_ON_DEMAND_COOLDOWN.lock().await;
        map.insert(sec_proj_id.clone(), std::time::Instant::now());
    }

    let today_ict_naive = crate::cron::DailyNavScheduler::now_ict().date_naive();
    let today_ict = today_ict_naive.format("%Y-%m-%d").to_string();
    let mut sec_client = crate::sec::SecClient::new(state.api_key.clone());
    let nav_res = match crate::sync::worker::compute_rolling_sync_start_date(
        max_db_date.as_deref(),
        today_ict_naive,
    ) {
        Some(start_date) => {
            sec_client
                .get_nav_by_date_range(Some(&sec_proj_id), &start_date, &today_ict)
                .await
        }
        None => sec_client.get_fund_nav_history(&sec_proj_id).await,
    };

    if let Ok(nav_items) = nav_res
        && !nav_items.is_empty()
    {
        let _ = Repository::upsert_nav_history(&state.pool, &sec_proj_id, &nav_items).await;
        if sec_proj_id != trimmed {
            let _ = Repository::upsert_nav_history(&state.pool, trimmed, &nav_items).await;
        }
        return Some(sec_proj_id);
    }

    None
}

/// GET /api/nav/by-date?proj_id=...&date=YYYY-MM-DD&fund_abbr=...
pub async fn get_nav_by_date(
    Query(params): Query<NavByDateQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut result = Repository::get_nav_by_date(
        &state.pool,
        &params.proj_id,
        &params.date,
        params.fund_abbr.as_deref(),
    )
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let has_local = result.is_some();
    let is_exact = result.as_ref().is_some_and(|r| r.is_exact_date);
    let today_ict = crate::cron::DailyNavScheduler::now_ict()
        .format("%Y-%m-%d")
        .to_string();
    let target_bound = if params.date.as_str() <= today_ict.as_str() {
        params.date.as_str()
    } else {
        today_ict.as_str()
    };

    // Fetch on-demand from SEC API when missing OR when requested date is newer than cached DB max_nav_date
    if maybe_refresh_nav_from_sec(&state, &params.proj_id, has_local, is_exact, target_bound)
        .await
        .is_some()
    {
        result = Repository::get_nav_by_date(
            &state.pool,
            &params.proj_id,
            &params.date,
            params.fund_abbr.as_deref(),
        )
        .await
        .unwrap_or(result);
    }

    match result {
        Some(res) => Ok(Json(res)),
        None => Err((
            StatusCode::NOT_FOUND,
            format!(
                "No NAV found for {} on or before {}",
                params.proj_id, params.date
            ),
        )),
    }
}

#[derive(Debug, Deserialize)]
pub struct NavMonthQuery {
    pub proj_id: String,
    pub month: String,
    pub fund_abbr: Option<String>,
}

/// GET /api/nav/month-dates?proj_id=...&month=YYYY-MM&fund_abbr=...
pub async fn get_nav_dates_for_month(
    Query(params): Query<NavMonthQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut result = Repository::get_nav_dates_for_month(
        &state.pool,
        &params.proj_id,
        &params.month,
        params.fund_abbr.as_deref(),
    )
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let today_ict = crate::cron::DailyNavScheduler::now_ict()
        .format("%Y-%m-%d")
        .to_string();
    let month_end = format!("{}-31", params.month.trim());
    let target_bound = if month_end.as_str() <= today_ict.as_str() {
        month_end.as_str()
    } else {
        today_ict.as_str()
    };

    // Fetch on-demand from SEC API when month is empty OR month extends past DB max_nav_date
    if let Some(sec_proj_id) = maybe_refresh_nav_from_sec(
        &state,
        &params.proj_id,
        !result.is_empty(),
        false,
        target_bound,
    )
    .await
        && let Ok(fresh) = Repository::get_nav_dates_for_month(
            &state.pool,
            &sec_proj_id,
            &params.month,
            params.fund_abbr.as_deref(),
        )
        .await
    {
        result = fresh;
    }

    Ok(Json(serde_json::json!({
        "proj_id": params.proj_id,
        "month": params.month,
        "nav_dates": result
    })))
}

#[derive(Debug, Deserialize)]
pub struct PendingQuery {
    pub status: Option<String>,
}

/// GET /api/transactions/pending?status=PENDING
pub async fn get_pending_transactions(
    auth: AuthUser,
    Query(query): Query<PendingQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let list =
        Repository::get_pending_transactions(&state.pool, &auth.user_id, query.status.as_deref())
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(list))
}

/// POST /api/transactions/pending (เพิ่มรายการ Pending ด้วยตัวเอง)
pub async fn create_pending_transaction(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<crate::domain::CreatePendingPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let id = Repository::insert_pending_transaction(&state.pool, &auth.user_id, &payload)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "status": "created" })),
    ))
}

/// POST /api/transactions/pending/batch (เพิ่มรายการ Pending เป็นชุดจาก Universal Importer หรือ Batch Entry)
pub async fn create_pending_transactions_batch(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(batch): Json<Vec<crate::domain::CreatePendingPayload>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let count = Repository::insert_pending_transactions_batch(&state.pool, &auth.user_id, &batch)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "inserted_count": count, "status": "staged" })),
    ))
}

/// PATCH /api/transactions/pending/:id
pub async fn update_pending_transaction(
    auth: AuthUser,
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(patch): Json<crate::domain::PendingPatch>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let updated = Repository::update_pending_transaction(&state.pool, &id, &auth.user_id, &patch)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if updated {
        Ok(Json(serde_json::json!({ "status": "updated", "id": id })))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            "Pending transaction not found".to_string(),
        ))
    }
}

/// DELETE /api/transactions/pending/:id
pub async fn delete_pending_transaction(
    auth: AuthUser,
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let deleted = Repository::delete_pending_transaction(&state.pool, &id, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if deleted {
        Ok(Json(serde_json::json!({ "status": "deleted", "id": id })))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            "Pending transaction not found".to_string(),
        ))
    }
}

/// POST /api/transactions/pending/commit
pub async fn commit_pending_transactions(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<crate::domain::CommitPendingPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let map_commit_err = |e: Box<dyn std::error::Error + Send + Sync>| -> (StatusCode, String) {
        if let Some(inv) = e.downcast_ref::<crate::db::repository::InvalidPendingTransactionsError>()
        {
            return (
                StatusCode::BAD_REQUEST,
                serde_json::json!({
                    "error": inv.to_string(),
                    "invalid_ids": inv.invalid_ids,
                })
                .to_string(),
            );
        }
        (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    };

    let committed = if payload.all.unwrap_or(false) {
        Repository::commit_all_pending(&state.pool, &auth.user_id)
            .await
            .map_err(map_commit_err)?
    } else if let Some(ids) = payload.ids {
        Repository::commit_pending_transactions(&state.pool, &ids, &auth.user_id)
            .await
            .map_err(map_commit_err)?
    } else {
        0
    };

    Ok(Json(
        serde_json::json!({ "status": "committed", "count": committed }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct BatchDeletePendingPayload {
    pub ids: Vec<String>,
}

/// POST /api/transactions/pending/batch-delete
pub async fn batch_delete_pending(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<BatchDeletePendingPayload>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let deleted = Repository::batch_delete_pending(&state.pool, &payload.ids, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(
        serde_json::json!({ "status": "deleted", "count": deleted }),
    ))
}

/// GET /api/debug/sentry-test
pub async fn sentry_test_trigger() -> impl IntoResponse {
    let env_name = std::env::var("SENTRY_ENVIRONMENT")
        .unwrap_or_else(|_| "production".into())
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string();
    let event_id = sentry::capture_message(
        "Manual Sentry Verification Test from Fund Portfolio API",
        sentry::Level::Warning,
    );
    Json(serde_json::json!({
        "status": "ok",
        "message": "Sentry verification event captured successfully",
        "environment": env_name,
        "event_id": event_id.to_string()
    }))
}

/// GET /api/cron/status (ตรวจสอบสถานะ Daily NAV Scheduler Daemon - Slice 33)
pub async fn get_cron_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let enabled = std::env::var("DAILY_NAV_SYNC_ENABLED")
        .unwrap_or_else(|_| "true".into())
        .parse::<bool>()
        .unwrap_or(true);

    let target_hour = std::env::var("DAILY_NAV_SYNC_HOUR")
        .unwrap_or_else(|_| "20".into())
        .parse::<u32>()
        .unwrap_or(20);

    let target_minute = std::env::var("DAILY_NAV_SYNC_MINUTE")
        .unwrap_or_else(|_| "30".into())
        .parse::<u32>()
        .unwrap_or(30);

    let now_ict = crate::cron::DailyNavScheduler::now_ict();
    let last_run = Repository::get_last_scheduled_sync_log(
        &state.pool,
        crate::cron::DailyNavScheduler::JOB_NAME,
    )
    .await
    .unwrap_or(None);

    Json(serde_json::json!({
        "enabled": enabled,
        "target_time_ict": format!("{:02}:{:02}", target_hour, target_minute),
        "current_time_ict": now_ict.format("%Y-%m-%d %H:%M:%S").to_string(),
        "job_name": crate::cron::DailyNavScheduler::JOB_NAME,
        "last_run": last_run
    }))
}

/// GET /api/nav/backfill/status (ตรวจสอบความคืบหน้าการดึงประวัติราคา NAV ย้อนหลัง - Slice 30)
pub async fn get_nav_backfill_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    match crate::sync::BackfillService::get_status(&state.pool).await {
        Ok(status) => (
            StatusCode::OK,
            Json(serde_json::to_value(status).unwrap_or_default()),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        ),
    }
}

/// POST /api/nav/backfill/start (สั่งเริ่มหรือกลับมาดึงประวัติราคา NAV ต่อ - Slice 30)
pub async fn start_nav_backfill() -> impl IntoResponse {
    crate::sync::BackfillService::resume();
    Json(serde_json::json!({
        "status": "ok",
        "message": "Historical NAV backfill service resumed"
    }))
}

/// POST /api/nav/backfill/pause (สั่งพักการดึงประวัติราคา NAV ชั่วคราว - Slice 30)
pub async fn pause_nav_backfill() -> impl IntoResponse {
    crate::sync::BackfillService::pause();
    Json(serde_json::json!({
        "status": "ok",
        "message": "Historical NAV backfill service paused"
    }))
}

#[derive(Debug, Deserialize)]
pub struct MarketFundDetailQuery {
    pub class: Option<String>,
    pub range: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct MarketBackfillPayload {
    pub range: Option<String>,
}

/// GET /api/market/funds
pub async fn get_market_funds(
    auth: AuthUser,
    Query(params): Query<crate::db::repository::MarketFundsQueryParams>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let resp = Repository::get_market_funds(&state.pool, &auth.user_id, &params)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(resp))
}

/// GET /api/market/funds/{proj_id}
pub async fn get_market_fund_detail(
    auth: AuthUser,
    Path(proj_id): Path<String>,
    Query(params): Query<MarketFundDetailQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let detail = Repository::get_market_fund_detail(
        &state.pool,
        &auth.user_id,
        &proj_id,
        params.class.as_deref(),
        params.range.as_deref(),
    )
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    match detail {
        Some(d) => Ok(Json(d)),
        None => Err((StatusCode::NOT_FOUND, format!("Fund {} not found", proj_id))),
    }
}

/// POST /api/market/sync
pub async fn trigger_market_sync(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let res = crate::sync::MarketSyncService::sync_market_snapshot(&state.pool)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(res))
}

/// POST /api/market/backfill
pub async fn start_market_backfill(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
    payload: Option<Json<MarketBackfillPayload>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let range = payload
        .and_then(|Json(p)| p.range)
        .unwrap_or_else(|| "1Y".to_string());
    let status = crate::sync::MarketSyncService::start_bulk_backfill(state.pool.clone(), range)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(status))
}

/// GET /api/market/coverage
pub async fn get_market_coverage(
    _auth: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let report = Repository::get_market_sync_coverage(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(report))
}

/// GET /api/market/backfill/status
pub async fn get_market_backfill_status(_auth: AuthUser) -> impl IntoResponse {
    let status = crate::sync::MarketSyncService::get_backfill_status().await;
    Json(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{BinaryEnvelopeCodec, SyncProgressState};

    #[tokio::test]
    async fn test_is_pid_alive_returns_false_for_bogus_high_pid_and_zero() {
        assert!(!is_pid_alive(0).await);
        assert!(!is_pid_alive(999_999_999).await);
    }

    #[test]
    fn test_parse_proc_stat_is_alive_handles_states_and_parens() {
        assert!(parse_proc_stat_is_alive(
            "1234 (python3) S 1 1234 1234 0 -1"
        ));
        assert!(parse_proc_stat_is_alive("1234 (python (sync)) R 1 1234"));
        assert!(!parse_proc_stat_is_alive("1234 (python3) Z 1 1234"));
        assert!(!parse_proc_stat_is_alive("1234 (python3) X 1 1234"));
        assert!(!parse_proc_stat_is_alive("malformed"));
    }

    #[test]
    fn test_reconcile_progress_never_completes_dead_unfinished_process() {
        let mut val = serde_json::json!({
            "is_running": true,
            "completed": false,
            "cancelled": false,
            "status_text": "[KBANK_PVD] กำลังประมวลผล..."
        });
        let log_tail = vec![
            "2026-12-04 12:00:00 [INFO] Starting".to_string(),
            "Traceback (most recent call last):".to_string(),
            "pypdf.errors.DependencyError: cryptography>=3.1 is required for AES algorithm"
                .to_string(),
        ];

        reconcile_progress_with_process_state(&mut val, false, &log_tail);

        assert_eq!(val["is_running"], serde_json::json!(false));
        assert_eq!(val["completed"], serde_json::json!(false));
        assert_eq!(val["failed"], serde_json::json!(true));
        assert_eq!(
            val["error_message"],
            serde_json::json!(
                "pypdf.errors.DependencyError: cryptography>=3.1 is required for AES algorithm"
            )
        );
        assert_eq!(val["log_tail"], serde_json::json!(log_tail));
    }

    #[test]
    fn test_reconcile_progress_preserves_cancelled_state() {
        let mut val = serde_json::json!({
            "is_running": true,
            "completed": false,
            "cancelled": true
        });
        let log_tail = vec!["2026-12-04 12:00:01 [ERROR] Killed by user".to_string()];

        reconcile_progress_with_process_state(&mut val, false, &log_tail);

        assert_eq!(val["is_running"], serde_json::json!(false));
        assert_eq!(val["completed"], serde_json::json!(false));
        assert_eq!(val["cancelled"], serde_json::json!(true));
        assert!(val.get("failed").is_none());
    }

    #[test]
    fn test_binary_envelope_field_parity_and_json_metadata_merge() {
        let state = SyncProgressState {
            is_running: true,
            completed: false,
            cancelled: false,
            emails_scanned: 42,
            total_emails: 100,
            attachments_found: 18,
            new_tx_count: 11,
            skipped_tx_count: 5,
            updated_at_unix_sec: 1_764_850_000,
            status_text: "กำลังประมวลผลรายการ...".to_string(),
            recent_logs: vec!["[12:00:00] ok".to_string()],
        };
        let bin_bytes = BinaryEnvelopeCodec::encode_sync_progress(&state);

        let json_fallback = serde_json::json!({
            "broker": "KBANK_PVD",
            "broker_index": 5,
            "total_brokers": 5,
            "transactions_inserted": 0,
            "transactions_skipped": 0,
            "tokens_used": {
                "prompt_tokens": 120,
                "candidates_tokens": 30,
                "total_tokens": 150
            },
            "error_message": "partial warning"
        });

        let decoded = decode_sync_progress_with_json_fallback(&bin_bytes, Some(&json_fallback))
            .expect("binary decode should succeed");

        assert_eq!(decoded["transactions_inserted"], 11);
        assert_eq!(decoded["transactions_skipped"], 5);
        assert_eq!(decoded["new_tx_count"], 11);
        assert_eq!(decoded["skipped_tx_count"], 5);
        assert_eq!(decoded["emails_scanned"], 42);
        assert_eq!(decoded["attachments_found"], 18);
        assert_eq!(decoded["failed"], false);
        assert_eq!(decoded["broker"], "KBANK_PVD");
        assert_eq!(decoded["broker_index"], 5);
        assert_eq!(decoded["total_brokers"], 5);
        assert_eq!(decoded["tokens_used"]["total_tokens"], 150);
        assert_eq!(decoded["error_message"], "partial warning");
    }

    #[test]
    fn test_should_refresh_nav_from_sec_triggers_for_missing_or_newer_dates() {
        assert!(should_refresh_nav_from_sec(
            false,
            false,
            "2026-12-04",
            Some("2026-11-25"),
            false
        ));
        assert!(should_refresh_nav_from_sec(
            true,
            false,
            "2026-12-04",
            Some("2026-11-25"),
            true
        ));
        assert!(!should_refresh_nav_from_sec(
            true,
            false,
            "2026-11-15",
            Some("2026-11-25"),
            true
        ));
        assert!(!should_refresh_nav_from_sec(
            true,
            true,
            "2026-12-04",
            Some("2026-11-25"),
            true
        ));
        assert!(!should_refresh_nav_from_sec(
            true,
            false,
            "2026-12-04",
            Some("2026-11-25"),
            false
        ));
    }

    #[tokio::test]
    async fn test_health_returns_200_even_when_degraded_and_migrations_endpoint_returns_503() {
        let pool = crate::db::init_db("sqlite::memory:").await.unwrap();
        let state = Arc::new(AppState {
            pool: pool.clone(),
            api_key: String::new(),
            gemini_api_key: String::new(),
            email_sync_pids: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        });

        let healthy_res = health_check(State(state.clone())).await.into_response();
        assert_eq!(healthy_res.status(), StatusCode::OK);
        let mig_ok_res = migration_health_check(State(state.clone()))
            .await
            .into_response();
        assert_eq!(mig_ok_res.status(), StatusCode::OK);

        // Simulate missing sell_net_proceeds_v1 migration marker
        sqlx::query("DELETE FROM schema_migrations WHERE name = 'sell_net_proceeds_v1'")
            .execute(&pool)
            .await
            .unwrap();

        let degraded_res = health_check(State(state.clone())).await.into_response();
        assert_eq!(degraded_res.status(), StatusCode::OK);
        let body_bytes = axum::body::to_bytes(degraded_res.into_body(), usize::MAX)
            .await
            .unwrap();
        let body_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(body_json["status"], "degraded");
        assert_eq!(body_json["migrations_ok"], false);

        let mig_fail_res = migration_health_check(State(state)).await.into_response();
        assert_eq!(mig_fail_res.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[test]
    fn test_transaction_type_aliases_from_shared_json() {
        for s in ["SELL", "REDEEM", "REDEMPTION", "SWITCHING OUT", "TRANSFER OUT", "ขายคืน"] {
            assert_eq!(TransactionType::try_from_str(s), Ok(TransactionType::Sell));
        }
        for b in ["BUY", "SUB", "SUBSCRIPTION", "SWI", "PURCHASE", "ซื้อ"] {
            assert_eq!(TransactionType::try_from_str(b), Ok(TransactionType::Buy));
        }
        assert!(TransactionType::try_from_str("UNKNOWN").is_err());
        assert!(TransactionType::try_from_str("FX_SWAP").is_err());
    }

    #[test]
    fn test_command_new_never_passes_secrets_in_argv() {
        let src = include_str!("handlers.rs");
        let code_only = src.split("#[cfg(test)]").next().unwrap_or(src);
        let forbidden_flags = [
            "--app-password",
            "--gemini-key",
            "--gemini-api-key",
            "--api-key",
            "--password",
            "--dob",
            "--dob-day",
            "--dob-month",
            "--dob-year-ce",
            "--dob-year-be",
            "--national-id",
            "--national-id-last5",
        ];

        let mut cmd_sites = 0;
        let mut search_from = 0;
        while let Some(pos) = code_only[search_from..].find("Command::new(python_executable())") {
            cmd_sites += 1;
            let start = search_from + pos;
            let window_end = (start + 1500).min(code_only.len());
            let snippet = &code_only[start..window_end];

            for flag in forbidden_flags {
                assert!(
                    !snippet.contains(flag),
                    "Secret CLI flag {} must never appear in Command::new(python_executable())",
                    flag
                );
            }
            assert!(
                snippet.contains("HARVESTER_APP_PASSWORD"),
                "Expected HARVESTER_APP_PASSWORD to be passed via .env()"
            );
            search_from = start + 1;
        }
        assert_eq!(cmd_sites, 3, "Expected exactly 3 python harvester Command::new sites");
    }

    #[tokio::test]
    async fn test_update_transaction_returns_409_on_duplicate_and_resolves_proj_id() {
        let pool = crate::db::init_db("sqlite::memory:").await.unwrap();
        sqlx::query(
            "INSERT INTO funds (proj_id, proj_abbr_name, proj_name_th, proj_name_en) VALUES ('M0001_2557', 'SCBS&P500E', 'SCB S&P500', 'SCB S&P500')",
        )
        .execute(&pool)
        .await
        .unwrap();

        let state = Arc::new(AppState {
            pool: pool.clone(),
            api_key: String::new(),
            gemini_api_key: String::new(),
            email_sync_pids: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        });
        let auth = AuthUser {
            user_id: "u1".to_string(),
        };

        let tx1 = Transaction {
            id: "tx-1".to_string(),
            idempotency_key: Some(Transaction::compute_idempotency_key(
                "u1",
                "KBANK",
                "M0001_2557",
                Some("SCBS&P500E"),
                "2026-01-10",
                "BUY",
                &Decimal::new(100, 0),
                &Decimal::new(1000, 0),
                None,
            )),
            proj_id: "M0001_2557".to_string(),
            fund_abbr: Some("SCBS&P500E".to_string()),
            platform: Platform::KBank,
            trans_type: TransactionType::Buy,
            trans_date: "2026-01-10".to_string(),
            units: Decimal::new(100, 0),
            unit_price: Decimal::new(10, 0),
            total_amount: Decimal::new(1000, 0),
            fee: Decimal::ZERO,
            note: None,
        };
        let tx2 = Transaction {
            id: "tx-2".to_string(),
            idempotency_key: Some(Transaction::compute_idempotency_key(
                "u1",
                "KBANK",
                "M0001_2557",
                Some("SCBS&P500E"),
                "2026-01-11",
                "BUY",
                &Decimal::new(100, 0),
                &Decimal::new(1000, 0),
                None,
            )),
            trans_date: "2026-01-11".to_string(),
            ..tx1.clone()
        };
        assert!(Repository::insert_transaction(&pool, "u1", &tx1).await.unwrap());
        assert!(Repository::insert_transaction(&pool, "u1", &tx2).await.unwrap());

        // 1. Update tx-1 using fund abbreviation as proj_id -> resolves to M0001_2557
        let ok_res = update_transaction(
            auth.clone(),
            State(state.clone()),
            Path("tx-1".to_string()),
            Json(CreateTransactionPayload {
                platform: "KBANK".to_string(),
                proj_id: "SCBS&P500E".to_string(),
                fund_abbr: Some("SCBS&P500E".to_string()),
                trans_type: "BUY".to_string(),
                trans_date: "2026-01-12".to_string(),
                units: Decimal::new(100, 0),
                unit_price: Decimal::new(10, 0),
                total_amount: Some(Decimal::new(1000, 0)),
                fee: Some(Decimal::ZERO),
                note: None,
                allow_duplicate: None,
            }),
        )
        .await;
        assert!(ok_res.is_ok(), "Expected update_transaction to succeed: {:?}", ok_res.err());
        let resolved_proj: String =
            sqlx::query_scalar("SELECT proj_id FROM transactions WHERE id = 'tx-1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(resolved_proj, "M0001_2557");

        // 2. Update tx-1 to match tx-2's idempotency_key -> must return 409 CONFLICT
        let conflict_err = update_transaction(
            auth,
            State(state),
            Path("tx-1".to_string()),
            Json(CreateTransactionPayload {
                platform: "KBANK".to_string(),
                proj_id: "M0001_2557".to_string(),
                fund_abbr: Some("SCBS&P500E".to_string()),
                trans_type: "BUY".to_string(),
                trans_date: "2026-01-11".to_string(),
                units: Decimal::new(100, 0),
                unit_price: Decimal::new(10, 0),
                total_amount: Some(Decimal::new(1000, 0)),
                fee: Some(Decimal::ZERO),
                note: None,
                allow_duplicate: None,
            }),
        )
        .await
        .err()
        .expect("Expected 409 CONFLICT on duplicate idempotency_key");
        assert_eq!(conflict_err.0, StatusCode::CONFLICT);
    }
}
