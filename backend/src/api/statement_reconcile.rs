use crate::api::AppState;
use crate::api::auth::AuthUser;
use crate::db::repository::Repository;
use crate::domain::{Transaction, TransactionType};
use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedStatementTx {
    pub trans_date: String,
    pub platform: String,
    pub fund_abbr: String,
    pub trans_type: String,
    pub units: f64,
    pub unit_price: f64,
    pub total_amount: f64,
    pub fee: f64,
    pub note: String,
    #[serde(default)]
    pub is_cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatementEndingBalance {
    pub platform: String,
    pub fund_abbr: String,
    pub as_of_date: String,
    pub units: f64,
}

#[derive(Debug, Clone)]
pub struct DeterministicParseResult {
    pub parser_mode: String,
    pub transactions: Vec<ParsedStatementTx>,
    pub ending_balances: Vec<StatementEndingBalance>,
    pub cancelled_skipped_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct ReconcileStatementRequest {
    pub text: Option<String>,
    pub transactions: Option<Vec<ParsedStatementTx>>,
    pub ending_balances: Option<Vec<StatementEndingBalance>>,
}

#[derive(Debug, Serialize)]
pub struct ReconcileSummary {
    pub total_in_statement: usize,
    pub matched_count: usize,
    pub missing_count: usize,
    pub dividend_count: usize,
    pub cancelled_skipped_count: usize,
    pub ending_balance_checks_count: usize,
    pub ending_balance_mismatches_count: usize,
}

#[derive(Debug, Serialize)]
pub struct ReconciledRow {
    pub trans_date: String,
    pub platform: String,
    pub fund_abbr: String,
    pub resolved_proj_id: Option<String>,
    pub resolved_fund_abbr: String,
    pub trans_type: String,
    pub units: f64,
    pub unit_price: f64,
    pub total_amount: f64,
    pub fee: f64,
    pub note: String,
    /// "MATCHED" | "MISSING" | "DIVIDEND" | "CANCELLED"
    pub status: String,
    pub matched_transaction_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EndingBalanceComparison {
    pub platform: String,
    pub fund_abbr: String,
    pub resolved_proj_id: Option<String>,
    pub as_of_date: String,
    pub statement_units: f64,
    pub system_units: f64,
    pub diff_units: f64,
    pub is_matched: bool,
}

#[derive(Debug, Serialize)]
pub struct ReconcileStatementResponse {
    pub success: bool,
    pub parser_mode: String,
    pub summary: ReconcileSummary,
    pub rows: Vec<ReconciledRow>,
    pub ending_balances: Vec<EndingBalanceComparison>,
}

/// แปลงวันที่รูปแบบ DD/MM/YYYY (พ.ศ. หรือ ค.ศ.) เป็น YYYY-MM-DD (ค.ศ.)
pub fn parse_be_or_ce_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() != 3 {
        return None;
    }
    if parts[0].len() > 2 || parts[1].len() > 2 || parts[2].len() != 4 {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let mut year: i32 = parts[2].parse().ok()?;
    if year >= 2400 {
        year -= 543;
    }
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    Some(date.format("%Y-%m-%d").to_string())
}

fn parse_number_token(raw: &str) -> Option<f64> {
    let cleaned = raw.trim().replace(',', "");
    if cleaned.is_empty() || cleaned == "-" {
        return None;
    }
    // ป้องกัน token ที่มีตัวอักษรปน เช่นวันที่หรือรหัส
    if !cleaned
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
    {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

fn is_ttb_order_pair(tokens: &[&str], idx: usize) -> Option<(String, usize)> {
    // รูปแบบ: PT000000000003129684 / O23362010997233 หรือติดกัน PT.../O...
    let tok = tokens.get(idx)?;
    if tok.starts_with("PT") {
        if let Some((_, order)) = tok.split_once('/')
            && !order.is_empty()
        {
            return Some((order.to_string(), idx + 1));
        }
        if tokens.get(idx + 1).copied() == Some("/")
            && let Some(order) = tokens.get(idx + 2)
        {
            return Some(((*order).to_string(), idx + 3));
        }
    }
    None
}

fn detect_ttb_section_type(tail_text: &str) -> &'static str {
    if tail_text.contains("เงินปันผล") || tail_text.contains("Dividend") {
        "DIVIDEND"
    } else if tail_text.contains("ขายหน่วยลงทุน")
        || tail_text.contains("Redemption")
        || tail_text.contains("สับเปลี่ยนออก")
        || tail_text.contains("Switch Out")
    {
        "SELL"
    } else {
        "BUY"
    }
}

/// พยายาม parse ข้อความ Statement แบบ Deterministic (รองรับ KBank และ TTB Historical Statement)
pub fn parse_statement_deterministic(text: &str) -> Option<DeterministicParseResult> {
    if text.contains("รายงานข้อมูลผู้ถือหน่วย") && text.contains("ลำดับบัญชีย่อย")
    {
        return parse_kbank_historical(text);
    }
    if text.contains("Historical Transaction Report")
        || text.contains("รายงานการเคลื่อนไหวของการลงทุน")
    {
        return parse_ttb_historical(text);
    }
    None
}

fn parse_kbank_historical(text: &str) -> Option<DeterministicParseResult> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut current_fund: Option<String> = None;
    let mut transactions: Vec<ParsedStatementTx> = Vec::new();
    let mut ending_balances: Vec<StatementEndingBalance> = Vec::new();
    let mut seen_balances: HashSet<(String, String)> = HashSet::new();

    let mut i = 0;
    while i < tokens.len() {
        // ตรวจจับ header บัญชีย่อย: ลำดับบัญชีย่อย : 01 - I16 K-WPSPEEDUP (...)
        if tokens[i] == "ลำดับบัญชีย่อย" {
            // ค้นหา '-' แล้วข้ามรหัสย่อย 1 ตัว ไปหยิบชื่อกองทุน
            let mut j = i + 1;
            let limit = (i + 12).min(tokens.len());
            while j < limit {
                if tokens[j] == "-" && j + 2 < tokens.len() {
                    let candidate = tokens[j + 2]
                        .trim_matches(|c: char| c == '(' || c == ')')
                        .to_string();
                    if !candidate.is_empty() {
                        current_fund = Some(candidate);
                        i = j + 3;
                        break;
                    }
                }
                j += 1;
            }
            if j >= limit {
                i += 1;
            }
            continue;
        }

        // ตรวจจับ footer ยอดหน่วยลงทุน: ยอดหน่วยลงทุน ณ วันที่ DD/MM/YYYY 23,843.7048
        if tokens[i] == "ยอดหน่วยลงทุน"
            && tokens.get(i + 1).copied() == Some("ณ")
            && tokens.get(i + 2).copied() == Some("วันที่")
            && let (Some(date_tok), Some(units_tok), Some(fund)) = (
                tokens.get(i + 3).and_then(|s| parse_be_or_ce_date(s)),
                tokens.get(i + 4).and_then(|s| parse_number_token(s)),
                current_fund.as_ref(),
            )
        {
            let key = (fund.clone(), date_tok.clone());
            if seen_balances.insert(key) {
                ending_balances.push(StatementEndingBalance {
                    platform: "KBANK".to_string(),
                    fund_abbr: fund.clone(),
                    as_of_date: date_tok,
                    units: units_tok,
                });
            }
            i += 5;
            continue;
        }

        // ตรวจจับแถวธุรกรรม: DD/MM/YYYY <ซื้อ|ขาย|สับเปลี่ยนเข้า|สับเปลี่ยนออก> <ช่องทาง...> <มูลค่า> <ราคาต่อหน่วย> <หน่วย> <รหัส>
        if let Some(ce_date) = parse_be_or_ce_date(tokens[i])
            && let Some(action) = tokens.get(i + 1).copied()
        {
            let trans_type = match action {
                "ซื้อ" | "สับเปลี่ยนเข้า" => Some("BUY"),
                "ขาย" | "สับเปลี่ยนออก" => Some("SELL"),
                _ => None,
            };
            if let (Some(tx_type), Some(fund)) = (trans_type, current_fund.as_ref()) {
                // สแกนหาตัวเลข 3 ตัวติดกัน (amount, nav, units) ภายใน 8 token ถัดไป
                let mut j = i + 2;
                let limit = (i + 10).min(tokens.len());
                let mut matched_row = false;
                while j + 2 < limit {
                    if let (Some(amount), Some(nav), Some(units)) = (
                        parse_number_token(tokens[j]),
                        parse_number_token(tokens[j + 1]),
                        parse_number_token(tokens[j + 2]),
                    ) {
                        let ref_code = tokens.get(j + 3).copied().unwrap_or("");
                        transactions.push(ParsedStatementTx {
                            trans_date: ce_date,
                            platform: "KBANK".to_string(),
                            fund_abbr: fund.clone(),
                            trans_type: tx_type.to_string(),
                            units,
                            unit_price: nav,
                            total_amount: amount,
                            fee: 0.0,
                            note: if ref_code.is_empty() {
                                "KBank Statement".to_string()
                            } else {
                                format!("KBank {}", ref_code)
                            },
                            is_cancelled: false,
                        });
                        i = if ref_code.is_empty() { j + 3 } else { j + 4 };
                        matched_row = true;
                        break;
                    }
                    j += 1;
                }
                if matched_row {
                    continue;
                }
            }
        }

        i += 1;
    }

    if transactions.is_empty() && ending_balances.is_empty() {
        None
    } else {
        Some(DeterministicParseResult {
            parser_mode: "deterministic_kbank".to_string(),
            transactions,
            ending_balances,
            cancelled_skipped_count: 0,
        })
    }
}

fn parse_ttb_historical(text: &str) -> Option<DeterministicParseResult> {
    let mut transactions: Vec<ParsedStatementTx> = Vec::new();
    let mut cancelled_skipped_count = 0usize;

    // แบ่งหน้าตาม marker "--- Page " จาก pdfParser หรือประมวลผลทั้งก้อน
    let pages: Vec<&str> = if text.contains("--- Page ") {
        text.split("--- Page ").collect()
    } else {
        vec![text]
    };

    for page in pages {
        // ในแต่ละหน้า ตารางแต่ละส่วนจะเริ่มหลัง "สถานะ Status" และตามด้วยชื่อ section ด้านล่างตาราง
        let segments: Vec<&str> = page.split("Status").collect();
        let body_segments = if segments.len() > 1 {
            &segments[1..]
        } else {
            &segments[..]
        };

        for seg in body_segments {
            let tokens: Vec<&str> = seg.split_whitespace().collect();
            let mut seg_rows: Vec<ParsedStatementTx> = Vec::new();
            let mut last_row_end_token = 0usize;
            let mut i = 0;

            while i + 4 < tokens.len() {
                if let (Some(_tx_date), Some(eff_date)) = (
                    parse_be_or_ce_date(tokens[i]),
                    parse_be_or_ce_date(tokens[i + 1]),
                ) {
                    let fund_abbr = tokens[i + 2].to_string();
                    if let Some((order_code, after_order)) = is_ttb_order_pair(&tokens, i + 3) {
                        let units_tok = tokens.get(after_order).copied().unwrap_or("");
                        let amount_tok = tokens.get(after_order + 1).copied().unwrap_or("");
                        // ข้าม "(THB)" ถ้ามี
                        let nav_idx = if tokens.get(after_order + 2).copied() == Some("(THB)") {
                            after_order + 3
                        } else {
                            after_order + 2
                        };
                        let nav_tok = tokens.get(nav_idx).copied().unwrap_or("");

                        // หา Status token ("Allotted" หรือ "Cancelled") ภายใน 12 token ถัดไป
                        let mut status_idx = None;
                        let mut is_cancelled = false;
                        let scan_end = (nav_idx + 14).min(tokens.len());
                        for (k, tok) in tokens.iter().enumerate().take(scan_end).skip(nav_idx + 1) {
                            if *tok == "Allotted" {
                                status_idx = Some(k);
                                break;
                            } else if *tok == "Cancelled" {
                                status_idx = Some(k);
                                is_cancelled = true;
                                break;
                            }
                        }

                        if let Some(end_idx) = status_idx {
                            let units_val = parse_number_token(units_tok).unwrap_or(0.0);
                            let amount_val = parse_number_token(amount_tok).unwrap_or(0.0);
                            let nav_val = parse_number_token(nav_tok).unwrap_or(0.0);
                            let is_dividend_row = units_tok == "-" && nav_tok == "-";

                            if is_cancelled {
                                cancelled_skipped_count += 1;
                            }

                            seg_rows.push(ParsedStatementTx {
                                trans_date: eff_date,
                                platform: "TTB".to_string(),
                                fund_abbr,
                                trans_type: if is_dividend_row {
                                    "DIVIDEND".to_string()
                                } else {
                                    "BUY".to_string()
                                },
                                units: units_val,
                                unit_price: nav_val,
                                total_amount: amount_val,
                                fee: 0.0,
                                note: format!("TTB {}", order_code),
                                is_cancelled,
                            });
                            last_row_end_token = end_idx + 1;
                            i = end_idx + 1;
                            continue;
                        }
                    }
                }
                i += 1;
            }

            if !seg_rows.is_empty() {
                let tail_text = if last_row_end_token < tokens.len() {
                    tokens[last_row_end_token..].join(" ")
                } else {
                    String::new()
                };
                let section_type = detect_ttb_section_type(&tail_text);
                for mut row in seg_rows {
                    if row.trans_type != "DIVIDEND" {
                        row.trans_type = section_type.to_string();
                    }
                    transactions.push(row);
                }
            }
        }
    }

    if transactions.is_empty() {
        None
    } else {
        Some(DeterministicParseResult {
            parser_mode: "deterministic_ttb".to_string(),
            transactions,
            ending_balances: Vec::new(),
            cancelled_skipped_count,
        })
    }
}

fn normalize_abbr(s: &str) -> String {
    s.trim().to_ascii_uppercase()
}

fn dates_within_days(a: &str, b: &str, max_days: i64) -> bool {
    let Ok(da) = NaiveDate::parse_from_str(a, "%Y-%m-%d") else {
        return a == b;
    };
    let Ok(db) = NaiveDate::parse_from_str(b, "%Y-%m-%d") else {
        return a == b;
    };
    (da - db).num_days().abs() <= max_days
}

fn f64_from_decimal(d: Decimal) -> f64 {
    d.to_string().parse::<f64>().unwrap_or(0.0)
}

fn find_matching_existing_tx(
    row: &ParsedStatementTx,
    resolved_proj_id: Option<&str>,
    existing: &[Transaction],
    used_indices: &mut HashSet<usize>,
) -> Option<String> {
    let row_abbr_norm = normalize_abbr(&row.fund_abbr);
    let row_type = TransactionType::from_str(&row.trans_type);

    // รอบแรก: วันตรงกันเป๊ะ; รอบสอง: เผื่อต่างกันไม่เกิน 3 วัน (กรณีลงวันที่ทำรายการ vs Effective Date)
    for max_day_diff in [0_i64, 3_i64] {
        for (idx, db_tx) in existing.iter().enumerate() {
            if used_indices.contains(&idx) {
                continue;
            }
            if db_tx.trans_type != row_type {
                continue;
            }
            if !dates_within_days(&db_tx.trans_date, &row.trans_date, max_day_diff) {
                continue;
            }

            let fund_matches = resolved_proj_id.is_some_and(|pid| pid == db_tx.proj_id)
                || db_tx
                    .fund_abbr
                    .as_deref()
                    .is_some_and(|a| normalize_abbr(a) == row_abbr_norm)
                || normalize_abbr(&db_tx.proj_id) == row_abbr_norm;

            if !fund_matches {
                continue;
            }

            let db_units = f64_from_decimal(db_tx.units);
            let db_amount = f64_from_decimal(db_tx.total_amount);
            let db_price = f64_from_decimal(db_tx.unit_price);

            let qty_matches = if row.trans_type == "DIVIDEND" {
                (db_amount - row.total_amount).abs() <= 0.50
            } else {
                (db_units - row.units).abs() <= 0.01
                    || ((db_amount - row.total_amount).abs() <= 0.50
                        && (db_price - row.unit_price).abs() <= 0.01)
            };

            if qty_matches {
                used_indices.insert(idx);
                return Some(db_tx.id.clone());
            }
        }
    }

    None
}

/// POST /api/transactions/reconcile-statement
/// วิเคราะห์ Statement และเทียบ (Reconcile) กับรายการธุรกรรมที่มีอยู่ในระบบของผู้ใช้
pub async fn reconcile_statement(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(payload): Json<ReconcileStatementRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let (parser_mode, parsed_txs, parsed_balances, cancelled_skipped_count) = if let Some(ref txs) =
        payload.transactions
    {
        (
            "custom".to_string(),
            txs.clone(),
            payload.ending_balances.clone().unwrap_or_default(),
            txs.iter().filter(|r| r.is_cancelled).count(),
        )
    } else if let Some(ref raw_text) = payload.text {
        match parse_statement_deterministic(raw_text) {
            Some(res) => (
                res.parser_mode,
                res.transactions,
                res.ending_balances,
                res.cancelled_skipped_count,
            ),
            None => {
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Unsupported statement text format for deterministic reconcile.".to_string(),
                ));
            }
        }
    } else {
        return Err((
            StatusCode::BAD_REQUEST,
            "Either 'text' or 'transactions' must be provided.".to_string(),
        ));
    };

    let existing_txs = Repository::get_all_transactions(&state.pool, &auth.user_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut proj_cache: HashMap<String, Option<String>> = HashMap::new();
    let mut used_indices: HashSet<usize> = HashSet::new();
    let mut reconciled_rows: Vec<ReconciledRow> = Vec::with_capacity(parsed_txs.len());

    let mut matched_count = 0usize;
    let mut missing_count = 0usize;
    let mut dividend_count = 0usize;

    for row in &parsed_txs {
        let abbr_key = normalize_abbr(&row.fund_abbr);
        let resolved_proj_id = if let Some(cached) = proj_cache.get(&abbr_key) {
            cached.clone()
        } else {
            let pid = Repository::resolve_project_id(&state.pool, &row.fund_abbr)
                .await
                .unwrap_or(None);
            proj_cache.insert(abbr_key.clone(), pid.clone());
            pid
        };

        let mut resolved_fund_abbr = row.fund_abbr.clone();
        if let Some(ref pid) = resolved_proj_id
            && row.unit_price > 0.0
            && let Some(dec_price) = Decimal::from_f64_retain(row.unit_price)
            && let Ok(Some(class_name)) = Repository::resolve_share_class_by_price_with_hint(
                &state.pool,
                pid,
                &row.trans_date,
                dec_price,
                Some(&row.fund_abbr),
            )
            .await
        {
            resolved_fund_abbr = class_name;
        }

        if row.is_cancelled {
            reconciled_rows.push(ReconciledRow {
                trans_date: row.trans_date.clone(),
                platform: row.platform.clone(),
                fund_abbr: row.fund_abbr.clone(),
                resolved_proj_id,
                resolved_fund_abbr,
                trans_type: row.trans_type.clone(),
                units: row.units,
                unit_price: row.unit_price,
                total_amount: row.total_amount,
                fee: row.fee,
                note: row.note.clone(),
                status: "CANCELLED".to_string(),
                matched_transaction_id: None,
            });
            continue;
        }

        let matched_id = find_matching_existing_tx(
            row,
            resolved_proj_id.as_deref(),
            &existing_txs,
            &mut used_indices,
        );

        let status = if row.trans_type == "DIVIDEND" {
            dividend_count += 1;
            if matched_id.is_some() {
                "MATCHED".to_string()
            } else {
                "DIVIDEND".to_string()
            }
        } else if matched_id.is_some() {
            matched_count += 1;
            "MATCHED".to_string()
        } else {
            missing_count += 1;
            "MISSING".to_string()
        };

        reconciled_rows.push(ReconciledRow {
            trans_date: row.trans_date.clone(),
            platform: row.platform.clone(),
            fund_abbr: row.fund_abbr.clone(),
            resolved_proj_id,
            resolved_fund_abbr,
            trans_type: row.trans_type.clone(),
            units: row.units,
            unit_price: row.unit_price,
            total_amount: row.total_amount,
            fee: row.fee,
            note: row.note.clone(),
            status,
            matched_transaction_id: matched_id,
        });
    }

    // เปรียบเทียบยอดหน่วยลงทุนคงเหลือ (ถ้า Statement มีสรุปยอดให้ เช่น KBank)
    let mut balance_comparisons: Vec<EndingBalanceComparison> =
        Vec::with_capacity(parsed_balances.len());
    let mut ending_balance_mismatches_count = 0usize;

    for bal in &parsed_balances {
        let abbr_key = normalize_abbr(&bal.fund_abbr);
        let resolved_proj_id = if let Some(cached) = proj_cache.get(&abbr_key) {
            cached.clone()
        } else {
            let pid = Repository::resolve_project_id(&state.pool, &bal.fund_abbr)
                .await
                .unwrap_or(None);
            proj_cache.insert(abbr_key.clone(), pid.clone());
            pid
        };

        let system_units: f64 = existing_txs
            .iter()
            .filter(|tx| tx.trans_date.as_str() <= bal.as_of_date.as_str())
            .filter(|tx| {
                resolved_proj_id
                    .as_deref()
                    .is_some_and(|pid| pid == tx.proj_id)
                    || tx
                        .fund_abbr
                        .as_deref()
                        .is_some_and(|a| normalize_abbr(a) == abbr_key)
                    || normalize_abbr(&tx.proj_id) == abbr_key
            })
            .map(|tx| {
                let u = f64_from_decimal(tx.units);
                match tx.trans_type {
                    TransactionType::Buy => u,
                    TransactionType::Sell => -u,
                    TransactionType::Dividend => 0.0,
                }
            })
            .sum();

        let diff_units = ((bal.units - system_units) * 10_000.0).round() / 10_000.0;
        let is_matched = diff_units.abs() <= 0.01;
        if !is_matched {
            ending_balance_mismatches_count += 1;
        }

        balance_comparisons.push(EndingBalanceComparison {
            platform: bal.platform.clone(),
            fund_abbr: bal.fund_abbr.clone(),
            resolved_proj_id,
            as_of_date: bal.as_of_date.clone(),
            statement_units: bal.units,
            system_units: (system_units * 10_000.0).round() / 10_000.0,
            diff_units,
            is_matched,
        });
    }

    let total_in_statement = parsed_txs.iter().filter(|r| !r.is_cancelled).count();

    Ok(Json(ReconcileStatementResponse {
        success: true,
        parser_mode,
        summary: ReconcileSummary {
            total_in_statement,
            matched_count,
            missing_count,
            dividend_count,
            cancelled_skipped_count,
            ending_balance_checks_count: balance_comparisons.len(),
            ending_balance_mismatches_count,
        },
        rows: reconciled_rows,
        ending_balances: balance_comparisons,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_be_or_ce_date() {
        assert_eq!(
            parse_be_or_ce_date("10/10/2566"),
            Some("2023-10-10".to_string())
        );
        assert_eq!(
            parse_be_or_ce_date("19/11/2569"),
            Some("2026-11-19".to_string())
        );
        assert_eq!(parse_be_or_ce_date("2025-01-01"), None);
        assert_eq!(
            parse_be_or_ce_date("15/03/2025"),
            Some("2025-03-15".to_string())
        );
    }

    #[test]
    fn test_parse_kbank_historical_statement_and_balances() {
        let sample = r#"
รายงานข้อมูลผู้ถือหน่วย – ประวัติการซื้อ – ขายหน่วยลงทุน
ลำดับบัญชีย่อย : 01 - I16 K-WPSPEEDUP (กองทุนเปิดเค เวลธ์พลัส สปีดอัพ)
10/10/2566 ซื้อ เงินสด 50,000.00 8.4649 5,906.7443 RB000001
19/11/2569 ขาย เงินสด 10,000.00 10.5000 952.3810 FP000002
ยอดหน่วยลงทุน ณ วันที่ 19/11/2569 23,843.7048
ลำดับบัญชีย่อย : 01 - D59 K-FIXEDPLUS-A (กองทุนเปิดเค ตราสารหนี้ พลัส)
27/02/2569 ซื้อ เงินสด 10,000.00 12.1635 822.1317 FP000001
ยอดหน่วยลงทุน ณ วันที่ 19/11/2569 3,090.5704
"#;
        let res = parse_statement_deterministic(sample).expect("Should parse KBank");
        assert_eq!(res.parser_mode, "deterministic_kbank");
        assert_eq!(res.transactions.len(), 3);
        assert_eq!(res.transactions[0].trans_date, "2023-10-10");
        assert_eq!(res.transactions[0].fund_abbr, "K-WPSPEEDUP");
        assert_eq!(res.transactions[0].trans_type, "BUY");
        assert!((res.transactions[0].units - 5906.7443).abs() < 1e-4);
        assert_eq!(res.transactions[1].trans_type, "SELL");
        assert_eq!(res.transactions[2].fund_abbr, "K-FIXEDPLUS-A");

        assert_eq!(res.ending_balances.len(), 2);
        assert_eq!(res.ending_balances[0].fund_abbr, "K-WPSPEEDUP");
        assert_eq!(res.ending_balances[0].as_of_date, "2026-11-19");
        assert!((res.ending_balances[0].units - 23843.7048).abs() < 1e-4);
    }

    #[test]
    fn test_parse_ttb_historical_skips_cancelled_and_separates_dividend() {
        let sample = r#"
--- Page 1 ---
รายงานการเคลื่อนไหวของการลงทุน Historical Transaction Report
วันที่ทำรายการ Transaction Date วันที่รายการมีผล Effective Date ชื่อย่อกองทุน Fund Code หมายเลขพอร์ตการลงทุน Portfolio Code / รหัสรายการ Order Code จำนวนหน่วย Units จำนวนเงิน Amount มูลค่าต่อหน่วย NAV/Unit ช่องทาง Channel / Seller No สถานะ Status
02/10/2566 03/10/2566 ES-USTECH PT000000000003129684 / O23275010712842 264.4495 3,125.00 (THB) 11.8170 Touch / ttb touch จัดสรรหน่วยลงทุนสำเร็จ / Allotted
02/10/2566 03/10/2566 tsp2-nurturer PT000000000003129684 / O23275010712808 278.0466 2,500.00 (THB) - Touch / ttb touch ยกเลิกรายการสำเร็จ / Cancelled
ซื้อหน่วยลงทุน (Fund Subscription)
--- Page 2 ---
วันที่ทำรายการ Transaction Date วันที่รายการมีผล Effective Date ชื่อย่อกองทุน Fund Code หมายเลขพอร์ตการลงทุน Portfolio Code / รหัสรายการ Order Code จำนวนหน่วย Units จำนวนเงิน Amount มูลค่าต่อหน่วย NAV/Unit ช่องทาง Channel / Seller No สถานะ Status
09/08/2567 19/08/2567 ES-GDIV PT000000000003129684 / O24239012132860 - 149.75 (THB) - AMC / - จัดสรรหน่วยลงทุนสำเร็จ / Allotted
เงินปันผล (Dividend)
"#;
        let res = parse_statement_deterministic(sample).expect("Should parse TTB");
        assert_eq!(res.parser_mode, "deterministic_ttb");
        assert_eq!(res.cancelled_skipped_count, 1);
        assert_eq!(res.transactions.len(), 3);

        // Row 0: Allotted BUY using Effective Date 2023-10-03
        assert_eq!(res.transactions[0].trans_date, "2023-10-03");
        assert_eq!(res.transactions[0].fund_abbr, "ES-USTECH");
        assert_eq!(res.transactions[0].trans_type, "BUY");
        assert!(!res.transactions[0].is_cancelled);

        // Row 1: Cancelled
        assert!(res.transactions[1].is_cancelled);

        // Row 2: Dividend
        assert_eq!(res.transactions[2].trans_date, "2024-08-19");
        assert_eq!(res.transactions[2].trans_type, "DIVIDEND");
        assert!((res.transactions[2].total_amount - 149.75).abs() < 1e-2);
    }
}
