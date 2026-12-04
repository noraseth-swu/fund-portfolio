use crate::db::{DbPool, repository::Repository};
use crate::sec::{SecClient, models::DailyNavInfo};
use chrono::{Duration as ChronoDuration, NaiveDate};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

/// Compute the start date (`YYYY-MM-DD`) for a rolling SEC NAV sync.
///
/// Returns `None` when no valid local NAV date exists (caller should fetch full history).
/// Otherwise returns `min(max_db_date - 7 days, today_ict - 21 days)` so delayed offshore
/// feeder NAVs are always refreshed while bridging longer staleness gaps cleanly.
pub fn compute_rolling_sync_start_date(
    max_db_date: Option<&str>,
    today_ict: NaiveDate,
) -> Option<String> {
    let max_dt = max_db_date
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())?;

    let max_minus_7 = max_dt - ChronoDuration::days(7);
    let today_minus_21 = today_ict - ChronoDuration::days(21);
    let start_dt = std::cmp::min(max_minus_7, today_minus_21);
    Some(start_dt.format("%Y-%m-%d").to_string())
}

pub struct SyncService;

impl SyncService {
    /// ทำการ Sync ราคา NAV ล่าสุดของกองทุนที่มีการถือครองในพอร์ต
    pub async fn sync_held_funds(
        pool: &DbPool,
        api_key: &str,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        if api_key.is_empty() || api_key == "your_sec_subscription_key_here" {
            return Ok(0);
        }

        let held_ids = Repository::get_unique_held_fund_ids(pool).await?;
        if held_ids.is_empty() {
            return Ok(0);
        }

        tracing::info!(
            "[Background Sync] Found {} active funds in portfolio to update NAV...",
            held_ids.len()
        );
        let mut client = SecClient::new(api_key.to_string());
        let today_ict = crate::cron::DailyNavScheduler::now_ict().date_naive();
        let today_str = today_ict.format("%Y-%m-%d").to_string();
        let mut updated_count = 0;

        for held_id in &held_ids {
            // ทำความสะอาดชื่อเพื่อเพิ่มความแม่นยำในการค้นหา (เช่น ตัด (Accumulation), Fund ออก)
            let clean_name = held_id
                .replace("(Accumulation)", "")
                .replace("Fund", "")
                .trim()
                .to_string();
            let clean_pattern = format!("%{}%", clean_name.to_lowercase());

            // ค้นหา SEC proj_id จาก fund_aliases ก่อน แล้วค่อยค้นจากฐานข้อมูลกองทุน funds
            let alias_proj_id = sqlx::query_scalar::<_, String>(
                "SELECT proj_id FROM fund_aliases WHERE LOWER(alias) = LOWER(?1) LIMIT 1",
            )
            .bind(held_id)
            .fetch_optional(pool)
            .await
            .unwrap_or(None);

            let sec_proj_id = if let Some(pid) = alias_proj_id {
                pid
            } else {
                sqlx::query_scalar::<_, String>(
                    r#"
                    SELECT proj_id FROM funds 
                    WHERE proj_id = ?1 
                       OR LOWER(proj_abbr_name) = LOWER(?1) 
                       OR LOWER(proj_name_en) = LOWER(?1) 
                       OR LOWER(proj_name_th) = LOWER(?1)
                       OR LOWER(proj_name_en) LIKE ?2
                       OR LOWER(proj_abbr_name) LIKE ?2
                    ORDER BY 
                        CASE WHEN fund_status = 'Registered' THEN 1 ELSE 2 END,
                        CASE WHEN proj_abbr_name LIKE 'ES-%' THEN 1 ELSE 2 END
                    LIMIT 1
                    "#,
                )
                .bind(held_id)
                .bind(&clean_pattern)
                .fetch_optional(pool)
                .await
                .unwrap_or(None)
                .unwrap_or_else(|| held_id.clone())
            };

            let max_db_date: Option<String> =
                sqlx::query_scalar("SELECT MAX(nav_date) FROM fund_nav_history WHERE proj_id = ?1")
                    .bind(&sec_proj_id)
                    .fetch_optional(pool)
                    .await
                    .unwrap_or(None);

            let nav_res = match compute_rolling_sync_start_date(max_db_date.as_deref(), today_ict) {
                Some(start_date) => {
                    tracing::debug!(
                        "[Background Sync] Rolling NAV sync for {} (SEC: {}) from {} to {}",
                        held_id,
                        sec_proj_id,
                        start_date,
                        today_str
                    );
                    client
                        .get_nav_by_date_range(Some(&sec_proj_id), &start_date, &today_str)
                        .await
                }
                None => client.get_fund_nav_history(&sec_proj_id).await,
            };

            match nav_res {
                Ok(items) if !items.is_empty() => {
                    Repository::upsert_nav_history(pool, &sec_proj_id, &items).await?;
                    if sec_proj_id != *held_id {
                        let _ = Repository::upsert_nav_history(pool, held_id, &items).await;
                    }
                    updated_count += 1;
                    tracing::info!(
                        "[Background Sync] Updated NAV for fund {} (SEC: {}): {} records",
                        held_id,
                        sec_proj_id,
                        items.len()
                    );
                }
                Ok(_) => {
                    tracing::debug!(
                        "[Background Sync] No new NAV records returned for {} (SEC: {})",
                        held_id,
                        sec_proj_id
                    );
                }
                Err(e) => {
                    tracing::error!(
                        "[Background Sync Error] Failed to fetch NAV for {} (SEC: {}): {}",
                        held_id,
                        sec_proj_id,
                        e
                    );
                }
            }
        }

        Ok(updated_count)
    }

    /// Sync market-wide daily NAVs across all SEC funds for the last `days_back` days.
    #[allow(dead_code)]
    pub async fn sync_market_daily_nav(
        pool: &DbPool,
        api_key: &str,
        days_back: i64,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        if api_key.is_empty() || api_key == "your_sec_subscription_key_here" {
            return Ok(0);
        }

        let today_ict = crate::cron::DailyNavScheduler::now_ict().date_naive();
        let start_date = (today_ict - ChronoDuration::days(days_back.max(0)))
            .format("%Y-%m-%d")
            .to_string();
        let end_date = today_ict.format("%Y-%m-%d").to_string();

        let mut client = SecClient::new(api_key.to_string());
        let all_items = client
            .get_nav_by_date_range(None, &start_date, &end_date)
            .await?;

        let mut by_fund: BTreeMap<String, Vec<DailyNavInfo>> = BTreeMap::new();
        for item in all_items {
            let pid = item.proj_id.trim().to_string();
            if pid.is_empty() {
                continue;
            }
            by_fund.entry(pid).or_default().push(item);
        }

        let mut updated_funds = 0;
        for (proj_id, items) in by_fund {
            Repository::upsert_nav_history(pool, &proj_id, &items).await?;
            updated_funds += 1;
        }

        tracing::info!(
            "[Market NAV Sync] Synced {} funds for range {}..{}",
            updated_funds,
            start_date,
            end_date
        );
        Ok(updated_funds)
    }

    /// ทำการ Sync ราคาหุ้นสหรัฐฯ (US Stocks) และอัตราแลกเปลี่ยน USD/THB จาก Yahoo Finance
    pub async fn sync_stock_prices(
        pool: &DbPool,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        let mut tickers: Vec<String> = sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT ticker FROM stock_transactions WHERE ticker IS NOT NULL AND ticker != ''",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        if tickers.is_empty() {
            return Ok(0);
        }

        if !tickers.contains(&"THB=X".to_string()) {
            tickers.push("THB=X".to_string());
        }

        tracing::info!(
            "[Yahoo Finance Sync] Updating stock quotes and FX for {} symbols: {:?}",
            tickers.len(),
            tickers
        );

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .build()?;

        let mut updated_count = 0;

        for sym in &tickers {
            let url1 = format!("https://query1.finance.yahoo.com/v8/finance/chart/{}", sym);
            let url2 = format!("https://query2.finance.yahoo.com/v8/finance/chart/{}", sym);

            let res = match client.get(&url1).send().await {
                Ok(r) if r.status().is_success() => Ok(r),
                _ => client.get(&url2).send().await,
            };

            let Ok(resp) = res else {
                tracing::warn!("[Yahoo Finance Sync] Could not fetch quote for {}", sym);
                continue;
            };

            if let Ok(json_data) = resp.json::<serde_json::Value>().await
                && let Some(result_arr) = json_data
                    .pointer("/chart/result")
                    .and_then(|v| v.as_array())
                && let Some(first_res) = result_arr.first()
                && let Some(meta) = first_res.get("meta")
            {
                let price_num = meta.get("regularMarketPrice").and_then(|v| v.as_f64());
                let cur = meta
                    .get("currency")
                    .and_then(|v| v.as_str())
                    .unwrap_or("USD");
                let time_sec = meta.get("regularMarketTime").and_then(|v| v.as_i64());

                if let Some(p) = price_num {
                    let quote_date = if let Some(sec) = time_sec {
                        use chrono::DateTime;
                        if let Some(dt) = DateTime::from_timestamp(sec, 0) {
                            dt.format("%Y-%m-%d").to_string()
                        } else {
                            chrono::Utc::now().format("%Y-%m-%d").to_string()
                        }
                    } else {
                        chrono::Utc::now().format("%Y-%m-%d").to_string()
                    };

                    let price_str = format!("{:.4}", p);
                    let save_ticker = if sym == "THB=X" {
                        "USDTHB"
                    } else {
                        sym.as_str()
                    };

                    let _ = sqlx::query(
                        r#"
                                        INSERT INTO stock_prices (ticker, price, currency, quote_date, updated_at)
                                        VALUES (?1, ?2, ?3, ?4, CURRENT_TIMESTAMP)
                                        ON CONFLICT(ticker) DO UPDATE SET
                                            price = excluded.price,
                                            currency = excluded.currency,
                                            quote_date = excluded.quote_date,
                                            updated_at = CURRENT_TIMESTAMP
                                        "#,
                    )
                    .bind(save_ticker)
                    .bind(&price_str)
                    .bind(cur)
                    .bind(&quote_date)
                    .execute(pool)
                    .await;

                    if sym == "THB=X" {
                        let _ = sqlx::query(
                            r#"
                                            INSERT INTO stock_prices (ticker, price, currency, quote_date, updated_at)
                                            VALUES ('THB=X', ?1, ?2, ?3, CURRENT_TIMESTAMP)
                                            ON CONFLICT(ticker) DO UPDATE SET
                                                price = excluded.price,
                                                currency = excluded.currency,
                                                quote_date = excluded.quote_date,
                                                updated_at = CURRENT_TIMESTAMP
                                            "#,
                        )
                        .bind(&price_str)
                        .bind(cur)
                        .bind(&quote_date)
                        .execute(pool)
                        .await;
                    }

                    updated_count += 1;
                    tracing::info!(
                        "[Yahoo Finance Sync] Updated {} quote: {} {} on {}",
                        save_ticker,
                        price_str,
                        cur,
                        quote_date
                    );
                }
            }
        }

        Ok(updated_count)
    }

    /// สตาร์ท Background Worker ให้ทำงานวนลูปทุก 4 ชั่วโมง
    pub fn start_background_worker(pool: Arc<DbPool>, api_key: String) {
        tokio::spawn(async move {
            tracing::info!(
                "[Background Worker] Started NAV & Stock sync scheduler (every 4 hours)."
            );
            loop {
                // รอ 10 วินาทีหลังสตาร์ทเครื่อง แล้วรันรอบแรก
                sleep(Duration::from_secs(10)).await;

                tracing::info!("[Background Worker] Triggering periodic NAV & Stock sync...");
                if let Err(e) = Self::sync_held_funds(&pool, &api_key).await {
                    tracing::error!("[Background Worker Error - NAV] {}", e);
                }
                if let Err(e) = Self::sync_stock_prices(&pool).await {
                    tracing::error!("[Background Worker Error - Stock] {}", e);
                }

                // หน่วงเวลา 4 ชั่วโมงสำหรับรอบถัดไป
                sleep(Duration::from_secs(4 * 3600)).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::compute_rolling_sync_start_date;
    use chrono::NaiveDate;

    #[test]
    fn test_compute_rolling_sync_start_date_none_and_invalid() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        assert_eq!(compute_rolling_sync_start_date(None, today), None);
        assert_eq!(compute_rolling_sync_start_date(Some(""), today), None);
        assert_eq!(
            compute_rolling_sync_start_date(Some("not-a-date"), today),
            None
        );
    }

    #[test]
    fn test_compute_rolling_sync_start_date_uses_min_of_21d_or_max_minus_7d() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();

        // Recent DB date (yesterday): max - 7d = 2026-11-26, today - 21d = 2026-11-13 -> 2026-11-13
        assert_eq!(
            compute_rolling_sync_start_date(Some("2026-12-03"), today),
            Some("2026-11-13".to_string())
        );

        // Stale DB date (2 months old): max - 7d = 2026-09-24 < today - 21d -> 2026-09-24
        assert_eq!(
            compute_rolling_sync_start_date(Some("2026-10-01"), today),
            Some("2026-09-24".to_string())
        );
    }
}
