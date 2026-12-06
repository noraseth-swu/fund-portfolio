#![allow(dead_code)]
use super::DbPool;
use crate::domain::{
    FundSuggestion, NavByDateResult, NavMap, PendingPatch, PendingTransaction, Platform,
    PvdPosition, Transaction, TransactionType, UserSettings,
};
use crate::sec::models::{DailyNavInfo, FundProfile};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use std::str::FromStr;

pub struct Repository;

#[derive(Debug)]
pub struct InvalidPendingTransactionsError {
    pub invalid_ids: Vec<String>,
}

impl std::fmt::Display for InvalidPendingTransactionsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Invalid transaction type in pending transactions: {}",
            self.invalid_ids.join(", ")
        )
    }
}

impl std::error::Error for InvalidPendingTransactionsError {}

impl Repository {
    /// บันทึกรายชื่อ บลจ. จาก SEC Open API เข้าตาราง brokers
    pub async fn upsert_amc_brokers(
        pool: &DbPool,
        amcs: &[crate::sec::models::AmcInfo],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        for amc in amcs {
            let name_th = amc
                .comp_name_th
                .clone()
                .unwrap_or_else(|| amc.unique_id.clone());
            let name_en = amc
                .comp_name_en
                .clone()
                .unwrap_or_else(|| amc.unique_id.clone());

            sqlx::query(
                r#"
                INSERT INTO brokers (code, name_th, name_en, category)
                VALUES (?1, ?2, ?3, 'AMC')
                ON CONFLICT(code) DO UPDATE SET
                    name_th = excluded.name_th,
                    name_en = excluded.name_en
                "#,
            )
            .bind(&amc.unique_id)
            .bind(&name_th)
            .bind(&name_en)
            .execute(pool)
            .await?;
        }
        Ok(())
    }

    /// ดึงรายชื่อโบรกเกอร์ ตัวแทนขาย และ บลจ. ทั้งหมด เพื่อทำ Dropdown
    pub async fn get_all_brokers(
        pool: &DbPool,
    ) -> Result<Vec<crate::db::schema::BrokerItem>, Box<dyn std::error::Error + Send + Sync>> {
        let rows = sqlx::query(
            r#"
            SELECT code, name_th, name_en, category
            FROM brokers
            ORDER BY 
                CASE WHEN category = 'RETAIL' THEN 1 ELSE 2 END,
                name_th ASC
            "#,
        )
        .fetch_all(pool)
        .await?;

        let mut list = Vec::new();
        for row in rows {
            list.push(crate::db::schema::BrokerItem {
                code: row.get("code"),
                name_th: row.get("name_th"),
                name_en: row.get("name_en"),
                category: row.get("category"),
            });
        }
        Ok(list)
    }

    /// เพิ่มหรืออัปเดตข้อมูลกองทุนลงฐานข้อมูล
    pub async fn upsert_funds(
        pool: &DbPool,
        funds: &[FundProfile],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        for fund in funds {
            sqlx::query(
                r#"
                INSERT INTO funds (
                    proj_id, unique_id, proj_abbr_name, proj_name_th, 
                    proj_name_en, fund_status, fund_class_name, policy_desc
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(proj_id) DO UPDATE SET
                    unique_id = excluded.unique_id,
                    proj_abbr_name = excluded.proj_abbr_name,
                    proj_name_th = excluded.proj_name_th,
                    proj_name_en = excluded.proj_name_en,
                    fund_status = excluded.fund_status,
                    fund_class_name = excluded.fund_class_name,
                    policy_desc = excluded.policy_desc,
                    updated_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(&fund.proj_id)
            .bind(&fund.unique_id)
            .bind(&fund.proj_abbr_name)
            .bind(&fund.proj_name_th)
            .bind(&fund.proj_name_en)
            .bind(&fund.fund_status)
            .bind(&fund.fund_class_name)
            .bind(&fund.policy_desc)
            .execute(pool)
            .await?;
        }
        Ok(())
    }

    /// บันทึกประวัติราคา NAV รายวัน (ใช้ Database Transaction เพื่อประสิทธิภาพสูงสุด)
    pub async fn upsert_nav_history(
        pool: &DbPool,
        proj_id: &str,
        nav_items: &[DailyNavInfo],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if nav_items.is_empty() {
            return Ok(());
        }

        let mut tx = pool.begin().await?;

        for item in nav_items {
            let last_val_str = item.last_val.map(|v| v.to_string()).unwrap_or_default();
            let buy_price_str = item.buy_price.map(|v| v.to_string());
            let sell_price_str = item.sell_price.map(|v| v.to_string());

            let fund_class_name = item.fund_class_name.as_deref().unwrap_or("");
            sqlx::query(
                r#"
                INSERT INTO fund_nav_history (
                    proj_id, nav_date, nav, buy_price, sell_price, fund_class_name
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(proj_id, nav_date, fund_class_name) DO UPDATE SET
                    nav = excluded.nav,
                    buy_price = excluded.buy_price,
                    sell_price = excluded.sell_price,
                    updated_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(proj_id)
            .bind(&item.nav_date)
            .bind(&last_val_str)
            .bind(&buy_price_str)
            .bind(&sell_price_str)
            .bind(fund_class_name)
            .execute(&mut *tx)
            .await?;
        }

        // อัปเดตราคาล่าสุดลงในตาราง funds เพียงครั้งเดียวด้วยรายการที่มีราคาล่าสุด (เลือก base/main class เป็นลำดับแรก)
        let chosen_item = nav_items
            .iter()
            .rev()
            .find(|it| {
                it.last_val.is_some()
                    && (it.fund_class_name.is_none()
                        || it.fund_class_name.as_deref() == Some("main")
                        || it.fund_class_name.as_deref() == Some(""))
            })
            .or_else(|| nav_items.iter().rev().find(|it| it.last_val.is_some()));

        if let Some(last_item) = chosen_item
            && let Some(val) = last_item.last_val
        {
            sqlx::query(
                r#"
                UPDATE funds 
                SET last_nav = ?1, last_nav_date = ?2, updated_at = CURRENT_TIMESTAMP
                WHERE proj_id = ?3 AND (last_nav_date IS NULL OR last_nav_date <= ?2)
                "#,
            )
            .bind(val.to_string())
            .bind(&last_item.nav_date)
            .bind(proj_id)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(())
    }

    /// ดึงราคา NAV ล่าสุดของทุกกองทุน เพื่อใช้คำนวณพอร์ต (สำหรับ user_id)
    /// Return: HashMap<proj_id, (Fund Abbr, Fund Name TH, Latest NAV)>
    pub async fn get_latest_nav_map(
        pool: &DbPool,
        user_id: &str,
    ) -> Result<NavMap, Box<dyn std::error::Error + Send + Sync>> {
        let rows = sqlx::query(
            r#"
            SELECT 
                t.proj_id,
                COALESCE(
                    t.fund_abbr,
                    (SELECT proj_abbr_name FROM funds WHERE proj_id = t.proj_id OR LOWER(proj_abbr_name) = LOWER(t.proj_id) OR LOWER(proj_name_en) = LOWER(t.proj_id) LIMIT 1),
                    t.proj_id
                ) AS proj_abbr_name,
                (SELECT proj_name_th FROM funds WHERE proj_id = t.proj_id OR LOWER(proj_abbr_name) = LOWER(t.proj_id) OR LOWER(proj_name_en) = LOWER(t.proj_id) LIMIT 1) AS proj_name_th,
                COALESCE(
                    -- 1. Exact Share Class Match in fund_nav_history
                    (
                        SELECT COALESCE(NULLIF(NULLIF(nav, 'None'), ''), buy_price, sell_price)
                        FROM fund_nav_history
                        WHERE proj_id = t.proj_id
                          AND (
                              fund_class_name = t.fund_abbr 
                              OR fund_class_name = (SELECT canonical_abbr FROM fund_aliases WHERE alias = t.fund_abbr LIMIT 1)
                              OR (t.fund_abbr IS NULL AND fund_class_name = (SELECT proj_abbr_name FROM funds WHERE proj_id = t.proj_id LIMIT 1))
                          )
                          AND ((nav IS NOT NULL AND nav != 'None' AND nav != '' AND nav != '0')
                            OR (buy_price IS NOT NULL AND buy_price != 'None' AND buy_price != '' AND buy_price != '0'))
                        ORDER BY nav_date DESC
                        LIMIT 1
                    ),
                    -- 2. Fallback to latest fund_nav_history for single-class funds
                    (
                        SELECT COALESCE(NULLIF(NULLIF(nav, 'None'), ''), buy_price, sell_price)
                        FROM fund_nav_history
                        WHERE proj_id = t.proj_id
                          AND ((nav IS NOT NULL AND nav != 'None' AND nav != '' AND nav != '0')
                            OR (buy_price IS NOT NULL AND buy_price != 'None' AND buy_price != '' AND buy_price != '0'))
                        ORDER BY nav_date DESC
                        LIMIT 1
                    ),
                    (SELECT last_nav FROM funds WHERE (proj_id = t.proj_id OR LOWER(proj_abbr_name) = LOWER(t.proj_id) OR LOWER(proj_name_en) = LOWER(t.proj_id)) AND last_nav IS NOT NULL AND last_nav != '0' AND last_nav != 'None' LIMIT 1),
                    (
                        SELECT CAST(unit_price AS TEXT)
                        FROM transactions
                        WHERE user_id = ?1 AND proj_id = t.proj_id AND unit_price > 0
                        ORDER BY trans_date DESC, rowid DESC
                        LIMIT 1
                    ),
                    '0'
                ) AS last_nav,
                COALESCE(
                    -- 1. Exact Share Class Date in fund_nav_history
                    (
                        SELECT nav_date
                        FROM fund_nav_history
                        WHERE proj_id = t.proj_id
                          AND (
                              fund_class_name = t.fund_abbr 
                              OR fund_class_name = (SELECT canonical_abbr FROM fund_aliases WHERE alias = t.fund_abbr LIMIT 1)
                              OR (t.fund_abbr IS NULL AND fund_class_name = (SELECT proj_abbr_name FROM funds WHERE proj_id = t.proj_id LIMIT 1))
                          )
                          AND ((nav IS NOT NULL AND nav != 'None' AND nav != '' AND nav != '0')
                            OR (buy_price IS NOT NULL AND buy_price != 'None' AND buy_price != '' AND buy_price != '0'))
                        ORDER BY nav_date DESC
                        LIMIT 1
                    ),
                    -- 2. Fallback Date
                    (
                        SELECT nav_date
                        FROM fund_nav_history
                        WHERE proj_id = t.proj_id
                          AND ((nav IS NOT NULL AND nav != 'None' AND nav != '' AND nav != '0')
                            OR (buy_price IS NOT NULL AND buy_price != 'None' AND buy_price != '' AND buy_price != '0'))
                        ORDER BY nav_date DESC
                        LIMIT 1
                    ),
                    (SELECT last_nav_date FROM funds WHERE (proj_id = t.proj_id OR LOWER(proj_abbr_name) = LOWER(t.proj_id) OR LOWER(proj_name_en) = LOWER(t.proj_id)) AND last_nav_date IS NOT NULL LIMIT 1),
                    (
                        SELECT trans_date
                        FROM transactions
                        WHERE user_id = ?1 AND proj_id = t.proj_id AND unit_price > 0
                        ORDER BY trans_date DESC, rowid DESC
                        LIMIT 1
                    )
                ) AS last_nav_date
            FROM (
                SELECT proj_id, COALESCE(fund_abbr, proj_id) AS fund_abbr 
                FROM transactions 
                WHERE user_id = ?1 
                GROUP BY proj_id, COALESCE(fund_abbr, proj_id)
            ) t
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;

        let mut map = HashMap::new();
        for row in rows {
            let proj_id: String = row.get("proj_id");
            let abbr: Option<String> = row.get("proj_abbr_name");
            let name_th: Option<String> = row.get("proj_name_th");
            let last_nav_str: Option<String> = row.get("last_nav");
            let nav_date: Option<String> = row.get("last_nav_date");

            let nav = last_nav_str
                .and_then(|s| Decimal::from_str(&s).ok())
                .unwrap_or(Decimal::ZERO);

            let fund_abbr = abbr.unwrap_or_else(|| proj_id.clone());
            map.entry(proj_id.clone())
                .or_insert_with(|| (fund_abbr.clone(), name_th.clone(), nav, nav_date.clone()));
            let class_key = format!("{}:{}", proj_id, fund_abbr);
            map.insert(class_key, (fund_abbr, name_th, nav, nav_date));
        }

        Ok(map)
    }

    /// ตรวจสอบว่าชื่อย่อกองทุนเป็นชื่อ Bare Project Name หรือไม่ (เช่น ES-GF, TSF, SCBCHA)
    pub fn is_bare_fund_name(abbr_opt: Option<&str>, proj_id: &str) -> bool {
        let abbr = match abbr_opt {
            None => return true,
            Some(a) if a.trim().is_empty() => return true,
            Some(a) => a.trim(),
        };
        if abbr.eq_ignore_ascii_case(proj_id) {
            return true;
        }
        let upper = abbr.to_uppercase();
        matches!(
            upper.as_str(),
            "ES-GF"
                | "TSF"
                | "SCBCHA"
                | "SCBS&P500"
                | "SCBNASDAQ"
                | "SCBWORLD"
                | "ES-USBLUECHIP"
                | "ES-GCORE"
        )
    }

    /// ถอดรหัส Project ID จากข้อความชื่อกองทุนของโบรกเกอร์ (Normalized Project Identification Engine)
    /// ทำความสะอาดคำฟุ่มเฟือย เช่น 'FUND', 'CLASS', 'กองทุนเปิด', วงเล็บ, เครื่องหมายวรรคตอน และช่องว่าง
    /// และค้นหาในตาราง funds ตาม proj_abbr_name, proj_name_en, และ proj_name_th
    pub async fn resolve_project_id(
        pool: &DbPool,
        query: &str,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }

        // 1. ตรวจสอบกรณี query เป็น proj_id อยู่แล้ว (เช่น M0621_2553)
        if let Ok(Some(row)) = sqlx::query("SELECT proj_id FROM funds WHERE proj_id = ?1 LIMIT 1")
            .bind(trimmed)
            .fetch_optional(pool)
            .await
        {
            return Ok(Some(row.get("proj_id")));
        }

        // 2. ตรวจสอบในตาราง fund_aliases
        if let Ok(Some(row)) = sqlx::query(
            "SELECT proj_id FROM fund_aliases WHERE UPPER(alias) = UPPER(?1) OR UPPER(canonical_abbr) = UPPER(?1) LIMIT 1"
        )
        .bind(trimmed)
        .fetch_optional(pool)
        .await
        {
            return Ok(Some(row.get("proj_id")));
        }

        // 3. ตรวจสอบในตาราง funds ตรงตัว
        if let Ok(Some(row)) = sqlx::query(
            r#"
            SELECT proj_id FROM funds 
            WHERE UPPER(proj_abbr_name) = UPPER(?1) 
               OR UPPER(proj_name_en) = UPPER(?1) 
               OR proj_name_th = ?1 
            LIMIT 1
            "#,
        )
        .bind(trimmed)
        .fetch_optional(pool)
        .await
        {
            return Ok(Some(row.get("proj_id")));
        }

        // ฟังก์ชันช่วยทำความสะอาดและสร้าง Alphanumeric Key
        fn to_alpha_key(s: &str) -> String {
            let mut upper = s.to_uppercase();
            for noise in &["กองทุนเปิด", "กองทุนรวม", "กองทุน", "ชนิด", "หน่วยลงทุน"]
            {
                upper = upper.replace(noise, "");
            }
            for noise in &["FUND", "FUNDS", "CLASS", "INDEX", "OPEN-ENDED", "MUTUAL"] {
                upper = upper.replace(noise, "");
            }
            upper.chars().filter(|c| c.is_alphanumeric()).collect()
        }

        fn clean_broker_words(input: &str) -> String {
            let mut s = input.to_string();
            for noise in &["กองทุนเปิด", "กองทุนรวม", "กองทุน", "ชนิด", "หน่วยลงทุน"]
            {
                s = s.replace(noise, " ");
            }
            let upper = s.to_uppercase();
            let words: Vec<&str> = upper
                .split(|c: char| !c.is_alphanumeric() && c != '&' && c != '-')
                .filter(|w| {
                    let stripped = w.trim_matches(|c: char| !c.is_alphanumeric());
                    !matches!(
                        stripped,
                        "FUND" | "FUNDS" | "CLASS" | "INDEX" | "OPEN-ENDED" | "MUTUAL" | ""
                    )
                })
                .collect();
            words.join(" ")
        }

        let query_alpha = to_alpha_key(trimmed);
        let cleaned_query = clean_broker_words(trimmed);
        let first_word = cleaned_query.split_whitespace().next().unwrap_or(trimmed);

        // 4. ดึงรายชื่อ funds ที่อาจเกี่ยวข้องด้วย LIKE
        let candidate_rows = sqlx::query(
            r#"
            SELECT proj_id, proj_abbr_name, proj_name_en, proj_name_th
            FROM funds
            WHERE UPPER(proj_abbr_name) LIKE ?1 
               OR UPPER(proj_name_en) LIKE ?1 
               OR UPPER(proj_name_th) LIKE ?1
               OR UPPER(proj_name_en) LIKE ?2
               OR UPPER(proj_abbr_name) LIKE ?2
            LIMIT 100
            "#,
        )
        .bind(format!("%{}%", cleaned_query))
        .bind(format!("%{}%", first_word))
        .fetch_all(pool)
        .await?;

        let mut best_match: Option<(String, usize)> = None;

        for r in &candidate_rows {
            let pid: String = r.get("proj_id");
            let abbr: String = r
                .get::<Option<String>, _>("proj_abbr_name")
                .unwrap_or_default();
            let name_en: String = r
                .get::<Option<String>, _>("proj_name_en")
                .unwrap_or_default();
            let name_th: String = r
                .get::<Option<String>, _>("proj_name_th")
                .unwrap_or_default();

            let abbr_alpha = to_alpha_key(&abbr);
            let en_alpha = to_alpha_key(&name_en);

            let mut score = 0;
            if !abbr_alpha.is_empty() && query_alpha == abbr_alpha {
                score += 100;
            } else if !en_alpha.is_empty() && query_alpha == en_alpha {
                score += 90;
            } else if !abbr_alpha.is_empty()
                && (query_alpha.starts_with(&abbr_alpha) || abbr_alpha.starts_with(&query_alpha))
            {
                score += 75;
            } else if !en_alpha.is_empty()
                && (query_alpha.contains(&en_alpha) || en_alpha.contains(&query_alpha))
            {
                score += 65;
            } else {
                for token in cleaned_query.split_whitespace() {
                    if token.len() >= 3
                        && (name_en.to_uppercase().contains(token)
                            || abbr.to_uppercase().contains(token)
                            || name_th.contains(token))
                    {
                        score += 15;
                    }
                }
            }

            if score >= 20 {
                match &best_match {
                    None => best_match = Some((pid, score)),
                    Some((_, best_score)) if score > *best_score => {
                        best_match = Some((pid, score));
                    }
                    _ => {}
                }
            }
        }

        if let Some((pid, _)) = best_match {
            return Ok(Some(pid));
        }

        // 5. หาก candidate LIKE ไม่พบ ให้สแกนตาราง funds ทั้งหมดด้วย key comparison
        let all_rows =
            sqlx::query("SELECT proj_id, proj_abbr_name, proj_name_en FROM funds LIMIT 1000")
                .fetch_all(pool)
                .await?;

        for r in all_rows {
            let pid: String = r.get("proj_id");
            let abbr: String = r
                .get::<Option<String>, _>("proj_abbr_name")
                .unwrap_or_default();
            let name_en: String = r
                .get::<Option<String>, _>("proj_name_en")
                .unwrap_or_default();

            let abbr_alpha = to_alpha_key(&abbr);
            let en_alpha = to_alpha_key(&name_en);

            if (!abbr_alpha.is_empty() && query_alpha == abbr_alpha)
                || (!en_alpha.is_empty() && query_alpha == en_alpha)
                || (!abbr_alpha.is_empty()
                    && (query_alpha.starts_with(&abbr_alpha)
                        || abbr_alpha.starts_with(&query_alpha)))
                || (!en_alpha.is_empty()
                    && (query_alpha.contains(&en_alpha) || en_alpha.contains(&query_alpha)))
            {
                return Ok(Some(pid));
            }
        }

        Ok(None)
    }

    /// ตรวจสอบว่าข้อความมีคำสำคัญที่เกี่ยวกับสิทธิประโยชน์ทางภาษีหรือไม่ (SSF, RMF, ThaiESG)
    pub fn contains_tax_keywords(text: &str) -> bool {
        let upper = text.to_uppercase();
        upper.contains("SSF")
            || upper.contains("RMF")
            || upper.contains("THAIESG")
            || upper.contains("TESG")
            || upper.contains("เพื่อการเลี้ยงชีพ")
            || upper.contains("เพื่อการออม")
            || upper.contains("ไทยเพื่อความยั่งยืน")
    }

    /// ตรวจสอบว่า Share Class เป็นคลาสเพื่อสิทธิประโยชน์ทางภาษีหรือไม่
    pub fn is_tax_class(name: &str) -> bool {
        Self::contains_tax_keywords(name)
    }

    /// ตรวจสอบ Tier 1: Retail Accumulation Class (`-A`, `(A)`, `AA`, etc.)
    pub fn is_tier_1_retail_acc(name: &str) -> bool {
        let upper = name.to_uppercase();
        if Self::is_tax_class(&upper) {
            return false;
        }
        upper.ends_with("-A")
            || upper.ends_with("(A)")
            || upper.ends_with("AA")
            || upper.ends_with("-ACC")
            || upper.ends_with("(ACC)")
            || upper.contains("ACCUM")
            || (upper.ends_with("A")
                && !upper.ends_with("RMF")
                && !upper.ends_with("SSF")
                && !upper.ends_with("TESG"))
    }

    /// ตรวจสอบ Tier 2: Dividend Class (`-D`, `(D)`, `AD`, `DV`, etc.)
    pub fn is_tier_2_dividend(name: &str) -> bool {
        let upper = name.to_uppercase();
        if Self::is_tax_class(&upper) {
            return false;
        }
        upper.ends_with("-D")
            || upper.ends_with("(D)")
            || upper.ends_with("AD")
            || upper.ends_with("-DIV")
            || upper.ends_with("(DIV)")
            || upper.ends_with("DV")
            || upper.contains("DIVIDEND")
    }

    /// ระบุ Share Class ที่แน่นอนของกองทุนด้วยราคาทำรายการ (Core Price-Assisted Share-Class Resolver)
    /// ค้นหารายการ NAV จาก fund_nav_history ตาม proj_id และ trans_date
    /// เปรียบเทียบ unit_price กับ sell_price, nav, buy_price ด้วย tolerance < 0.005 THB
    /// หากไม่พบราคาที่ตรงกัน ให้ fallback ไปยัง Class A / Retail Class หรือชื่อกองทุนหลัก
    pub async fn resolve_share_class_by_price(
        pool: &DbPool,
        proj_id: &str,
        trans_date: &str,
        unit_price: Decimal,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        Self::resolve_share_class_by_price_with_hint(pool, proj_id, trans_date, unit_price, None)
            .await
    }

    /// ระบุ Share Class พร้อมการวิเคราะห์ข้อความอ้างอิง (raw statement/broker hint)
    /// ตามกฎ Heuristic Tiering Fallback & Off-Market Resolution:
    /// - Tier 1: Retail Accumulation Class (`-A`, `(A)`, or base unitholder class)
    /// - Tier 2: Dividend Class (`-D`, `(D)`)
    /// - Tier 3: Tax-advantaged classes (`SSF`, `RMF`, `ThaiESG`) - เลือกได้เฉพาะเมื่อ hint มีคำบอกภาษีชัดเจนเท่านั้น
    pub async fn resolve_share_class_by_price_with_hint(
        pool: &DbPool,
        proj_id: &str,
        trans_date: &str,
        unit_price: Decimal,
        hint: Option<&str>,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        if proj_id.trim().is_empty() {
            return Ok(None);
        }

        // 1. ดึงประวัติ NAV ของ proj_id ในวันที่ trans_date
        let rows = sqlx::query(
            r#"
            SELECT fund_class_name, nav, sell_price, buy_price
            FROM fund_nav_history
            WHERE proj_id = ?1 AND nav_date = ?2
            "#,
        )
        .bind(proj_id)
        .bind(trans_date)
        .fetch_all(pool)
        .await?;

        let tolerance = Decimal::from_str("0.005").unwrap();

        // 1.1 ตรวจสอบความตรงของราคา (Exact Price Matching < 0.005 THB)
        if unit_price > Decimal::ZERO {
            let mut best_match: Option<(String, Decimal)> = None;

            for r in &rows {
                let class_name: String = r
                    .get::<Option<String>, _>("fund_class_name")
                    .unwrap_or_default();
                let nav_str: Option<String> = r.get("nav");
                let sell_str: Option<String> = r.get("sell_price");
                let buy_str: Option<String> = r.get("buy_price");

                for p_str in [&sell_str, &nav_str, &buy_str].into_iter().flatten() {
                    if let Ok(p) = Decimal::from_str(p_str) {
                        if p > Decimal::ZERO {
                            let diff = (p - unit_price).abs();
                            if diff < tolerance {
                                let cname = if class_name.is_empty() || class_name == "main" {
                                    None
                                } else {
                                    Some(class_name.clone())
                                };
                                if let Some(c) = cname {
                                    match &best_match {
                                        None => best_match = Some((c, diff)),
                                        Some((_, best_diff)) if diff < *best_diff => {
                                            best_match = Some((c, diff));
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if let Some((resolved_class, _)) = best_match {
                return Ok(Some(resolved_class));
            }

            // หากเป็นวันหยุดหรือไม่มีประวัติในวัน trans_date ให้ลองตรวจราคาในวันทำการล่าสุดก่อนหน้า <= trans_date
            if rows.is_empty() {
                let prev_rows = sqlx::query(
                    r#"
                    SELECT fund_class_name, nav, sell_price, buy_price
                    FROM fund_nav_history
                    WHERE proj_id = ?1 AND nav_date <= ?2
                    ORDER BY nav_date DESC LIMIT 50
                    "#,
                )
                .bind(proj_id)
                .bind(trans_date)
                .fetch_all(pool)
                .await?;

                let mut prev_best: Option<(String, Decimal)> = None;
                for r in &prev_rows {
                    let class_name: String = r
                        .get::<Option<String>, _>("fund_class_name")
                        .unwrap_or_default();
                    let nav_str: Option<String> = r.get("nav");
                    let sell_str: Option<String> = r.get("sell_price");
                    let buy_str: Option<String> = r.get("buy_price");

                    for p_str in [&sell_str, &nav_str, &buy_str].into_iter().flatten() {
                        if let Ok(p) = Decimal::from_str(p_str) {
                            if p > Decimal::ZERO {
                                let diff = (p - unit_price).abs();
                                if diff < tolerance {
                                    let cname = if class_name.is_empty() || class_name == "main" {
                                        None
                                    } else {
                                        Some(class_name.clone())
                                    };
                                    if let Some(c) = cname {
                                        match &prev_best {
                                            None => prev_best = Some((c, diff)),
                                            Some((_, best_diff)) if diff < *best_diff => {
                                                prev_best = Some((c, diff));
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some((resolved_class, _)) = prev_best {
                    return Ok(Some(resolved_class));
                }
            }
        }

        // 2. Heuristic Tiering Fallback & Off-Market Resolution
        // รวบรวมรายชื่อ Share Classes ทั้งหมดของ proj_id
        let mut candidate_classes: Vec<String> = Vec::new();
        for r in &rows {
            if let Some(c) = r.get::<Option<String>, _>("fund_class_name") {
                let trimmed = c.trim().to_string();
                if !trimmed.is_empty() && trimmed != "main" && !candidate_classes.contains(&trimmed)
                {
                    candidate_classes.push(trimmed);
                }
            }
        }

        if candidate_classes.is_empty() {
            let hist_classes: Vec<String> = sqlx::query_scalar(
                r#"
                SELECT DISTINCT fund_class_name
                FROM fund_nav_history
                WHERE proj_id = ?1 AND fund_class_name IS NOT NULL AND fund_class_name != '' AND fund_class_name != 'main'
                ORDER BY nav_date DESC LIMIT 20
                "#
            )
            .bind(proj_id)
            .fetch_all(pool)
            .await
            .unwrap_or_default();

            for c in hist_classes {
                let trimmed = c.trim().to_string();
                if !candidate_classes.contains(&trimmed) {
                    candidate_classes.push(trimmed);
                }
            }
        }

        if candidate_classes.is_empty() {
            let alias_classes: Vec<String> = sqlx::query_scalar(
                r#"
                SELECT DISTINCT canonical_abbr
                FROM fund_aliases
                WHERE proj_id = ?1 AND canonical_abbr IS NOT NULL AND canonical_abbr != '' AND canonical_abbr != 'main'
                LIMIT 20
                "#
            )
            .bind(proj_id)
            .fetch_all(pool)
            .await
            .unwrap_or_default();

            for c in alias_classes {
                let trimmed = c.trim().to_string();
                if !candidate_classes.contains(&trimmed) {
                    candidate_classes.push(trimmed);
                }
            }
        }

        let allow_tax = hint.map(Self::contains_tax_keywords).unwrap_or(false);

        // Tier 1: Retail Accumulation Class (`-A`, `(A)`, `AA`, or base retail class)
        for c in &candidate_classes {
            if Self::is_tier_1_retail_acc(c) {
                return Ok(Some(c.clone()));
            }
        }

        // Tier 2: Dividend Class (`-D`, `(D)`, `AD`, `DV`)
        for c in &candidate_classes {
            if Self::is_tier_2_dividend(c) {
                return Ok(Some(c.clone()));
            }
        }

        // Tier 3: Tax-advantaged classes (`SSF`, `RMF`, `ThaiESG`) - ONLY if hint explicitly contains tax keywords
        if allow_tax {
            for c in &candidate_classes {
                if Self::is_tax_class(c) {
                    return Ok(Some(c.clone()));
                }
            }
        }

        // Single-class fund or non-tax general class (e.g. SCBS&P500E, ES-GER)
        for c in &candidate_classes {
            if !Self::is_tax_class(c) {
                return Ok(Some(c.clone()));
            }
        }

        // Base proj_abbr_name from funds
        if let Ok(Some(row)) =
            sqlx::query("SELECT proj_abbr_name FROM funds WHERE proj_id = ?1 LIMIT 1")
                .bind(proj_id)
                .fetch_optional(pool)
                .await
        {
            let abbr: Option<String> = row.get("proj_abbr_name");
            if let Some(a) = abbr {
                if !a.trim().is_empty() {
                    return Ok(Some(a.trim().to_string()));
                }
            }
        }

        Ok(Some(proj_id.to_string()))
    }

    /// บันทึกธุรกรรม (Transaction) ลงฐานข้อมูล สำหรับ user_id (พร้อมระบุ Project ID และ Share Class อัตโนมัติ)
    /// คืนค่า true ถ้าเพิ่มสำเร็จ, false ถ้าเป็นรายการซ้ำ
    pub async fn insert_transaction(
        pool: &DbPool,
        user_id: &str,
        tx: &Transaction,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        // ถอดรหัส Project ID ถ้าเป็นชื่อย่อหรือชื่อเต็มจากโบรกเกอร์
        let resolved_proj_id = if tx.proj_id.starts_with('M') && tx.proj_id.contains('_') {
            tx.proj_id.clone()
        } else if let Ok(Some(pid)) = Self::resolve_project_id(pool, &tx.proj_id).await {
            pid
        } else {
            tx.proj_id.clone()
        };

        // ระบุ Share Class ตามราคาต่อหน่วย (unit_price) หากชื่อคลาสว่างหรือเป็นชื่อกองทุนหลัก (Bare Project Name)
        let mut resolved_fund_abbr = tx.fund_abbr.clone();
        if Self::is_bare_fund_name(tx.fund_abbr.as_deref(), &resolved_proj_id) {
            let hint = tx.note.as_deref().or(tx.fund_abbr.as_deref());
            if let Ok(Some(class_name)) = Self::resolve_share_class_by_price_with_hint(
                pool,
                &resolved_proj_id,
                &tx.trans_date,
                tx.unit_price,
                hint,
            )
            .await
            {
                resolved_fund_abbr = Some(class_name);
            }
        }

        let resolved_idem_key = if tx.idempotency_key.is_some() {
            tx.idempotency_key.clone()
        } else {
            Some(Transaction::compute_idempotency_key(
                user_id,
                tx.platform.as_str(),
                &resolved_proj_id,
                resolved_fund_abbr.as_deref(),
                &tx.trans_date,
                tx.trans_type.as_str(),
                &tx.units,
                &tx.total_amount,
                tx.note.as_deref(),
            ))
        };

        let res = sqlx::query(
            r#"
            INSERT INTO transactions (
                id, user_id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date,
                units, unit_price, total_amount, fee, note
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(user_id, idempotency_key) DO NOTHING
            "#,
        )
        .bind(&tx.id)
        .bind(user_id)
        .bind(&resolved_idem_key)
        .bind(&resolved_proj_id)
        .bind(&resolved_fund_abbr)
        .bind(tx.platform.as_str())
        .bind(tx.trans_type.as_str())
        .bind(&tx.trans_date)
        .bind(tx.units.to_string())
        .bind(tx.unit_price.to_string())
        .bind(tx.total_amount.to_string())
        .bind(tx.fee.to_string())
        .bind(&tx.note)
        .execute(pool)
        .await?;

        Ok(res.rows_affected() > 0)
    }

    /// บันทึกรายการธุรกรรมหลายรายการพร้อมกันใน Transaction เดียว (Batch Insert with Deduplication)
    /// คืนค่า (inserted_count, skipped_count)
    pub async fn insert_transactions_batch(
        pool: &DbPool,
        user_id: &str,
        txs: &[Transaction],
    ) -> Result<(usize, usize), Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = pool.begin().await?;
        let mut inserted_count = 0;
        let mut skipped_count = 0;

        for tx in txs {
            // ถอดรหัส Project ID ถ้าเป็นชื่อย่อหรือชื่อเต็มจากโบรกเกอร์
            let resolved_proj_id = if tx.proj_id.starts_with('M') && tx.proj_id.contains('_') {
                tx.proj_id.clone()
            } else if let Ok(Some(pid)) = Self::resolve_project_id(pool, &tx.proj_id).await {
                pid
            } else {
                tx.proj_id.clone()
            };

            // ระบุ Share Class ตามราคาต่อหน่วย (unit_price) หากชื่อคลาสว่างหรือเป็นชื่อกองทุนหลัก (Bare Project Name)
            let mut resolved_fund_abbr = tx.fund_abbr.clone();
            if Self::is_bare_fund_name(tx.fund_abbr.as_deref(), &resolved_proj_id) {
                let hint = tx.note.as_deref().or(tx.fund_abbr.as_deref());
                if let Ok(Some(class_name)) = Self::resolve_share_class_by_price_with_hint(
                    pool,
                    &resolved_proj_id,
                    &tx.trans_date,
                    tx.unit_price,
                    hint,
                )
                .await
                {
                    resolved_fund_abbr = Some(class_name);
                }
            }

            let resolved_idem_key = if tx.idempotency_key.is_some() {
                tx.idempotency_key.clone()
            } else {
                Some(Transaction::compute_idempotency_key(
                    user_id,
                    tx.platform.as_str(),
                    &resolved_proj_id,
                    resolved_fund_abbr.as_deref(),
                    &tx.trans_date,
                    tx.trans_type.as_str(),
                    &tx.units,
                    &tx.total_amount,
                    tx.note.as_deref(),
                ))
            };

            let res = sqlx::query(
                r#"
                INSERT INTO transactions (
                    id, user_id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date,
                    units, unit_price, total_amount, fee, note
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                ON CONFLICT(user_id, idempotency_key) DO NOTHING
                "#,
            )
            .bind(&tx.id)
            .bind(user_id)
            .bind(&resolved_idem_key)
            .bind(&resolved_proj_id)
            .bind(&resolved_fund_abbr)
            .bind(tx.platform.as_str())
            .bind(tx.trans_type.as_str())
            .bind(&tx.trans_date)
            .bind(tx.units.to_string())
            .bind(tx.unit_price.to_string())
            .bind(tx.total_amount.to_string())
            .bind(tx.fee.to_string())
            .bind(&tx.note)
            .execute(&mut *conn)
            .await?;

            if res.rows_affected() > 0 {
                inserted_count += 1;
            } else {
                skipped_count += 1;
            }
        }

        conn.commit().await?;
        Ok((inserted_count, skipped_count))
    }

    /// ดึงรายการธุรกรรมทั้งหมดของ user_id เรียงตามวันที่
    pub async fn get_all_transactions(
        pool: &DbPool,
        user_id: &str,
    ) -> Result<Vec<Transaction>, Box<dyn std::error::Error + Send + Sync>> {
        let rows = sqlx::query(
            r#"
            SELECT id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date,
                   units, unit_price, total_amount, fee, note
            FROM transactions
            WHERE user_id = ?1
            ORDER BY trans_date ASC, created_at ASC
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;

        let mut list = Vec::new();
        for row in rows {
            let id: String = row.get("id");
            let idempotency_key: Option<String> = row.get("idempotency_key");
            let proj_id: String = row.get("proj_id");
            let fund_abbr: Option<String> = row.get("fund_abbr");
            let platform_str: String = row.get("platform");
            let trans_type_str: String = row.get("trans_type");
            let trans_date: String = row.get("trans_date");
            let units_str: String = row.get("units");
            let unit_price_str: String = row.get("unit_price");
            let total_amount_str: String = row.get("total_amount");
            let fee_str: String = row.get("fee");
            let note: Option<String> = row.get("note");

            list.push(Transaction {
                id,
                idempotency_key,
                proj_id,
                fund_abbr,
                platform: Platform::from_str(&platform_str),
                trans_type: TransactionType::from_str(&trans_type_str),
                trans_date,
                units: Decimal::from_str(&units_str).unwrap_or(Decimal::ZERO),
                unit_price: Decimal::from_str(&unit_price_str).unwrap_or(Decimal::ZERO),
                total_amount: Decimal::from_str(&total_amount_str).unwrap_or(Decimal::ZERO),
                fee: Decimal::from_str(&fee_str).unwrap_or(Decimal::ZERO),
                note,
            });
        }

        // รวมรายการธุรกรรมหุ้นต่างประเทศ (US Stocks from stock_transactions)
        if let Ok(stock_rows) = sqlx::query(
            r#"
            SELECT id, idempotency_key, ticker, company_name, platform, trans_type, trans_date,
                   shares, price_usd, total_thb, fee_thb, exchange_rate, note
            FROM stock_transactions
            WHERE user_id = ?1
            ORDER BY trans_date ASC, created_at ASC
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
        {
            for row in stock_rows {
                let id: String = row.get("id");
                let idempotency_key: Option<String> = row.get("idempotency_key");
                let ticker: String = row.get("ticker");
                let platform_str: String = row.get("platform");
                let trans_type_str: String = row.get("trans_type");
                let trans_date: String = row.get("trans_date");
                let shares_str: String = row.get("shares");
                let price_usd_str: String = row.get("price_usd");
                let total_thb_str: String = row.get("total_thb");
                let fee_thb_str: String = row.get("fee_thb");
                let note: Option<String> = row.get("note");
                let exchange_rate: Option<String> = row.get("exchange_rate");

                let mut note_parts = Vec::new();
                if let Some(n) = note {
                    if !n.trim().is_empty() {
                        note_parts.push(n);
                    }
                }
                if let Some(fx) = exchange_rate {
                    if !fx.trim().is_empty() {
                        note_parts.push(format!("${} (FX {})", price_usd_str, fx));
                    }
                }
                let full_note = if note_parts.is_empty() {
                    None
                } else {
                    Some(note_parts.join(" | "))
                };

                list.push(Transaction {
                    id,
                    idempotency_key,
                    proj_id: ticker.clone(),
                    fund_abbr: Some(ticker),
                    platform: Platform::from_str(&platform_str),
                    trans_type: TransactionType::from_str(&trans_type_str),
                    trans_date,
                    units: Decimal::from_str(&shares_str).unwrap_or(Decimal::ZERO),
                    unit_price: Decimal::from_str(&price_usd_str).unwrap_or(Decimal::ZERO),
                    total_amount: Decimal::from_str(&total_thb_str).unwrap_or(Decimal::ZERO),
                    fee: Decimal::from_str(&fee_thb_str).unwrap_or(Decimal::ZERO),
                    note: full_note,
                });
            }
        }

        // เรียงตามวันที่ธุรกรรม
        list.sort_by(|a, b| a.trans_date.cmp(&b.trans_date));

        Ok(list)
    }

    /// ค้นหากองทุนจากฐานข้อมูล (จากชื่อย่อ, ชนิดหน่วยลงทุน/Class, หรือชื่อเต็ม)
    pub async fn search_funds(
        pool: &DbPool,
        query: &str,
        limit: i64,
    ) -> Result<Vec<crate::db::schema::FundSearchResult>, Box<dyn std::error::Error + Send + Sync>>
    {
        let q_clean = query.trim();
        let pattern = format!("%{}%", q_clean);
        let prefix = format!("{}%", q_clean);
        let q_norm = q_clean.replace(&['&', '-', '(', ')', ' '][..], "");
        let norm_pattern = format!("%{}%", q_norm);

        let rows = sqlx::query(
            r#"
            WITH matched_funds AS (
                -- 1. Direct match on funds table
                SELECT 
                    f.proj_id, 
                    f.proj_abbr_name, 
                    f.proj_name_th, 
                    f.proj_name_en, 
                    f.last_nav, 
                    f.last_nav_date,
                    1 AS priority
                FROM funds f
                WHERE f.proj_abbr_name LIKE ?1 OR f.proj_name_th LIKE ?1 OR f.proj_name_en LIKE ?1 OR f.proj_id LIKE ?1

                UNION

                -- 2. Match on fund_aliases (class tickers, aliases e.g. SCBS&P500E, SCBNDQ(E))
                SELECT 
                    a.proj_id, 
                    a.canonical_abbr AS proj_abbr_name, 
                    f.proj_name_th, 
                    f.proj_name_en, 
                    COALESCE(
                        (SELECT nh.nav FROM fund_nav_history nh WHERE nh.proj_id = a.proj_id AND nh.fund_class_name = a.canonical_abbr ORDER BY nh.nav_date DESC LIMIT 1),
                        f.last_nav
                    ) AS last_nav, 
                    COALESCE(
                        (SELECT nh.nav_date FROM fund_nav_history nh WHERE nh.proj_id = a.proj_id AND nh.fund_class_name = a.canonical_abbr ORDER BY nh.nav_date DESC LIMIT 1),
                        f.last_nav_date
                    ) AS last_nav_date,
                    2 AS priority
                FROM fund_aliases a
                JOIN funds f ON a.proj_id = f.proj_id
                WHERE a.alias LIKE ?1 OR a.canonical_abbr LIKE ?1 OR a.alias LIKE ?2

                UNION

                -- 3. Match on stock_prices (US Stocks e.g. NVDA, UNH, NVO)
                SELECT
                    sp.ticker AS proj_id,
                    sp.ticker AS proj_abbr_name,
                    sp.ticker AS proj_name_th,
                    sp.ticker AS proj_name_en,
                    sp.price AS last_nav,
                    sp.quote_date AS last_nav_date,
                    2 AS priority
                FROM stock_prices sp
                WHERE sp.ticker LIKE ?1 OR sp.ticker LIKE ?2
            )
            SELECT proj_id, proj_abbr_name, proj_name_th, proj_name_en, last_nav, last_nav_date
            FROM (
                SELECT proj_id, proj_abbr_name, proj_name_th, proj_name_en, last_nav, last_nav_date, MIN(priority) as best_prio
                FROM matched_funds
                GROUP BY proj_id, UPPER(proj_abbr_name)
            )
            ORDER BY 
                CASE 
                    WHEN UPPER(proj_abbr_name) = UPPER(?3) THEN 1
                    WHEN UPPER(proj_abbr_name) LIKE UPPER(?4) THEN 2
                    ELSE 3
                END,
                best_prio ASC,
                proj_abbr_name ASC
            LIMIT ?5
            "#,
        )
        .bind(&pattern)
        .bind(&norm_pattern)
        .bind(q_clean)
        .bind(&prefix)
        .bind(limit)
        .fetch_all(pool)
        .await?;

        let mut results = Vec::new();
        for row in rows {
            results.push(crate::db::schema::FundSearchResult {
                proj_id: row.get("proj_id"),
                proj_abbr_name: row.get("proj_abbr_name"),
                proj_name_th: row.get("proj_name_th"),
                proj_name_en: row.get("proj_name_en"),
                last_nav: row.get("last_nav"),
                last_nav_date: row.get("last_nav_date"),
            });
        }

        Ok(results)
    }

    /// ดึงรหัส proj_id ของกองทุนทั้งหมดที่ผู้ใช้เคยทำรายการซื้อขาย เพื่อใช้ sync NAV
    pub async fn get_unique_held_fund_ids(
        pool: &DbPool,
    ) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
        let rows = sqlx::query("SELECT DISTINCT proj_id FROM transactions")
            .fetch_all(pool)
            .await?;

        let mut list = Vec::new();
        for row in rows {
            let pid: String = row.get("proj_id");
            list.push(pid);
        }
        Ok(list)
    }

    /// อัปเดตรายการธุรกรรมสำหรับ user_id
    pub async fn update_transaction(
        pool: &DbPool,
        user_id: &str,
        id: &str,
        tx: &Transaction,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let res = sqlx::query(
            r#"
            UPDATE transactions
            SET proj_id = ?1,
                fund_abbr = ?2,
                platform = ?3,
                trans_type = ?4,
                trans_date = ?5,
                units = ?6,
                unit_price = ?7,
                total_amount = ?8,
                fee = ?9,
                note = ?10,
                idempotency_key = ?11
            WHERE id = ?12 AND user_id = ?13
            "#,
        )
        .bind(&tx.proj_id)
        .bind(&tx.fund_abbr)
        .bind(tx.platform.as_str())
        .bind(tx.trans_type.as_str())
        .bind(&tx.trans_date)
        .bind(tx.units.to_string())
        .bind(tx.unit_price.to_string())
        .bind(tx.total_amount.to_string())
        .bind(tx.fee.to_string())
        .bind(&tx.note)
        .bind(&tx.idempotency_key)
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;

        if res.rows_affected() > 0 {
            return Ok(true);
        }

        // ถ้าไม่พบใน transactions ให้ลองอัปเดตใน stock_transactions
        let res_stock = sqlx::query(
            r#"
            UPDATE stock_transactions
            SET ticker = ?1,
                platform = ?2,
                trans_type = ?3,
                trans_date = ?4,
                shares = ?5,
                price_usd = ?6,
                total_thb = ?7,
                fee_thb = ?8,
                note = ?9
            WHERE id = ?10 AND user_id = ?11
            "#,
        )
        .bind(&tx.proj_id)
        .bind(tx.platform.as_str())
        .bind(tx.trans_type.as_str())
        .bind(&tx.trans_date)
        .bind(tx.units.to_string())
        .bind(tx.unit_price.to_string())
        .bind(tx.total_amount.to_string())
        .bind(tx.fee.to_string())
        .bind(&tx.note)
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;

        Ok(res_stock.rows_affected() > 0)
    }

    /// ลบรายการธุรกรรมสำหรับ user_id
    pub async fn delete_transaction(
        pool: &DbPool,
        user_id: &str,
        id: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let res = sqlx::query("DELETE FROM transactions WHERE id = ?1 AND user_id = ?2")
            .bind(id)
            .bind(user_id)
            .execute(pool)
            .await?;

        if res.rows_affected() > 0 {
            return Ok(true);
        }

        let res_stock =
            sqlx::query("DELETE FROM stock_transactions WHERE id = ?1 AND user_id = ?2")
                .bind(id)
                .bind(user_id)
                .execute(pool)
                .await?;

        Ok(res_stock.rows_affected() > 0)
    }

    /// ลบรายการธุรกรรมหลายรายการพร้อมกันในคราวเดียวสำหรับ user_id
    pub async fn delete_transactions_bulk(
        pool: &DbPool,
        user_id: &str,
        ids: &[String],
    ) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
        if ids.is_empty() {
            return Ok(0);
        }

        let mut tx = pool.begin().await?;
        let mut total_deleted = 0;
        for id in ids {
            let res = sqlx::query("DELETE FROM transactions WHERE id = ?1 AND user_id = ?2")
                .bind(id)
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            if res.rows_affected() > 0 {
                total_deleted += res.rows_affected();
            } else {
                let res_stock =
                    sqlx::query("DELETE FROM stock_transactions WHERE id = ?1 AND user_id = ?2")
                        .bind(id)
                        .bind(user_id)
                        .execute(&mut *tx)
                        .await?;
                total_deleted += res_stock.rows_affected();
            }
        }
        tx.commit().await?;

        Ok(total_deleted)
    }

    /// ดึงการตั้งค่าของผู้ใช้
    pub async fn get_user_settings(
        pool: &DbPool,
        user_id: &str,
    ) -> Result<UserSettings, Box<dyn std::error::Error + Send + Sync>> {
        let row = sqlx::query(
            r#"
            SELECT user_id, gmail_account, gmail_app_password, dob_day, dob_month,
                   dob_year_ce, dob_year_be, national_id_last5, custom_pdf_passwords,
                   auto_sync_enabled, last_sync_at
            FROM user_settings
            WHERE user_id = ?1
            "#,
        )
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = row {
            let auto_sync: i64 = r.get("auto_sync_enabled");
            Ok(UserSettings {
                user_id: r.get("user_id"),
                gmail_account: r.get("gmail_account"),
                gmail_app_password: r.get("gmail_app_password"),
                dob_day: r.get("dob_day"),
                dob_month: r.get("dob_month"),
                dob_year_ce: r.get("dob_year_ce"),
                dob_year_be: r.get("dob_year_be"),
                national_id_last5: r.get("national_id_last5"),
                custom_pdf_passwords: r.get("custom_pdf_passwords"),
                auto_sync_enabled: auto_sync != 0,
                last_sync_at: r.get("last_sync_at"),
            })
        } else {
            Ok(UserSettings {
                user_id: user_id.to_string(),
                ..Default::default()
            })
        }
    }

    /// บันทึกหรืออัปเดตการตั้งค่าของผู้ใช้
    pub async fn upsert_user_settings(
        pool: &DbPool,
        settings: &UserSettings,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        sqlx::query(
            r#"
            INSERT INTO user_settings (
                user_id, gmail_account, gmail_app_password, dob_day, dob_month,
                dob_year_ce, dob_year_be, national_id_last5, custom_pdf_passwords,
                auto_sync_enabled, updated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, CURRENT_TIMESTAMP)
            ON CONFLICT(user_id) DO UPDATE SET
                gmail_account = COALESCE(?2, gmail_account),
                gmail_app_password = CASE 
                    WHEN ?3 IS NOT NULL AND ?3 != '********' AND ?3 != '' THEN ?3 
                    ELSE gmail_app_password 
                END,
                dob_day = COALESCE(?4, dob_day),
                dob_month = COALESCE(?5, dob_month),
                dob_year_ce = COALESCE(?6, dob_year_ce),
                dob_year_be = COALESCE(?7, dob_year_be),
                national_id_last5 = COALESCE(?8, national_id_last5),
                custom_pdf_passwords = COALESCE(?9, custom_pdf_passwords),
                auto_sync_enabled = ?10,
                updated_at = CURRENT_TIMESTAMP
            "#,
        )
        .bind(&settings.user_id)
        .bind(&settings.gmail_account)
        .bind(&settings.gmail_app_password)
        .bind(&settings.dob_day)
        .bind(&settings.dob_month)
        .bind(&settings.dob_year_ce)
        .bind(&settings.dob_year_be)
        .bind(&settings.national_id_last5)
        .bind(&settings.custom_pdf_passwords)
        .bind(if settings.auto_sync_enabled { 1 } else { 0 })
        .execute(pool)
        .await?;

        Ok(())
    }

    /// ดึงรายการสถานะการถือครองกองทุนสำรองเลี้ยงชีพ (PVD Latest Positions) สำหรับ user_id
    pub async fn get_pvd_positions(
        pool: &DbPool,
        user_id: &str,
    ) -> Result<Vec<PvdPosition>, Box<dyn std::error::Error + Send + Sync>> {
        let rows = sqlx::query(
            r#"
            SELECT id, user_id, policy_code, policy_name, as_of_date,
                   units, nav, cost, market_value, unrealized_pl, unrealized_pl_pct, statement_file
            FROM pvd_positions
            WHERE user_id = ?1
            ORDER BY policy_code ASC
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;

        let positions = rows
            .into_iter()
            .map(|r| {
                let units_str: String = r.get("units");
                let nav_str: String = r.get("nav");
                let cost_str: String = r.get("cost");
                let mval_str: String = r.get("market_value");
                let upl_str: String = r.get("unrealized_pl");
                let upl_pct_str: String = r.get("unrealized_pl_pct");

                PvdPosition {
                    id: r.get("id"),
                    user_id: r.get("user_id"),
                    policy_code: r.get("policy_code"),
                    policy_name: r.get("policy_name"),
                    as_of_date: r.get("as_of_date"),
                    units: Decimal::from_str(&units_str).unwrap_or(Decimal::ZERO),
                    nav: Decimal::from_str(&nav_str).unwrap_or(Decimal::ZERO),
                    cost: Decimal::from_str(&cost_str).unwrap_or(Decimal::ZERO),
                    market_value: Decimal::from_str(&mval_str).unwrap_or(Decimal::ZERO),
                    unrealized_pl: Decimal::from_str(&upl_str).unwrap_or(Decimal::ZERO),
                    unrealized_pl_pct: Decimal::from_str(&upl_pct_str).unwrap_or(Decimal::ZERO),
                    statement_file: r.get("statement_file"),
                }
            })
            .collect();

        Ok(positions)
    }

    /// ดึง NAV ตามวันที่กำหนด จาก fund_nav_history (หรือ fallback ไปยัง last_nav)
    pub async fn get_nav_by_date(
        pool: &DbPool,
        proj_id: &str,
        date: &str,
        fund_abbr: Option<&str>,
    ) -> Result<Option<NavByDateResult>, Box<dyn std::error::Error + Send + Sync>> {
        let trimmed_id = proj_id.trim();
        let target_proj_id = if let Ok(Some(row)) = sqlx::query(
            "SELECT proj_id FROM fund_aliases WHERE alias = ?1 OR canonical_abbr = ?1
             UNION
             SELECT proj_id FROM funds WHERE UPPER(proj_abbr_name) = UPPER(?1) OR proj_id = ?1
             LIMIT 1",
        )
        .bind(trimmed_id)
        .fetch_optional(pool)
        .await
        {
            row.get::<String, _>("proj_id")
        } else {
            trimmed_id.to_string()
        };

        let effective_abbr = fund_abbr.unwrap_or("").trim();
        let class_filter = if !effective_abbr.is_empty() {
            effective_abbr
        } else if trimmed_id != target_proj_id {
            trimmed_id
        } else {
            ""
        };

        let history_row = sqlx::query(
            r#"
            SELECT 
                CASE 
                    WHEN CAST(sell_price AS REAL) > 0 THEN sell_price
                    WHEN CAST(nav AS REAL) > 0 THEN nav
                    ELSE '0'
                END as nav,
                nav_date
            FROM fund_nav_history
            WHERE proj_id = ?1 AND nav_date <= ?2
              AND (
                  ?3 = '' OR ?3 IS NULL
                  OR fund_class_name = ?3
                  OR fund_class_name = (SELECT canonical_abbr FROM fund_aliases WHERE alias = ?3 LIMIT 1)
                  OR fund_class_name = (SELECT proj_abbr_name FROM funds WHERE proj_id = ?1 LIMIT 1)
                  OR fund_class_name = 'main'
                  OR fund_class_name = ''
              )
              AND (CAST(sell_price AS REAL) > 0 OR CAST(nav AS REAL) > 0)
            ORDER BY 
              (CASE 
                  WHEN fund_class_name = ?3 OR fund_class_name = (SELECT canonical_abbr FROM fund_aliases WHERE alias = ?3 LIMIT 1) THEN 1 
                  WHEN fund_class_name = (SELECT proj_abbr_name FROM funds WHERE proj_id = ?1 LIMIT 1) THEN 2
                  WHEN fund_class_name = 'main' OR fund_class_name = '' THEN 3
                  ELSE 4 
               END) ASC,
              nav_date DESC
            LIMIT 1
            "#,
        )
        .bind(&target_proj_id)
        .bind(date)
        .bind(class_filter)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = history_row {
            let nav_str: String = r.get("nav");
            let nav_date: String = r.get("nav_date");
            if let Ok(nav) = Decimal::from_str(&nav_str) {
                let is_exact = nav_date == date;
                return Ok(Some(NavByDateResult {
                    nav,
                    nav_date,
                    nav_source: "SEC_HISTORY".to_string(),
                    is_exact_date: is_exact,
                }));
            }
        }

        let fund_row = sqlx::query(
            r#"
            SELECT last_nav, last_nav_date
            FROM funds
            WHERE (proj_id = ?1 OR UPPER(proj_abbr_name) = UPPER(?1))
              AND last_nav IS NOT NULL AND last_nav != 'None' AND last_nav != '' AND last_nav != '0'
            LIMIT 1
            "#,
        )
        .bind(proj_id)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = fund_row {
            let nav_str: Option<String> = r.get("last_nav");
            let nav_date: Option<String> = r.get("last_nav_date");
            if let Some(s) = nav_str {
                if let Ok(nav) = Decimal::from_str(&s) {
                    return Ok(Some(NavByDateResult {
                        nav,
                        nav_date: nav_date.unwrap_or_else(|| date.to_string()),
                        nav_source: "SEC_LATEST".to_string(),
                        is_exact_date: false,
                    }));
                }
            }
        }

        Ok(None)
    }

    /// ดึงรายการวันที่ที่มีการประกาศ NAV ในเดือนนั้นๆ สำหรับ Highlight ในปฏิทิน
    pub async fn get_nav_dates_for_month(
        pool: &DbPool,
        proj_id: &str,
        month: &str,
        fund_abbr: Option<&str>,
    ) -> Result<std::collections::HashMap<String, String>, Box<dyn std::error::Error + Send + Sync>>
    {
        let trimmed_id = proj_id.trim();
        let target_proj_id = if let Ok(Some(row)) = sqlx::query(
            "SELECT proj_id FROM fund_aliases WHERE alias = ?1 OR canonical_abbr = ?1
             UNION
             SELECT proj_id FROM funds WHERE UPPER(proj_abbr_name) = UPPER(?1) OR proj_id = ?1
             LIMIT 1",
        )
        .bind(trimmed_id)
        .fetch_optional(pool)
        .await
        {
            row.get::<String, _>("proj_id")
        } else {
            trimmed_id.to_string()
        };

        let effective_abbr = fund_abbr.unwrap_or("").trim();
        let class_filter = if !effective_abbr.is_empty() {
            effective_abbr
        } else if trimmed_id != target_proj_id {
            trimmed_id
        } else {
            ""
        };

        let month_pattern = format!("{}%", month.trim());
        let rows = sqlx::query(
            r#"
            SELECT nav_date, fund_class_name,
                   CASE 
                       WHEN CAST(sell_price AS REAL) > 0 THEN sell_price
                       WHEN CAST(nav AS REAL) > 0 THEN nav
                       ELSE '0'
                   END as effective_nav
            FROM fund_nav_history
            WHERE proj_id = ?1 AND nav_date LIKE ?2
              AND (
                  ?3 = '' OR ?3 IS NULL
                  OR fund_class_name = ?3
                  OR fund_class_name = (SELECT canonical_abbr FROM fund_aliases WHERE alias = ?3 LIMIT 1)
                  OR fund_class_name = (SELECT proj_abbr_name FROM funds WHERE proj_id = ?1 LIMIT 1)
                  OR fund_class_name = 'main'
                  OR fund_class_name = ''
              )
              AND (CAST(sell_price AS REAL) > 0 OR CAST(nav AS REAL) > 0)
            ORDER BY 
              nav_date ASC,
              (CASE 
                  WHEN fund_class_name = ?3 OR fund_class_name = (SELECT canonical_abbr FROM fund_aliases WHERE alias = ?3 LIMIT 1) THEN 1 
                  WHEN fund_class_name = (SELECT proj_abbr_name FROM funds WHERE proj_id = ?1 LIMIT 1) THEN 2
                  WHEN fund_class_name = 'main' OR fund_class_name = '' THEN 3
                  ELSE 4 
               END) ASC
            "#,
        )
        .bind(&target_proj_id)
        .bind(&month_pattern)
        .bind(class_filter)
        .fetch_all(pool)
        .await?;

        let mut map = std::collections::HashMap::new();
        for r in rows {
            let date: String = r.get("nav_date");
            let nav: String = r.get("effective_nav");
            if nav != "0" && nav != "0.0000" && !nav.is_empty() {
                map.entry(date).or_insert(nav);
            }
        }

        Ok(map)
    }

    /// ดึงคำแนะนำกองทุนที่ใกล้เคียงจากฐานข้อมูล SEC
    pub async fn get_fund_suggestions(
        pool: &DbPool,
        query: &str,
        limit: i64,
    ) -> Result<Vec<FundSuggestion>, Box<dyn std::error::Error + Send + Sync>> {
        let trimmed = query.trim();
        let pattern = format!("%{}%", trimmed);
        let rows = sqlx::query(
            r#"
            SELECT proj_id, proj_abbr_name, proj_name_th, proj_name_en, last_nav
            FROM funds
            WHERE proj_abbr_name LIKE ?1 OR proj_name_en LIKE ?1 OR proj_name_th LIKE ?1
            ORDER BY
                CASE WHEN proj_abbr_name LIKE ?2 THEN 1 ELSE 2 END,
                proj_abbr_name ASC
            LIMIT ?3
            "#,
        )
        .bind(&pattern)
        .bind(format!("{}%", trimmed))
        .bind(limit)
        .fetch_all(pool)
        .await?;

        let mut res = Vec::new();
        for r in rows {
            res.push(FundSuggestion {
                proj_id: r.get("proj_id"),
                fund_abbr: r
                    .get::<Option<String>, _>("proj_abbr_name")
                    .unwrap_or_default(),
                fund_name_th: r.get("proj_name_th"),
                fund_name_en: r.get("proj_name_en"),
                last_nav: r.get("last_nav"),
            });
        }
        Ok(res)
    }

    /// ดึงรายการธุรกรรมที่รอการยืนยัน (Pending Transactions) สำหรับ Staged Import
    pub async fn get_pending_transactions(
        pool: &DbPool,
        user_id: &str,
        status_filter: Option<&str>,
    ) -> Result<Vec<PendingTransaction>, Box<dyn std::error::Error + Send + Sync>> {
        let status = status_filter.unwrap_or("PENDING");
        let rows = sqlx::query(
            r#"
            SELECT id, user_id, sync_batch_id, source_file, source_email, platform,
                   raw_fund_name, proj_id, fund_abbr, fund_name_th, fund_name_en,
                   match_confidence, trans_type, trans_date, units, unit_price,
                   nav_source, total_amount, fee, note, status, created_at
            FROM pending_transactions
            WHERE user_id = ?1 AND status = ?2
            ORDER BY trans_date DESC, created_at DESC
            "#,
        )
        .bind(user_id)
        .bind(status)
        .fetch_all(pool)
        .await?;

        let mut list = Vec::new();
        for r in rows {
            let units_str: String = r.get("units");
            let price_str: String = r.get("unit_price");
            let amount_str: String = r.get("total_amount");
            let fee_str: String = r.get("fee");
            let raw_fund: String = r.get("raw_fund_name");
            let match_conf: String = r.get("match_confidence");
            let proj_id: Option<String> = r.get("proj_id");

            let suggestions = if proj_id.is_none() || match_conf == "NONE" {
                Self::get_fund_suggestions(pool, &raw_fund, 3)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            list.push(PendingTransaction {
                id: r.get("id"),
                user_id: r.get("user_id"),
                sync_batch_id: r.get("sync_batch_id"),
                source_file: r.get("source_file"),
                source_email: r.get("source_email"),
                platform: r.get("platform"),
                raw_fund_name: raw_fund,
                proj_id,
                fund_abbr: r.get("fund_abbr"),
                fund_name_th: r.get("fund_name_th"),
                fund_name_en: r.get("fund_name_en"),
                match_confidence: match_conf,
                trans_type: r.get("trans_type"),
                trans_date: r.get("trans_date"),
                units: Decimal::from_str(&units_str).unwrap_or(Decimal::ZERO),
                unit_price: Decimal::from_str(&price_str).unwrap_or(Decimal::ZERO),
                nav_source: r.get("nav_source"),
                total_amount: Decimal::from_str(&amount_str).unwrap_or(Decimal::ZERO),
                fee: Decimal::from_str(&fee_str).unwrap_or(Decimal::ZERO),
                note: r.get("note"),
                status: r.get("status"),
                suggestions,
                created_at: r.get("created_at"),
            });
        }

        Ok(list)
    }

    /// เพิ่มรายการ Pending ด้วยตัวเอง (Manual Entry ในหน้า Review)
    pub async fn insert_pending_transaction(
        pool: &DbPool,
        user_id: &str,
        p: &crate::domain::CreatePendingPayload,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let id = uuid::Uuid::new_v4().to_string();
        let sync_batch_id = p
            .sync_batch_id
            .clone()
            .unwrap_or_else(|| "manual".to_string());
        let source_file = p
            .source_file
            .clone()
            .unwrap_or_else(|| "MANUAL_ENTRY".to_string());
        let fee = p.fee.unwrap_or(Decimal::ZERO).max(Decimal::ZERO);
        let total = p.total_amount.unwrap_or_else(|| {
            match TransactionType::try_from_str(&p.trans_type) {
                Ok(t_type) => Transaction::compute_total_amount(&t_type, p.units, p.unit_price, fee),
                Err(_) => (p.units * p.unit_price).round_dp(2),
            }
        });
        let match_confidence = if p.proj_id.is_some() { "EXACT" } else { "NONE" };

        sqlx::query(
            r#"
            INSERT INTO pending_transactions (
                id, user_id, sync_batch_id, source_file, source_email, platform,
                raw_fund_name, proj_id, fund_abbr, match_confidence, trans_type,
                trans_date, units, unit_price, nav_source, total_amount, fee, note, status
            ) VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'MANUAL', ?14, ?15, ?16, 'PENDING')
            "#,
        )
        .bind(&id)
        .bind(user_id)
        .bind(&sync_batch_id)
        .bind(&source_file)
        .bind(&p.platform)
        .bind(&p.raw_fund_name)
        .bind(&p.proj_id)
        .bind(&p.fund_abbr)
        .bind(match_confidence)
        .bind(&p.trans_type)
        .bind(&p.trans_date)
        .bind(format!("{:.4}", p.units.round_dp(4)))
        .bind(format!("{:.4}", p.unit_price.round_dp(4)))
        .bind(format!("{:.2}", total.round_dp(2)))
        .bind(format!("{:.2}", fee.round_dp(2)))
        .bind(&p.note)
        .execute(pool)
        .await?;

        Ok(id)
    }

    /// เพิ่มรายการ Pending เป็นชุด (Batch Staging จาก Universal Importer หรือ Multi-row Manual Entry)
    pub async fn insert_pending_transactions_batch(
        pool: &DbPool,
        user_id: &str,
        batch: &[crate::domain::CreatePendingPayload],
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        let mut tx = pool.begin().await?;
        let mut inserted_count = 0;

        for p in batch {
            let id = uuid::Uuid::new_v4().to_string();
            let sync_batch_id = p
                .sync_batch_id
                .clone()
                .unwrap_or_else(|| "universal_import".to_string());
            let source_file = p
                .source_file
                .clone()
                .unwrap_or_else(|| "STATEMENT_IMPORT".to_string());
            let fee = p.fee.unwrap_or(Decimal::ZERO).max(Decimal::ZERO);
            let total = p.total_amount.unwrap_or_else(|| {
                match TransactionType::try_from_str(&p.trans_type) {
                    Ok(t_type) => {
                        Transaction::compute_total_amount(&t_type, p.units, p.unit_price, fee)
                    }
                    Err(_) => (p.units * p.unit_price).round_dp(2),
                }
            });

            let mut resolved_proj_id = p.proj_id.clone();
            let mut resolved_fund_abbr = p.fund_abbr.clone();
            let mut match_confidence = if resolved_proj_id.is_some() {
                "EXACT"
            } else {
                "NONE"
            };

            if resolved_proj_id.is_none() {
                let candidate = p.fund_abbr.as_deref().unwrap_or(&p.raw_fund_name);
                // 1. Check fund_aliases first (handles share classes e.g. SCBS&P500E, NDQ(E))
                if let Ok(Some(row)) = sqlx::query(
                    r#"
                    SELECT a.proj_id, a.canonical_abbr AS proj_abbr_name
                    FROM fund_aliases a
                    JOIN funds f ON a.proj_id = f.proj_id
                    WHERE UPPER(a.alias) = UPPER(?1) OR UPPER(a.canonical_abbr) = UPPER(?1)
                    LIMIT 1
                    "#,
                )
                .bind(candidate)
                .fetch_optional(&mut *tx)
                .await {
                    resolved_proj_id = Some(row.get("proj_id"));
                    resolved_fund_abbr = Some(row.get("proj_abbr_name"));
                    match_confidence = "EXACT";
                } else if let Ok(Some(row)) = sqlx::query(
                    "SELECT proj_id, proj_abbr_name FROM funds WHERE UPPER(proj_abbr_name) = UPPER(?1) OR proj_id = ?1 LIMIT 1"
                )
                .bind(candidate)
                .fetch_optional(&mut *tx)
                .await {
                    resolved_proj_id = Some(row.get("proj_id"));
                    resolved_fund_abbr = row.get("proj_abbr_name");
                    match_confidence = "EXACT";
                } else if let Ok(Some(pid)) = Self::resolve_project_id(pool, candidate).await {
                    resolved_proj_id = Some(pid);
                    match_confidence = "EXACT";
                }
            }

            // Price-assisted share class resolution
            if let Some(ref pid) = resolved_proj_id {
                if Self::is_bare_fund_name(resolved_fund_abbr.as_deref(), pid) {
                    let hint = p.raw_fund_name.as_str();
                    if let Ok(Some(class_name)) = Self::resolve_share_class_by_price_with_hint(
                        pool,
                        pid,
                        &p.trans_date,
                        p.unit_price,
                        Some(hint),
                    )
                    .await
                    {
                        resolved_fund_abbr = Some(class_name);
                    }
                }
            }

            sqlx::query(
                r#"
                INSERT INTO pending_transactions (
                    id, user_id, sync_batch_id, source_file, source_email, platform,
                    raw_fund_name, proj_id, fund_abbr, match_confidence, trans_type,
                    trans_date, units, unit_price, nav_source, total_amount, fee, note, status
                ) VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'MANUAL', ?14, ?15, ?16, 'PENDING')
                "#,
            )
            .bind(&id)
            .bind(user_id)
            .bind(&sync_batch_id)
            .bind(&source_file)
            .bind(&p.platform)
            .bind(&p.raw_fund_name)
            .bind(&resolved_proj_id)
            .bind(&resolved_fund_abbr)
            .bind(match_confidence)
            .bind(&p.trans_type)
            .bind(&p.trans_date)
            .bind(format!("{:.4}", p.units.round_dp(4)))
            .bind(format!("{:.4}", p.unit_price.round_dp(4)))
            .bind(format!("{:.2}", total.round_dp(2)))
            .bind(format!("{:.2}", fee.round_dp(2)))
            .bind(&p.note)
            .execute(&mut *tx)
            .await?;

            inserted_count += 1;
        }

        tx.commit().await?;
        Ok(inserted_count)
    }

    /// แก้ไขข้อมูลรายการ Pending Transaction
    pub async fn update_pending_transaction(
        pool: &DbPool,
        id: &str,
        user_id: &str,
        patch: &PendingPatch,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let existing = sqlx::query(
            "SELECT id, proj_id, fund_abbr, trans_type, trans_date, units, unit_price, total_amount, fee, platform, note, source_file, source_email FROM pending_transactions WHERE id = ?1 AND user_id = ?2",
        )
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        let row = match existing {
            Some(r) => r,
            None => return Ok(false),
        };

        let proj_id = patch.proj_id.clone().or_else(|| row.get("proj_id"));
        let fund_abbr = patch.fund_abbr.clone().or_else(|| row.get("fund_abbr"));
        let fund_name_th = patch.fund_name_th.clone();
        let fund_name_en = patch.fund_name_en.clone();
        let existing_trans_type_str: String = row.get("trans_type");
        let was_unknown = TransactionType::try_from_str(&existing_trans_type_str).is_err();
        let trans_type = patch
            .trans_type
            .clone()
            .unwrap_or(existing_trans_type_str);
        let trans_date = patch
            .trans_date
            .clone()
            .unwrap_or_else(|| row.get("trans_date"));
        let platform = patch
            .platform
            .clone()
            .unwrap_or_else(|| row.get("platform"));
        let note = patch.note.clone().or_else(|| row.get("note"));

        let units_str = patch
            .units
            .map(|u| format!("{:.4}", u.round_dp(4)))
            .unwrap_or_else(|| row.get("units"));
        let price_str = patch
            .unit_price
            .map(|p| format!("{:.4}", p.round_dp(4)))
            .unwrap_or_else(|| row.get("unit_price"));
        let fee_str = patch
            .fee
            .map(|f| format!("{:.2}", f.max(Decimal::ZERO).round_dp(2)))
            .unwrap_or_else(|| row.get("fee"));

        let source_file: Option<String> = row.get("source_file");
        let source_email: Option<String> = row.get("source_email");
        let is_statement = {
            let sf = source_file.as_deref().unwrap_or("").trim();
            let se = source_email.as_deref().unwrap_or("").trim();
            (!sf.is_empty() && sf != "MANUAL_ENTRY" && sf != "MANUAL_BATCH_ENTRY") || !se.is_empty()
        };

        let existing_units_str: String = row.get("units");
        let existing_units = Decimal::from_str(&existing_units_str).unwrap_or(Decimal::ZERO);
        let existing_total_str: String = row.get("total_amount");
        let existing_total = Decimal::from_str(&existing_total_str).unwrap_or(Decimal::ZERO);
        let u = Decimal::from_str(&units_str).unwrap_or(Decimal::ZERO);
        let p = Decimal::from_str(&price_str).unwrap_or(Decimal::ZERO);
        let f = Decimal::from_str(&fee_str).unwrap_or(Decimal::ZERO);
        let parsed_type = TransactionType::try_from_str(&trans_type).ok();

        let compute_for_type = |u_val: Decimal, p_val: Decimal, f_val: Decimal| -> Decimal {
            match parsed_type.as_ref() {
                Some(t_type) => Transaction::compute_total_amount(t_type, u_val, p_val, f_val),
                None => (u_val * p_val).round_dp(2),
            }
        };

        // Golden Rule:
        // - แถวจาก statement ที่ให้มาทั้ง units และ total_amount แล้ว: คงทั้งสองค่าไว้ (แก้ fee/price ไม่เขียนทับ statement)
        // - แถวจาก statement ที่ขาด units (เช่น 0): คง total_amount แล้วเติม units ที่ขาด
        // - ถ้าส่ง patch.units มา (เช่น {units: 200, fee: 10}) หรือเป็นแถวกรอกเอง (!is_statement) หรือยังไม่มี total_amount: คำนวณ total_amount ใหม่ปัด 2 ตำแหน่ง
        let (final_units_str, total_str) = if let Some(tot) = patch.total_amount {
            (units_str, format!("{:.2}", tot.round_dp(2)))
        } else if patch.units.is_some()
            || (patch.trans_type.is_some() && was_unknown && u > Decimal::ZERO && p > Decimal::ZERO)
        {
            let computed = compute_for_type(u, p, f);
            (units_str, format!("{:.2}", computed))
        } else if patch.fee.is_some() || patch.trans_type.is_some() || patch.unit_price.is_some() {
            if is_statement && existing_total > Decimal::ZERO {
                if existing_units > Decimal::ZERO {
                    // Statement มีทั้งจำนวนหน่วยและยอดเงินครบแล้ว: คงทั้งสองค่าไว้
                    (units_str, existing_total_str)
                } else {
                    // Statement ขาด units: คำนวณเฉพาะส่วนที่ไม่มีมา
                    let next_units_str = if p > Decimal::ZERO {
                        let adj = match parsed_type.as_ref() {
                            Some(TransactionType::Sell) => {
                                (existing_total + f.max(Decimal::ZERO)) / p
                            }
                            Some(TransactionType::Buy | TransactionType::Dividend) => {
                                (existing_total - f.max(Decimal::ZERO)).max(Decimal::ZERO) / p
                            }
                            None => existing_total.max(Decimal::ZERO) / p,
                        };
                        format!("{:.4}", adj.round_dp(4))
                    } else {
                        units_str
                    };
                    (next_units_str, existing_total_str)
                }
            } else if u > Decimal::ZERO && p > Decimal::ZERO {
                let computed = compute_for_type(u, p, f);
                (units_str, format!("{:.2}", computed))
            } else {
                (units_str, existing_total_str)
            }
        } else {
            (units_str, existing_total_str)
        };

        let match_confidence = if proj_id.is_some() { "EXACT" } else { "NONE" };

        let res = sqlx::query(
            r#"
            UPDATE pending_transactions SET
                proj_id = ?1,
                fund_abbr = ?2,
                fund_name_th = COALESCE(?3, fund_name_th),
                fund_name_en = COALESCE(?4, fund_name_en),
                match_confidence = ?5,
                trans_type = ?6,
                trans_date = ?7,
                units = ?8,
                unit_price = ?9,
                total_amount = ?10,
                fee = ?11,
                platform = ?12,
                note = ?13,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = ?14 AND user_id = ?15
            "#,
        )
        .bind(proj_id)
        .bind(fund_abbr)
        .bind(fund_name_th)
        .bind(fund_name_en)
        .bind(match_confidence)
        .bind(trans_type)
        .bind(trans_date)
        .bind(final_units_str)
        .bind(price_str)
        .bind(total_str)
        .bind(fee_str)
        .bind(platform)
        .bind(note)
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;

        Ok(res.rows_affected() > 0)
    }

    /// ลบรายการ Pending เดี่ยว
    pub async fn delete_pending_transaction(
        pool: &DbPool,
        id: &str,
        user_id: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let res = sqlx::query("DELETE FROM pending_transactions WHERE id = ?1 AND user_id = ?2")
            .bind(id)
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// ลบรายการ Pending หลายรายการพร้อมกัน (Batch Delete / Reject)
    pub async fn batch_delete_pending(
        pool: &DbPool,
        ids: &[String],
        user_id: &str,
    ) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut count = 0;
        for id in ids {
            let res =
                sqlx::query("DELETE FROM pending_transactions WHERE id = ?1 AND user_id = ?2")
                    .bind(id)
                    .bind(user_id)
                    .execute(pool)
                    .await?;
            count += res.rows_affected();
        }
        Ok(count)
    }

    /// ยืนยันรายการ Pending ที่เลือกเข้าฐานข้อมูลจริง (Commit to Transactions)
    pub async fn commit_pending_transactions(
        pool: &DbPool,
        ids: &[String],
        user_id: &str,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        if ids.is_empty() {
            return Ok(0);
        }

        // ตรวจสอบความถูกต้องของ trans_type ทุกแถวก่อนเริ่ม transaction เพื่อตอบ 400 แทน 500
        let mut invalid_ids = Vec::new();
        for id in ids {
            if let Some(t_str) = sqlx::query_scalar::<_, String>(
                "SELECT trans_type FROM pending_transactions WHERE id = ?1 AND user_id = ?2 AND status = 'PENDING'",
            )
            .bind(id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?
                && TransactionType::try_from_str(&t_str).is_err()
            {
                invalid_ids.push(id.clone());
            }
        }
        if !invalid_ids.is_empty() {
            return Err(Box::new(InvalidPendingTransactionsError { invalid_ids }));
        }

        let mut tx_pool = pool.begin().await?;
        let mut committed = 0;

        for id in ids {
            let row_opt = sqlx::query(
                r#"
                SELECT id, user_id, platform, raw_fund_name, proj_id, fund_abbr,
                       trans_type, trans_date, units, unit_price, total_amount, fee, note
                FROM pending_transactions
                WHERE id = ?1 AND user_id = ?2 AND status = 'PENDING'
                "#,
            )
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *tx_pool)
            .await?;

            if let Some(r) = row_opt {
                let platform_str: String = r.get("platform");
                let raw_fund: String = r.get("raw_fund_name");
                let proj_id_opt: Option<String> = r.get("proj_id");
                let fund_abbr_opt: Option<String> = r.get("fund_abbr");
                let trans_type_str: String = r.get("trans_type");
                let trans_date: String = r.get("trans_date");
                let units_str: String = r.get("units");
                let price_str: String = r.get("unit_price");
                let amount_str: String = r.get("total_amount");
                let fee_str: String = r.get("fee");
                let note: Option<String> = r.get("note");

                let proj_id =
                    proj_id_opt.unwrap_or_else(|| fund_abbr_opt.clone().unwrap_or(raw_fund));
                let fund_abbr = fund_abbr_opt.unwrap_or_else(|| proj_id.clone());

                let normalized_type = TransactionType::try_from_str(&trans_type_str)
                    .map_err(|e| format!("Invalid trans_type for pending {}: {}", id, e))?;
                let normalized_type_str = normalized_type.as_str().to_string();
                let units = Decimal::from_str(&units_str).unwrap_or(Decimal::ZERO);
                let total_amount = Decimal::from_str(&amount_str).unwrap_or(Decimal::ZERO);

                let idempotency_key = Transaction::compute_idempotency_key(
                    user_id,
                    &platform_str,
                    &proj_id,
                    Some(fund_abbr.as_str()),
                    &trans_date,
                    &normalized_type_str,
                    &units,
                    &total_amount,
                    note.as_deref(),
                );

                let tx_id = uuid::Uuid::new_v4().to_string();

                sqlx::query(
                    r#"
                    INSERT INTO transactions (
                        id, user_id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date,
                        units, unit_price, total_amount, fee, note
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                    ON CONFLICT(user_id, idempotency_key) DO UPDATE SET
                        units = excluded.units,
                        unit_price = excluded.unit_price,
                        total_amount = excluded.total_amount,
                        fee = excluded.fee,
                        note = excluded.note
                    "#,
                )
                .bind(&tx_id)
                .bind(user_id)
                .bind(&idempotency_key)
                .bind(&proj_id)
                .bind(&fund_abbr)
                .bind(&platform_str)
                .bind(&normalized_type_str)
                .bind(&trans_date)
                .bind(&units_str)
                .bind(&price_str)
                .bind(&amount_str)
                .bind(&fee_str)
                .bind(&note)
                .execute(&mut *tx_pool)
                .await?;

                sqlx::query(
                    "UPDATE pending_transactions SET status = 'CONFIRMED', updated_at = CURRENT_TIMESTAMP WHERE id = ?1 AND user_id = ?2",
                )
                .bind(id)
                .bind(user_id)
                .execute(&mut *tx_pool)
                .await?;

                committed += 1;
            }
        }

        tx_pool.commit().await?;
        Ok(committed)
    }

    /// ยืนยันรายการ Pending ทั้งหมดของผู้ใช้
    pub async fn commit_all_pending(
        pool: &DbPool,
        user_id: &str,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        let rows = sqlx::query(
            "SELECT id FROM pending_transactions WHERE user_id = ?1 AND status = 'PENDING'",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;

        let ids: Vec<String> = rows.into_iter().map(|r| r.get("id")).collect();
        Self::commit_pending_transactions(pool, &ids, user_id).await
    }

    /// ดึงสถิติจำนวนอีเมลและไฟล์แนบที่เคยประมวลผลแล้วในแคช
    pub async fn get_sync_cache_stats(
        pool: &DbPool,
        user_id: &str,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        let total_emails: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM processed_emails WHERE user_id = ?1")
                .bind(user_id)
                .fetch_one(pool)
                .await
                .unwrap_or(0);

        let broker_rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT broker, COUNT(*) FROM processed_emails WHERE user_id = ?1 GROUP BY broker",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let mut by_broker = serde_json::Map::new();
        for (broker, count) in broker_rows {
            by_broker.insert(broker, serde_json::json!(count));
        }

        let total_attachments: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM processed_attachments WHERE user_id = ?1")
                .bind(user_id)
                .fetch_one(pool)
                .await
                .unwrap_or(0);

        let pending_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pending_transactions WHERE user_id = ?1 AND status = 'PENDING'",
        )
        .bind(user_id)
        .fetch_one(pool)
        .await
        .unwrap_or(0);

        Ok(serde_json::json!({
            "total_emails": total_emails,
            "by_broker": by_broker,
            "total_attachments": total_attachments,
            "pending_count": pending_count,
        }))
    }

    /// ล้างแคชประวัติการสแกนอีเมล (รีเซ็ตแคชเพื่อให้สแกนใหม่ได้)
    pub async fn reset_sync_cache(
        pool: &DbPool,
        user_id: &str,
        broker: Option<&str>,
        clear_attachments: bool,
        clear_pending: bool,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        let mut tx = pool.begin().await?;

        let deleted_emails = match broker {
            Some(b) if !b.is_empty() && b.to_uppercase() != "ALL" => {
                let res = sqlx::query(
                    "DELETE FROM processed_emails WHERE user_id = ?1 AND UPPER(broker) = UPPER(?2)",
                )
                .bind(user_id)
                .bind(b)
                .execute(&mut *tx)
                .await?;
                res.rows_affected()
            }
            _ => {
                let res = sqlx::query("DELETE FROM processed_emails WHERE user_id = ?1")
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await?;
                res.rows_affected()
            }
        };

        let deleted_attachments = if clear_attachments {
            let res = sqlx::query("DELETE FROM processed_attachments WHERE user_id = ?1")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            res.rows_affected()
        } else {
            0
        };

        let deleted_pending = if clear_pending {
            match broker {
                Some(b) if !b.is_empty() && b.to_uppercase() != "ALL" => {
                    let res = sqlx::query("DELETE FROM pending_transactions WHERE user_id = ?1 AND UPPER(platform) = UPPER(?2)")
                        .bind(user_id)
                        .bind(b)
                        .execute(&mut *tx)
                        .await?;
                    res.rows_affected()
                }
                _ => {
                    let res = sqlx::query("DELETE FROM pending_transactions WHERE user_id = ?1")
                        .bind(user_id)
                        .execute(&mut *tx)
                        .await?;
                    res.rows_affected()
                }
            }
        } else {
            0
        };

        tx.commit().await?;

        Ok(serde_json::json!({
            "success": true,
            "deleted_emails": deleted_emails,
            "deleted_attachments": deleted_attachments,
            "deleted_pending": deleted_pending,
        }))
    }

    /// ดึงรายการอีเมลในแคชพร้อมค้นหา/กรอง
    pub async fn list_cached_emails(
        pool: &DbPool,
        user_id: &str,
        broker: Option<&str>,
        limit: i64,
    ) -> Result<Vec<serde_json::Value>, Box<dyn std::error::Error + Send + Sync>> {
        let rows = match broker {
            Some(b) if !b.is_empty() && b.to_uppercase() != "ALL" => {
                sqlx::query(
                    "SELECT message_id, broker, subject, email_date, tx_count, created_at FROM processed_emails WHERE user_id = ?1 AND UPPER(broker) = UPPER(?2) ORDER BY created_at DESC LIMIT ?3"
                )
                .bind(user_id)
                .bind(b)
                .bind(limit)
                .fetch_all(pool)
                .await?
            }
            _ => {
                sqlx::query(
                    "SELECT message_id, broker, subject, email_date, tx_count, created_at FROM processed_emails WHERE user_id = ?1 ORDER BY created_at DESC LIMIT ?2"
                )
                .bind(user_id)
                .bind(limit)
                .fetch_all(pool)
                .await?
            }
        };

        let mut list = Vec::new();
        for r in rows {
            list.push(serde_json::json!({
                "message_id": r.get::<String, _>("message_id"),
                "broker": r.get::<String, _>("broker"),
                "subject": r.get::<String, _>("subject"),
                "email_date": r.get::<String, _>("email_date"),
                "tx_count": r.get::<i64, _>("tx_count"),
                "created_at": r.get::<Option<String>, _>("created_at"),
            }));
        }

        Ok(list)
    }

    /// ลบอีเมลฉบับเดียวออกจากแคชเพื่อให้ resync เฉพาะฉบับนั้น
    pub async fn delete_cached_email(
        pool: &DbPool,
        user_id: &str,
        message_id: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let res = sqlx::query("DELETE FROM processed_emails WHERE user_id = ?1 AND message_id = ?2")
            .bind(user_id)
            .bind(message_id)
            .execute(pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// ดึงรายการ Master Broker Configs สำหรับการซิงค์อีเมล
    pub async fn get_email_broker_configs(
        pool: &DbPool,
    ) -> Result<Vec<crate::db::schema::EmailBrokerConfig>, Box<dyn std::error::Error + Send + Sync>>
    {
        let rows = sqlx::query(
            r#"
            SELECT broker_key, name, enabled, sender_emails, subject_includes, subject_excludes,
                   extraction_type, password_patterns, ai_prompt_variant
            FROM email_broker_configs
            ORDER BY rowid ASC
            "#,
        )
        .fetch_all(pool)
        .await?;

        let mut configs = Vec::new();
        for r in rows {
            let key: String = r.try_get("broker_key")?;
            let name: String = r.try_get("name")?;
            let enabled: bool = r.try_get("enabled")?;
            let sender_emails_str: String = r.try_get("sender_emails")?;
            let subject_includes_str: String = r.try_get("subject_includes")?;
            let subject_excludes_str: String = r.try_get("subject_excludes")?;
            let extraction_type: String = r.try_get("extraction_type")?;
            let password_patterns_str: String = r.try_get("password_patterns")?;
            let ai_prompt_variant: String = r.try_get("ai_prompt_variant")?;

            configs.push(crate::db::schema::EmailBrokerConfig {
                key,
                name,
                enabled,
                sender_emails: serde_json::from_str(&sender_emails_str).unwrap_or_default(),
                subject_includes: serde_json::from_str(&subject_includes_str).unwrap_or_default(),
                subject_excludes: serde_json::from_str(&subject_excludes_str).unwrap_or_default(),
                extraction_type,
                password_patterns: serde_json::from_str(&password_patterns_str).unwrap_or_default(),
                ai_prompt_variant,
            });
        }
        Ok(configs)
    }

    /// อัปเดตรายการ Master Broker Configs
    pub async fn update_email_broker_configs(
        pool: &DbPool,
        configs: &[crate::db::schema::EmailBrokerConfig],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut tx = pool.begin().await?;
        for c in configs {
            let senders_json = serde_json::to_string(&c.sender_emails)?;
            let includes_json = serde_json::to_string(&c.subject_includes)?;
            let excludes_json = serde_json::to_string(&c.subject_excludes)?;
            let pwds_json = serde_json::to_string(&c.password_patterns)?;

            sqlx::query(
                r#"
                INSERT INTO email_broker_configs (
                    broker_key, name, enabled, sender_emails, subject_includes, subject_excludes,
                    extraction_type, password_patterns, ai_prompt_variant, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, CURRENT_TIMESTAMP)
                ON CONFLICT(broker_key) DO UPDATE SET
                    name = excluded.name,
                    enabled = excluded.enabled,
                    sender_emails = excluded.sender_emails,
                    subject_includes = excluded.subject_includes,
                    subject_excludes = excluded.subject_excludes,
                    extraction_type = excluded.extraction_type,
                    password_patterns = excluded.password_patterns,
                    ai_prompt_variant = excluded.ai_prompt_variant,
                    updated_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(&c.key)
            .bind(&c.name)
            .bind(c.enabled)
            .bind(senders_json)
            .bind(includes_json)
            .bind(excludes_json)
            .bind(&c.extraction_type)
            .bind(pwds_json)
            .bind(&c.ai_prompt_variant)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// รีเซ็ต Broker Configs กลับเป็นค่าตั้งต้นจาก Template JSON
    pub async fn reset_email_broker_configs(
        pool: &DbPool,
    ) -> Result<Vec<crate::db::schema::EmailBrokerConfig>, Box<dyn std::error::Error + Send + Sync>>
    {
        sqlx::query("DELETE FROM email_broker_configs")
            .execute(pool)
            .await?;
        crate::db::seed_default_email_broker_configs(pool).await?;
        Self::get_email_broker_configs(pool).await
    }

    /// บันทึกเริ่มต้นการทำงานของ Background Scheduler Daemon (Slice 33)
    pub async fn insert_scheduled_sync_log(
        pool: &DbPool,
        job_name: &str,
    ) -> Result<i64, Box<dyn std::error::Error + Send + Sync>> {
        let id = sqlx::query_scalar::<_, i64>(
            r#"
            INSERT INTO scheduled_sync_logs (job_name, status)
            VALUES (?1, 'RUNNING')
            RETURNING id
            "#,
        )
        .bind(job_name)
        .fetch_one(pool)
        .await?;
        Ok(id)
    }

    /// อัปเดตสถานะเมื่อการทำงานของ Scheduled Sync เสร็จสิ้น (Slice 33)
    pub async fn complete_scheduled_sync_log(
        pool: &DbPool,
        id: i64,
        status: &str,
        updated_funds_count: i64,
        error_summary: Option<&str>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        sqlx::query(
            r#"
            UPDATE scheduled_sync_logs
            SET status = ?1,
                completed_at = CURRENT_TIMESTAMP,
                updated_funds_count = ?2,
                error_summary = ?3
            WHERE id = ?4
            "#,
        )
        .bind(status)
        .bind(updated_funds_count)
        .bind(error_summary)
        .bind(id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// ดึงประวัติการรันล่าสุดของงาน Schedule (Slice 33)
    pub async fn get_last_scheduled_sync_log(
        pool: &DbPool,
        job_name: &str,
    ) -> Result<Option<crate::db::schema::ScheduledSyncLog>, Box<dyn std::error::Error + Send + Sync>>
    {
        let log = sqlx::query_as::<_, crate::db::schema::ScheduledSyncLog>(
            r#"
            SELECT id, job_name, triggered_at, completed_at, status, updated_funds_count, error_summary
            FROM scheduled_sync_logs
            WHERE job_name = ?1
            ORDER BY id DESC
            LIMIT 1
            "#,
        )
        .bind(job_name)
        .fetch_optional(pool)
        .await?;
        Ok(log)
    }

    /// ตรวจสอบว่าในวันนี้มีการรันสำเร็จแล้วหรือไม่ (Slice 33)
    pub async fn has_successful_sync_today(
        pool: &DbPool,
        job_name: &str,
        date_prefix_ict: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM scheduled_sync_logs
            WHERE job_name = ?1
              AND status = 'SUCCESS'
              AND triggered_at LIKE ?2
            "#,
        )
        .bind(job_name)
        .bind(format!("{date_prefix_ict}%"))
        .fetch_one(pool)
        .await?;
        Ok(count > 0)
    }

    /// Query Market Explorer funds with filters, sorting, facets, user-scoped holdings, and concentration alerts.
    pub async fn get_market_funds(
        pool: &DbPool,
        user_id: &str,
        params: &MarketFundsQueryParams,
    ) -> Result<MarketFundsResponse, Box<dyn std::error::Error + Send + Sync>> {
        // 1. Resolve user's currently held proj_ids and class/abbr identifiers
        let held_rows = sqlx::query(
            r#"
            SELECT t.proj_id, COALESCE(t.fund_abbr, '') AS fund_abbr,
                   SUM(CASE WHEN UPPER(t.trans_type) = 'BUY' THEN CAST(t.units AS REAL)
                            WHEN UPPER(t.trans_type) = 'SELL' THEN -CAST(t.units AS REAL)
                            ELSE 0.0 END) AS net_units
            FROM transactions t
            WHERE t.user_id = ?1
            GROUP BY t.proj_id, COALESCE(t.fund_abbr, '')
            HAVING net_units > 0.0001
            "#,
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;

        let mut held_proj_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut held_abbr_keys: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        for r in &held_rows {
            let pid: String = r.get("proj_id");
            let abbr: String = r.get("fund_abbr");
            if !pid.trim().is_empty() {
                held_proj_ids.insert(pid.trim().to_string());
            }
            if !abbr.trim().is_empty() {
                held_abbr_keys.insert(abbr.trim().to_uppercase());
            }
        }

        // Resolve aliases for held fund_abbrs so proj_id matching works seamlessly
        if !held_abbr_keys.is_empty() {
            for abbr in held_abbr_keys.clone() {
                if let Ok(Some(pid)) = sqlx::query_scalar::<_, String>(
                    "SELECT proj_id FROM fund_aliases WHERE UPPER(alias) = ?1 OR UPPER(canonical_abbr) = ?1 LIMIT 1",
                )
                .bind(&abbr)
                .fetch_optional(pool)
                .await
                {
                    held_proj_ids.insert(pid);
                }
            }
        }

        // 2. Compute Concentration Alerts across user's held funds sharing a Master Fund
        let mut concentration_alerts: Vec<ConcentrationAlert> = Vec::new();
        if !held_proj_ids.is_empty() {
            let mut alert_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
                r#"
                SELECT m.proj_id,
                       COALESCE(NULLIF(m.proj_abbr_name, ''), m.proj_id) AS abbr,
                       m.master_fund_group_id,
                       COALESCE(NULLIF(m.master_fund_name, ''), m.master_fund_group_id) AS master_name
                FROM fund_metadata m
                WHERE m.master_fund_group_id IS NOT NULL
                  AND m.master_fund_group_id != ''
                  AND m.proj_id IN (
                "#,
            );
            let mut sep = alert_qb.separated(", ");
            for pid in &held_proj_ids {
                sep.push_bind(pid);
            }
            sep.push_unseparated(") GROUP BY m.proj_id, m.master_fund_group_id");

            let alert_rows = alert_qb.build().fetch_all(pool).await.unwrap_or_default();
            let mut by_group: std::collections::BTreeMap<String, (String, Vec<(String, String)>)> =
                std::collections::BTreeMap::new();
            for r in alert_rows {
                let gid: String = r.get("master_fund_group_id");
                let mname: String = r.get("master_name");
                let pid: String = r.get("proj_id");
                let abbr: String = r.get("abbr");
                let entry = by_group.entry(gid).or_insert_with(|| (mname, Vec::new()));
                if !entry.1.iter().any(|(p, _)| p == &pid) {
                    entry.1.push((pid, abbr));
                }
            }
            for (gid, (mname, funds_vec)) in by_group {
                if funds_vec.len() >= 2 {
                    let mut held_funds: Vec<String> =
                        funds_vec.into_iter().map(|(_, a)| a).collect();
                    held_funds.sort();
                    concentration_alerts.push(ConcentrationAlert {
                        master_fund_group_id: gid,
                        master_fund_name: mname,
                        held_funds,
                    });
                }
            }
        }

        // 3. Build shared filter clause helper
        fn append_filters(
            qb: &mut sqlx::QueryBuilder<sqlx::Sqlite>,
            params: &MarketFundsQueryParams,
            held_proj_ids: &std::collections::HashSet<String>,
        ) {
            if let Some(q_raw) = params.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let pat = format!("%{q_raw}%");
                qb.push(" AND (m.proj_id LIKE ");
                qb.push_bind(pat.clone());
                qb.push(" OR m.proj_abbr_name LIKE ");
                qb.push_bind(pat.clone());
                qb.push(" OR m.fund_class_name LIKE ");
                qb.push_bind(pat.clone());
                qb.push(" OR f.proj_name_th LIKE ");
                qb.push_bind(pat.clone());
                qb.push(" OR f.proj_name_en LIKE ");
                qb.push_bind(pat.clone());
                qb.push(" OR m.master_fund_name LIKE ");
                qb.push_bind(pat);
                qb.push(")");
            }

            if let Some(cat) = params
                .category
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
            {
                qb.push(" AND m.category = ");
                qb.push_bind(cat.to_string());
            }

            if let Some(theme) = params
                .theme
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
            {
                qb.push(" AND m.theme = ");
                qb.push_bind(theme.to_string());
            }

            if let Some(region) = params
                .region
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
            {
                qb.push(" AND m.region = ");
                qb.push_bind(region.to_string());
            }

            if let Some(amc) = params
                .amc
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
            {
                qb.push(" AND m.amc_short = ");
                qb.push_bind(amc.to_string());
            }

            if let Some(fx) = params
                .fx_hedge
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
            {
                match fx.to_uppercase().as_str() {
                    "HEDGED" => {
                        qb.push(" AND UPPER(COALESCE(m.effective_fx_hedge, '')) = 'HEDGED'");
                    }
                    "UNHEDGED" => {
                        qb.push(" AND UPPER(COALESCE(m.effective_fx_hedge, '')) = 'UNHEDGED'");
                    }
                    other => {
                        qb.push(" AND UPPER(COALESCE(m.effective_fx_hedge, '')) = ");
                        qb.push_bind(other.to_string());
                    }
                }
            }

            if let Some(tax) = params
                .tax_type
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
            {
                match tax.to_uppercase().as_str() {
                    "SSF" => {
                        qb.push(" AND (UPPER(COALESCE(m.tax_type, '')) = 'SSF' OR UPPER(m.fund_class_name) LIKE '%SSF%' OR UPPER(COALESCE(m.proj_abbr_name, '')) LIKE '%SSF%')");
                    }
                    "RMF" => {
                        qb.push(" AND (UPPER(COALESCE(m.tax_type, '')) = 'RMF' OR UPPER(m.fund_class_name) LIKE '%RMF%' OR UPPER(COALESCE(m.proj_abbr_name, '')) LIKE '%RMF%')");
                    }
                    "THAIESG" => {
                        qb.push(" AND (UPPER(COALESCE(m.tax_type, '')) LIKE '%THAIESG%' OR UPPER(m.fund_class_name) LIKE '%THAIESG%' OR UPPER(COALESCE(m.proj_abbr_name, '')) LIKE '%THAIESG%')");
                    }
                    other => {
                        qb.push(" AND UPPER(COALESCE(m.tax_type, '')) = ");
                        qb.push_bind(other.to_string());
                    }
                }
            }

            if params.dividend_only.unwrap_or(false) {
                qb.push(
                    " AND (LOWER(COALESCE(m.dividend_policy, '')) IN ('pay', 'y', 'yes') OR EXISTS (SELECT 1 FROM fund_dividends d WHERE d.proj_id = m.proj_id AND (d.fund_class_name = m.fund_class_name OR d.fund_class_name = '' OR m.fund_class_name = 'main')))",
                );
            }

            if params.held_only.unwrap_or(false) {
                if held_proj_ids.is_empty() {
                    qb.push(" AND 1 = 0");
                } else {
                    qb.push(" AND m.proj_id IN (");
                    let mut sep = qb.separated(", ");
                    for pid in held_proj_ids {
                        sep.push_bind(pid.clone());
                    }
                    sep.push_unseparated(")");
                }
            }
        }

        // 4. Total count
        let mut count_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
            r#"
            SELECT COUNT(*)
            FROM fund_metadata m
            LEFT JOIN funds f ON f.proj_id = m.proj_id
            WHERE 1 = 1
            "#,
        );
        append_filters(&mut count_qb, params, &held_proj_ids);
        let total_i64: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;
        let total = total_i64.max(0) as usize;

        // 5. Paginated items (0 หรือ >= 10000 หมายถึงแสดงทั้งหมด)
        let page = params.page.unwrap_or(1).max(1);
        let page_size = match params.page_size {
            Some(0) => total.max(1),
            Some(n) => n.clamp(1, 20_000),
            None => 50,
        };
        let offset = (page - 1) * page_size;

        let sort_col = match params.sort_by.as_deref().map(str::trim) {
            Some("latest_nav" | "nav") => {
                "CAST(COALESCE(NULLIF(m.latest_nav, ''), f.last_nav, '0') AS REAL)"
            }
            Some("fund_class_name") => "m.fund_class_name",
            Some("amc_short") => "COALESCE(m.amc_short, '')",
            Some("return_1d") => "COALESCE(m.return_1d, -999999.0)",
            Some("return_1m") => "COALESCE(m.return_1m, -999999.0)",
            Some("return_ytd") => "COALESCE(m.return_ytd, -999999.0)",
            Some("return_1y") => "COALESCE(m.return_1y, -999999.0)",
            Some("net_asset") => "COALESCE(m.net_asset, -1.0)",
            Some("total_expense_ratio" | "ter") => "COALESCE(m.total_expense_ratio, 999999.0)",
            Some("risk_level") => "COALESCE(m.risk_level, 0)",
            _ => "COALESCE(m.net_asset, -1.0)",
        };
        let sort_dir = match params.sort_dir.as_deref().map(str::trim) {
            Some(d) if d.eq_ignore_ascii_case("asc") => "ASC",
            _ => "DESC",
        };

        let mut list_qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
            r#"
            SELECT m.proj_id,
                   m.fund_class_name,
                   m.proj_abbr_name,
                   f.proj_name_th,
                   f.proj_name_en,
                   m.amc_short,
                   m.category,
                   m.theme,
                   m.region,
                   m.master_fund_name,
                   m.master_fund_group_id,
                   m.fx_policy,
                   m.effective_fx_hedge,
                   m.tax_type,
                   m.risk_level,
                   COALESCE(NULLIF(m.latest_nav, ''), f.last_nav) AS latest_nav,
                   COALESCE(NULLIF(m.latest_nav_date, ''), f.last_nav_date) AS latest_nav_date,
                   m.net_asset,
                   m.total_expense_ratio,
                   m.return_1d,
                   m.return_1m,
                   m.return_ytd,
                   m.return_1y,
                   (LOWER(COALESCE(m.dividend_policy, '')) IN ('pay', 'y', 'yes')
                    OR EXISTS (
                        SELECT 1 FROM fund_dividends d
                        WHERE d.proj_id = m.proj_id
                          AND (d.fund_class_name = m.fund_class_name OR d.fund_class_name = '' OR m.fund_class_name = 'main')
                    )) AS has_dividend,
                   m.factsheet_url
            FROM fund_metadata m
            LEFT JOIN funds f ON f.proj_id = m.proj_id
            WHERE 1 = 1
            "#,
        );
        append_filters(&mut list_qb, params, &held_proj_ids);
        list_qb.push(format!(
            " ORDER BY {sort_col} {sort_dir}, m.proj_abbr_name ASC, m.fund_class_name ASC LIMIT "
        ));
        list_qb.push_bind(page_size as i64);
        list_qb.push(" OFFSET ");
        list_qb.push_bind(offset as i64);

        let rows = list_qb.build().fetch_all(pool).await?;
        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            let proj_id: String = r.get("proj_id");
            let fund_class_name: String = r.get("fund_class_name");
            let proj_abbr_name: Option<String> = r.get("proj_abbr_name");
            let has_div_int: i64 = r.get("has_dividend");

            let is_held = held_proj_ids.contains(&proj_id)
                || proj_abbr_name
                    .as_deref()
                    .is_some_and(|a| held_abbr_keys.contains(&a.to_uppercase()))
                || held_abbr_keys.contains(&fund_class_name.to_uppercase());

            items.push(MarketFundItem {
                proj_id,
                fund_class_name,
                proj_abbr_name,
                proj_name_th: r.get("proj_name_th"),
                proj_name_en: r.get("proj_name_en"),
                amc_short: r.get("amc_short"),
                category: r.get("category"),
                theme: r.get("theme"),
                region: r.get("region"),
                master_fund_name: r.get("master_fund_name"),
                master_fund_group_id: r.get("master_fund_group_id"),
                fx_policy: r.get("fx_policy"),
                effective_fx_hedge: r.get("effective_fx_hedge"),
                tax_type: r.get("tax_type"),
                risk_level: r.get("risk_level"),
                latest_nav: r.get("latest_nav"),
                latest_nav_date: r.get("latest_nav_date"),
                net_asset: r.get("net_asset"),
                total_expense_ratio: r.get("total_expense_ratio"),
                return_1d: r.get("return_1d"),
                return_1m: r.get("return_1m"),
                return_ytd: r.get("return_ytd"),
                return_1y: r.get("return_1y"),
                has_dividend: has_div_int != 0,
                factsheet_url: r.get("factsheet_url"),
                is_held_by_user: is_held,
            });
        }

        // 6. Facets
        let categories: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT category FROM fund_metadata WHERE category IS NOT NULL AND category != '' ORDER BY category ASC",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let themes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT theme FROM fund_metadata WHERE theme IS NOT NULL AND theme != '' ORDER BY theme ASC",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let regions: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT region FROM fund_metadata WHERE region IS NOT NULL AND region != '' ORDER BY region ASC",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let amcs: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT amc_short FROM fund_metadata WHERE amc_short IS NOT NULL AND amc_short != '' ORDER BY amc_short ASC",
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        // 7. Last market sync timestamp
        let last_market_sync = sqlx::query_scalar::<_, Option<String>>(
            r#"
            SELECT COALESCE(completed_at, triggered_at)
            FROM scheduled_sync_logs
            WHERE job_name = 'MARKET_SNAPSHOT_SYNC' AND status = 'SUCCESS'
            ORDER BY id DESC
            LIMIT 1
            "#,
        )
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .flatten();

        Ok(MarketFundsResponse {
            items,
            total,
            page,
            page_size,
            facets: MarketFacets {
                categories,
                themes,
                regions,
                amcs,
            },
            concentration_alerts,
            last_market_sync,
        })
    }

    /// สรุปข้อมูลความครอบคลุมการ Sync กองทุนและช่วงวันที่ของ NAV ในฐานข้อมูลตลาด
    pub async fn get_market_sync_coverage(
        pool: &DbPool,
    ) -> Result<MarketSyncCoverageReport, Box<dyn std::error::Error + Send + Sync>> {
        let total_master_funds: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM funds")
            .fetch_one(pool)
            .await
            .unwrap_or(0);

        let total_share_classes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fund_metadata")
            .fetch_one(pool)
            .await
            .unwrap_or(0);

        let funds_with_nav: i64 =
            sqlx::query_scalar("SELECT COUNT(DISTINCT proj_id) FROM fund_nav_history")
                .fetch_one(pool)
                .await
                .unwrap_or(0);

        let total_nav_records: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fund_nav_history")
            .fetch_one(pool)
            .await
            .unwrap_or(0);

        let (min_nav_date, max_nav_date): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT MIN(nav_date), MAX(nav_date) FROM fund_nav_history")
                .fetch_one(pool)
                .await
                .unwrap_or((None, None));

        let last_market_sync: Option<String> = sqlx::query_scalar(
            r#"
            SELECT COALESCE(completed_at, triggered_at)
            FROM scheduled_sync_logs
            WHERE job_name = 'MARKET_SNAPSHOT_SYNC' AND status = 'SUCCESS'
            ORDER BY id DESC
            LIMIT 1
            "#,
        )
        .fetch_optional(pool)
        .await
        .unwrap_or(None);

        let backfill_total_funds: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM nav_backfill_progress")
                .fetch_one(pool)
                .await
                .unwrap_or(0);
        let backfill_completed_funds: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM nav_backfill_progress WHERE status = 'COMPLETED'",
        )
        .fetch_one(pool)
        .await
        .unwrap_or(0);
        let backfill_pending_funds: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM nav_backfill_progress WHERE status IN ('PENDING', 'IN_PROGRESS')",
        )
        .fetch_one(pool)
        .await
        .unwrap_or(0);
        let backfill_failed_funds: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM nav_backfill_progress WHERE status = 'FAILED'",
        )
        .fetch_one(pool)
        .await
        .unwrap_or(0);

        let top_amcs: Vec<MarketCoverageAmcStat> = sqlx::query_as::<_, (String, i64)>(
            r#"
            SELECT amc_short, COUNT(*) AS cnt
            FROM fund_metadata
            WHERE amc_short IS NOT NULL AND amc_short != ''
            GROUP BY amc_short
            ORDER BY cnt DESC, amc_short ASC
            LIMIT 12
            "#,
        )
        .fetch_all(pool)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|(amc_short, fund_count)| MarketCoverageAmcStat {
            amc_short,
            fund_count,
        })
        .collect();

        Ok(MarketSyncCoverageReport {
            total_master_funds,
            total_share_classes,
            funds_with_nav,
            total_nav_records,
            min_nav_date,
            max_nav_date,
            last_market_sync,
            backfill_total_funds,
            backfill_completed_funds,
            backfill_pending_funds,
            backfill_failed_funds,
            top_amcs,
        })
    }

    /// Fetch full details, share classes, Total Return NAV history, dividends,
    /// Master Fund peers, and user holding summary for a single `proj_id`.
    pub async fn get_market_fund_detail(
        pool: &DbPool,
        user_id: &str,
        proj_id: &str,
        class_filter: Option<&str>,
        range: Option<&str>,
    ) -> Result<Option<MarketFundDetailResponse>, Box<dyn std::error::Error + Send + Sync>> {
        let meta_rows = sqlx::query(
            r#"
            SELECT m.proj_id,
                   m.fund_class_name,
                   COALESCE(NULLIF(m.proj_abbr_name, ''), f.proj_abbr_name) AS proj_abbr_name,
                   f.proj_name_th,
                   f.proj_name_en,
                   m.amc_short,
                   m.amc_name_th,
                   m.category,
                   m.theme,
                   m.region,
                   m.master_fund_name,
                   m.master_fund_group_id,
                   m.master_country,
                   m.fx_policy,
                   m.effective_fx_hedge,
                   m.tax_type,
                   m.style,
                   COALESCE(NULLIF(m.policy_text, ''), f.policy_desc) AS policy_text,
                   m.inception_date,
                   m.risk_level,
                   m.dividend_policy,
                   m.front_end_fee,
                   m.back_end_fee,
                   m.mgmt_fee,
                   m.total_expense_ratio,
                   m.sd_1y,
                   m.return_1d,
                   m.return_1w,
                   m.return_1m,
                   m.return_3m,
                   m.return_6m,
                   m.return_ytd,
                   m.return_1y,
                   m.return_3y,
                   m.return_5y,
                   m.benchmark_ytd,
                   m.benchmark_1y,
                   m.net_asset,
                   COALESCE(NULLIF(m.latest_nav, ''), f.last_nav) AS latest_nav,
                   COALESCE(NULLIF(m.latest_nav_date, ''), f.last_nav_date) AS latest_nav_date,
                   m.factsheet_url,
                   m.sec_url,
                   m.factsheet_as_of
            FROM fund_metadata m
            LEFT JOIN funds f ON f.proj_id = m.proj_id
            WHERE m.proj_id = ?1
            ORDER BY m.net_asset DESC NULLS LAST, m.fund_class_name ASC
            "#,
        )
        .bind(proj_id)
        .fetch_all(pool)
        .await?;

        let mut classes_full: Vec<MarketFundFullInfo> = meta_rows
            .into_iter()
            .map(|r| MarketFundFullInfo {
                proj_id: r.get("proj_id"),
                fund_class_name: r.get("fund_class_name"),
                proj_abbr_name: r.get("proj_abbr_name"),
                proj_name_th: r.get("proj_name_th"),
                proj_name_en: r.get("proj_name_en"),
                amc_short: r.get("amc_short"),
                amc_name_th: r.get("amc_name_th"),
                category: r.get("category"),
                theme: r.get("theme"),
                region: r.get("region"),
                master_fund_name: r.get("master_fund_name"),
                master_fund_group_id: r.get("master_fund_group_id"),
                master_country: r.get("master_country"),
                fx_policy: r.get("fx_policy"),
                effective_fx_hedge: r.get("effective_fx_hedge"),
                tax_type: r.get("tax_type"),
                style: r.get("style"),
                policy_text: r.get("policy_text"),
                inception_date: r.get("inception_date"),
                risk_level: r.get("risk_level"),
                dividend_policy: r.get("dividend_policy"),
                front_end_fee: r.get("front_end_fee"),
                back_end_fee: r.get("back_end_fee"),
                mgmt_fee: r.get("mgmt_fee"),
                total_expense_ratio: r.get("total_expense_ratio"),
                sd_1y: r.get("sd_1y"),
                return_1d: r.get("return_1d"),
                return_1w: r.get("return_1w"),
                return_1m: r.get("return_1m"),
                return_3m: r.get("return_3m"),
                return_6m: r.get("return_6m"),
                return_ytd: r.get("return_ytd"),
                return_1y: r.get("return_1y"),
                return_3y: r.get("return_3y"),
                return_5y: r.get("return_5y"),
                benchmark_ytd: r.get("benchmark_ytd"),
                benchmark_1y: r.get("benchmark_1y"),
                net_asset: r.get("net_asset"),
                latest_nav: r.get("latest_nav"),
                latest_nav_date: r.get("latest_nav_date"),
                factsheet_url: r.get("factsheet_url"),
                sec_url: r.get("sec_url"),
                factsheet_as_of: r.get("factsheet_as_of"),
            })
            .collect();

        if classes_full.is_empty() {
            // Fallback to `funds` table if metadata hasn't been synced yet
            let fund_row = sqlx::query(
                r#"
                SELECT proj_id, proj_abbr_name, proj_name_th, proj_name_en,
                       COALESCE(fund_class_name, 'main') AS fund_class_name,
                       policy_desc, last_nav, last_nav_date
                FROM funds
                WHERE proj_id = ?1
                LIMIT 1
                "#,
            )
            .bind(proj_id)
            .fetch_optional(pool)
            .await?;

            let Some(fr) = fund_row else {
                return Ok(None);
            };
            classes_full.push(MarketFundFullInfo {
                proj_id: fr.get("proj_id"),
                fund_class_name: fr.get("fund_class_name"),
                proj_abbr_name: fr.get("proj_abbr_name"),
                proj_name_th: fr.get("proj_name_th"),
                proj_name_en: fr.get("proj_name_en"),
                amc_short: None,
                amc_name_th: None,
                category: None,
                theme: None,
                region: None,
                master_fund_name: None,
                master_fund_group_id: None,
                master_country: None,
                fx_policy: None,
                effective_fx_hedge: None,
                tax_type: None,
                style: None,
                policy_text: fr.get("policy_desc"),
                inception_date: None,
                risk_level: None,
                dividend_policy: None,
                front_end_fee: None,
                back_end_fee: None,
                mgmt_fee: None,
                total_expense_ratio: None,
                sd_1y: None,
                return_1d: None,
                return_1w: None,
                return_1m: None,
                return_3m: None,
                return_6m: None,
                return_ytd: None,
                return_1y: None,
                return_3y: None,
                return_5y: None,
                benchmark_ytd: None,
                benchmark_1y: None,
                net_asset: None,
                latest_nav: fr.get("last_nav"),
                latest_nav_date: fr.get("last_nav_date"),
                factsheet_url: None,
                sec_url: None,
                factsheet_as_of: None,
            });
        }

        let class_names: Vec<String> = classes_full
            .iter()
            .map(|c| c.fund_class_name.clone())
            .collect();
        let selected_fund = if let Some(req_cls) =
            class_filter.map(str::trim).filter(|s| !s.is_empty())
        {
            if let Some(matched) = crate::sync::market::fuzzy_match_class(req_cls, &class_names) {
                classes_full
                    .iter()
                    .find(|c| &c.fund_class_name == matched)
                    .cloned()
                    .unwrap_or_else(|| classes_full[0].clone())
            } else {
                classes_full[0].clone()
            }
        } else {
            classes_full[0].clone()
        };

        let share_classes: Vec<MarketShareClassSummary> = classes_full
            .iter()
            .map(|c| MarketShareClassSummary {
                fund_class_name: c.fund_class_name.clone(),
                latest_nav: c.latest_nav.clone(),
                latest_nav_date: c.latest_nav_date.clone(),
                ter: c.total_expense_ratio,
                return_1y: c.return_1y,
                effective_fx_hedge: c.effective_fx_hedge.clone(),
                tax_type: c.tax_type.clone(),
            })
            .collect();

        // Determine matching fund_class_name in fund_nav_history
        let nav_classes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT fund_class_name FROM fund_nav_history WHERE proj_id = ?1",
        )
        .bind(proj_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let target_nav_class =
            crate::sync::market::fuzzy_match_class(&selected_fund.fund_class_name, &nav_classes)
                .cloned()
                .or_else(|| {
                    nav_classes
                        .iter()
                        .find(|c| c.is_empty() || c.eq_ignore_ascii_case("main"))
                        .cloned()
                })
                .or_else(|| nav_classes.first().cloned())
                .unwrap_or_default();

        let today_ict = crate::cron::DailyNavScheduler::now_ict().date_naive();
        let range_cutoff = crate::sync::market::range_start_date(range.unwrap_or("1Y"), today_ict);

        let nav_rows_raw = if let Some(cutoff) = range_cutoff {
            sqlx::query(
                r#"
                SELECT nav_date, CAST(nav AS REAL) AS nav_val
                FROM fund_nav_history
                WHERE proj_id = ?1 AND fund_class_name = ?2 AND nav_date >= ?3 AND CAST(nav AS REAL) > 0
                ORDER BY nav_date ASC
                "#,
            )
            .bind(proj_id)
            .bind(&target_nav_class)
            .bind(cutoff)
            .fetch_all(pool)
            .await?
        } else {
            sqlx::query(
                r#"
                SELECT nav_date, CAST(nav AS REAL) AS nav_val
                FROM fund_nav_history
                WHERE proj_id = ?1 AND fund_class_name = ?2 AND CAST(nav AS REAL) > 0
                ORDER BY nav_date ASC
                "#,
            )
            .bind(proj_id)
            .bind(&target_nav_class)
            .fetch_all(pool)
            .await?
        };

        let nav_pairs: Vec<(String, f64)> = nav_rows_raw
            .into_iter()
            .map(|r| (r.get::<String, _>("nav_date"), r.get::<f64, _>("nav_val")))
            .collect();

        // Fetch dividends for this project (filtered by selected class when multiple classes exist)
        let div_rows = sqlx::query(
            r#"
            SELECT fund_class_name, book_close_date, payment_date, dividend_per_unit
            FROM fund_dividends
            WHERE proj_id = ?1
            ORDER BY book_close_date DESC
            "#,
        )
        .bind(proj_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        let all_dividends: Vec<MarketDividendItem> = div_rows
            .into_iter()
            .map(|r| MarketDividendItem {
                fund_class_name: r.get("fund_class_name"),
                book_close_date: r.get("book_close_date"),
                payment_date: r.get("payment_date"),
                dividend_per_unit: r.get("dividend_per_unit"),
            })
            .collect();

        let class_norm = crate::sync::market::norm_class_name(&selected_fund.fund_class_name);
        let matching_divs: Vec<(String, f64)> = all_dividends
            .iter()
            .filter(|d| {
                let d_norm = crate::sync::market::norm_class_name(&d.fund_class_name);
                d.fund_class_name.is_empty()
                    || d.fund_class_name.eq_ignore_ascii_case("main")
                    || selected_fund.fund_class_name.eq_ignore_ascii_case("main")
                    || d_norm == class_norm
                    || class_norm.is_empty()
            })
            .map(|d| (d.book_close_date.clone(), d.dividend_per_unit))
            .collect();

        let nav_history =
            crate::sync::market::compute_total_return_series(&nav_pairs, &matching_divs);

        // Fetch Master Fund Peers (other proj_ids sharing same non-empty master_fund_group_id)
        let master_fund_peers = if let Some(group_id) = selected_fund
            .master_fund_group_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let peer_rows = sqlx::query(
                r#"
                SELECT m.proj_id, m.proj_abbr_name, m.fund_class_name, m.amc_short,
                       m.total_expense_ratio, m.return_1y, m.effective_fx_hedge,
                       COALESCE(NULLIF(m.latest_nav, ''), f.last_nav) AS latest_nav
                FROM fund_metadata m
                LEFT JOIN funds f ON f.proj_id = m.proj_id
                WHERE m.master_fund_group_id = ?1 AND m.proj_id != ?2
                ORDER BY COALESCE(m.return_1y, -999999.0) DESC, m.total_expense_ratio ASC NULLS LAST
                LIMIT 30
                "#,
            )
            .bind(group_id)
            .bind(proj_id)
            .fetch_all(pool)
            .await
            .unwrap_or_default();

            peer_rows
                .into_iter()
                .map(|r| MarketMasterPeer {
                    proj_id: r.get("proj_id"),
                    proj_abbr_name: r.get("proj_abbr_name"),
                    fund_class_name: r.get("fund_class_name"),
                    amc_short: r.get("amc_short"),
                    ter: r.get("total_expense_ratio"),
                    return_1y: r.get("return_1y"),
                    effective_fx_hedge: r.get("effective_fx_hedge"),
                    latest_nav: r.get("latest_nav"),
                })
                .collect()
        } else {
            Vec::new()
        };

        // Compute user_holding for this fund scoped to user_id
        let user_holding_row = sqlx::query(
            r#"
            SELECT
                SUM(CASE WHEN UPPER(trans_type) = 'BUY' THEN CAST(units AS REAL)
                         WHEN UPPER(trans_type) = 'SELL' THEN -CAST(units AS REAL)
                         ELSE 0.0 END) AS net_units,
                SUM(CASE WHEN UPPER(trans_type) = 'BUY' THEN CAST(total_amount AS REAL)
                         ELSE 0.0 END) AS total_buy_amount,
                SUM(CASE WHEN UPPER(trans_type) = 'BUY' THEN CAST(units AS REAL)
                         ELSE 0.0 END) AS total_buy_units
            FROM transactions
            WHERE user_id = ?1 AND proj_id = ?2
            "#,
        )
        .bind(user_id)
        .bind(proj_id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();

        let user_holding = user_holding_row.and_then(|r| {
            let net_units: Option<f64> = r.get("net_units");
            let total_buy_amount: Option<f64> = r.get("total_buy_amount");
            let total_buy_units: Option<f64> = r.get("total_buy_units");
            let units = net_units.unwrap_or(0.0);
            if units <= 0.0001 {
                return None;
            }
            let avg_cost = match (total_buy_amount, total_buy_units) {
                (Some(amt), Some(u)) if u > 0.0 => amt / u,
                _ => 0.0,
            };
            let latest_nav_num = selected_fund
                .latest_nav
                .as_deref()
                .and_then(|s| s.parse::<f64>().ok())
                .or_else(|| nav_history.last().map(|p| p.nav))
                .unwrap_or(avg_cost);
            let mkt_val = units * latest_nav_num;
            Some(MarketUserHolding {
                units: format!("{units:.4}"),
                avg_cost: format!("{avg_cost:.4}"),
                market_value_thb: format!("{mkt_val:.2}"),
            })
        });

        Ok(Some(MarketFundDetailResponse {
            fund: selected_fund,
            share_classes,
            nav_history,
            dividends: all_dividends,
            master_fund_peers,
            user_holding,
        }))
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MarketFundsQueryParams {
    pub q: Option<String>,
    pub category: Option<String>,
    pub theme: Option<String>,
    pub region: Option<String>,
    pub amc: Option<String>,
    pub fx_hedge: Option<String>,
    pub tax_type: Option<String>,
    pub dividend_only: Option<bool>,
    pub held_only: Option<bool>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub page: Option<usize>,
    pub page_size: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketFundItem {
    pub proj_id: String,
    pub fund_class_name: String,
    pub proj_abbr_name: Option<String>,
    pub proj_name_th: Option<String>,
    pub proj_name_en: Option<String>,
    pub amc_short: Option<String>,
    pub category: Option<String>,
    pub theme: Option<String>,
    pub region: Option<String>,
    pub master_fund_name: Option<String>,
    pub master_fund_group_id: Option<String>,
    pub fx_policy: Option<String>,
    pub effective_fx_hedge: Option<String>,
    pub tax_type: Option<String>,
    pub risk_level: Option<i64>,
    pub latest_nav: Option<String>,
    pub latest_nav_date: Option<String>,
    pub net_asset: Option<f64>,
    pub total_expense_ratio: Option<f64>,
    pub return_1d: Option<f64>,
    pub return_1m: Option<f64>,
    pub return_ytd: Option<f64>,
    pub return_1y: Option<f64>,
    pub has_dividend: bool,
    pub factsheet_url: Option<String>,
    pub is_held_by_user: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketFacets {
    pub categories: Vec<String>,
    pub themes: Vec<String>,
    pub regions: Vec<String>,
    pub amcs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConcentrationAlert {
    pub master_fund_group_id: String,
    pub master_fund_name: String,
    pub held_funds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketFundsResponse {
    pub items: Vec<MarketFundItem>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub facets: MarketFacets,
    pub concentration_alerts: Vec<ConcentrationAlert>,
    pub last_market_sync: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketCoverageAmcStat {
    pub amc_short: String,
    pub fund_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSyncCoverageReport {
    pub total_master_funds: i64,
    pub total_share_classes: i64,
    pub funds_with_nav: i64,
    pub total_nav_records: i64,
    pub min_nav_date: Option<String>,
    pub max_nav_date: Option<String>,
    pub last_market_sync: Option<String>,
    pub backfill_total_funds: i64,
    pub backfill_completed_funds: i64,
    pub backfill_pending_funds: i64,
    pub backfill_failed_funds: i64,
    pub top_amcs: Vec<MarketCoverageAmcStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketFundFullInfo {
    pub proj_id: String,
    pub fund_class_name: String,
    pub proj_abbr_name: Option<String>,
    pub proj_name_th: Option<String>,
    pub proj_name_en: Option<String>,
    pub amc_short: Option<String>,
    pub amc_name_th: Option<String>,
    pub category: Option<String>,
    pub theme: Option<String>,
    pub region: Option<String>,
    pub master_fund_name: Option<String>,
    pub master_fund_group_id: Option<String>,
    pub master_country: Option<String>,
    pub fx_policy: Option<String>,
    pub effective_fx_hedge: Option<String>,
    pub tax_type: Option<String>,
    pub style: Option<String>,
    pub policy_text: Option<String>,
    pub inception_date: Option<String>,
    pub risk_level: Option<i64>,
    pub dividend_policy: Option<String>,
    pub front_end_fee: Option<f64>,
    pub back_end_fee: Option<f64>,
    pub mgmt_fee: Option<f64>,
    pub total_expense_ratio: Option<f64>,
    pub sd_1y: Option<f64>,
    pub return_1d: Option<f64>,
    pub return_1w: Option<f64>,
    pub return_1m: Option<f64>,
    pub return_3m: Option<f64>,
    pub return_6m: Option<f64>,
    pub return_ytd: Option<f64>,
    pub return_1y: Option<f64>,
    pub return_3y: Option<f64>,
    pub return_5y: Option<f64>,
    pub benchmark_ytd: Option<f64>,
    pub benchmark_1y: Option<f64>,
    pub net_asset: Option<f64>,
    pub latest_nav: Option<String>,
    pub latest_nav_date: Option<String>,
    pub factsheet_url: Option<String>,
    pub sec_url: Option<String>,
    pub factsheet_as_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketShareClassSummary {
    pub fund_class_name: String,
    pub latest_nav: Option<String>,
    pub latest_nav_date: Option<String>,
    pub ter: Option<f64>,
    pub return_1y: Option<f64>,
    pub effective_fx_hedge: Option<String>,
    pub tax_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketDividendItem {
    pub fund_class_name: String,
    pub book_close_date: String,
    pub payment_date: Option<String>,
    pub dividend_per_unit: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketMasterPeer {
    pub proj_id: String,
    pub proj_abbr_name: Option<String>,
    pub fund_class_name: String,
    pub amc_short: Option<String>,
    pub ter: Option<f64>,
    pub return_1y: Option<f64>,
    pub effective_fx_hedge: Option<String>,
    pub latest_nav: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketUserHolding {
    pub units: String,
    pub avg_cost: String,
    pub market_value_thb: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketFundDetailResponse {
    pub fund: MarketFundFullInfo,
    pub share_classes: Vec<MarketShareClassSummary>,
    pub nav_history: Vec<crate::sync::market::TotalReturnPoint>,
    pub dividends: Vec<MarketDividendItem>,
    pub master_fund_peers: Vec<MarketMasterPeer>,
    pub user_holding: Option<MarketUserHolding>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use crate::domain::models::{Platform, TransactionType};
    use rust_decimal_macros::dec;

    #[tokio::test]
    async fn test_insert_transactions_batch_deduplication() {
        let pool = init_db("sqlite::memory:").await.unwrap();
        let user_id = "test_user_dedup";

        let tx = Transaction {
            id: "tx-original".to_string(),
            idempotency_key: Some(Transaction::compute_idempotency_key(
                user_id,
                "TTB",
                "M0001",
                Some("ES-USTECH"),
                "2023-12-28",
                "BUY",
                &dec!(46.0992),
                &dec!(625.00),
                Some("023362010997256"),
            )),
            proj_id: "M0001".to_string(),
            fund_abbr: Some("ES-USTECH".to_string()),
            platform: Platform::Ttb,
            trans_type: TransactionType::Buy,
            trans_date: "2023-12-28".to_string(),
            units: dec!(46.0992),
            unit_price: dec!(13.5577),
            total_amount: dec!(625.00),
            fee: dec!(0),
            note: Some("023362010997256".to_string()),
        };

        // First insert -> (1 inserted, 0 skipped)
        let (inserted1, skipped1) =
            Repository::insert_transactions_batch(&pool, user_id, &[tx.clone()])
                .await
                .unwrap();
        assert_eq!(inserted1, 1);
        assert_eq!(skipped1, 0);

        // Second insert of identical transaction (even with new random UUID) -> (0 inserted, 1 skipped)
        let mut tx_duplicate = tx.clone();
        tx_duplicate.id = "tx-new-uuid".to_string();
        let (inserted2, skipped2) =
            Repository::insert_transactions_batch(&pool, user_id, &[tx_duplicate])
                .await
                .unwrap();
        assert_eq!(inserted2, 0);
        assert_eq!(skipped2, 1);

        // Verify total records in DB is still exactly 1
        let all = Repository::get_all_transactions(&pool, user_id)
            .await
            .unwrap();
        assert_eq!(all.len(), 1);
    }

    #[tokio::test]
    async fn test_sec_share_classes_coexistence_and_nav_accuracy() {
        let pool = init_db("sqlite::memory:").await.unwrap();
        let user_id = "test_user_classes";
        let proj_id = "M0005_2558";

        // Insert umbrella fund in funds table
        sqlx::query(
            "INSERT INTO funds (proj_id, proj_abbr_name, proj_name_th) VALUES (?1, ?2, ?3)",
        )
        .bind(proj_id)
        .bind("SCBCHAFUND")
        .bind("กองทุนเปิดไทยพาณิชย์ หุ้นจีนเอแชร์")
        .execute(&pool)
        .await
        .unwrap();

        // Insert alias: SCBCHA(A) -> SCBCHAA
        sqlx::query(
            "INSERT INTO fund_aliases (alias, proj_id, canonical_abbr, display_name) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind("SCBCHA(A)")
        .bind(proj_id)
        .bind("SCBCHAA")
        .bind("SCBCHAFUND (SCBCHA(A))")
        .execute(&pool)
        .await
        .unwrap();

        // SEC publishes 2 distinct classes on the exact same date (2026-11-12)
        let nav_items = vec![
            crate::sec::models::DailyNavInfo {
                proj_id: proj_id.to_string(),
                unique_id: None,
                fund_class_name: Some("SCBCHAE".to_string()),
                nav_date: "2026-11-12".to_string(),
                net_asset: None,
                last_val: Some(dec!(9.4122)),
                sell_price: Some(dec!(9.4122)),
                buy_price: Some(dec!(9.4122)),
                last_upd_date: None,
            },
            crate::sec::models::DailyNavInfo {
                proj_id: proj_id.to_string(),
                unique_id: None,
                fund_class_name: Some("SCBCHAA".to_string()),
                nav_date: "2026-11-12".to_string(),
                net_asset: None,
                last_val: Some(dec!(8.1893)),
                sell_price: Some(dec!(8.1893)),
                buy_price: Some(dec!(8.1893)),
                last_upd_date: None,
            },
        ];

        // Upsert into fund_nav_history
        Repository::upsert_nav_history(&pool, proj_id, &nav_items)
            .await
            .unwrap();

        // 1. Verify BOTH classes coexist in fund_nav_history on the same date (no overwrite!)
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM fund_nav_history WHERE proj_id = ?1 AND nav_date = '2026-11-12'",
        )
        .bind(proj_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            count, 2,
            "Both classes must coexist on the same date without collision"
        );

        // 2. Insert transaction for user holding SCBCHA(A) (Class A)
        let tx = Transaction {
            id: "tx-scbcha-a".to_string(),
            idempotency_key: Some("key-1".to_string()),
            proj_id: proj_id.to_string(),
            fund_abbr: Some("SCBCHA(A)".to_string()),
            platform: Platform::Ttb,
            trans_type: TransactionType::Buy,
            trans_date: "2026-10-28".to_string(),
            units: dec!(18.2397),
            unit_price: dec!(8.2238),
            total_amount: dec!(150.00),
            fee: dec!(0),
            note: None,
        };
        Repository::insert_transactions_batch(&pool, user_id, &[tx])
            .await
            .unwrap();

        // 3. Query get_latest_nav_map: User holding SCBCHA(A) MUST resolve to 8.1893 (Class A), NOT 9.4122 (Class E)!
        let nav_map = Repository::get_latest_nav_map(&pool, user_id)
            .await
            .unwrap();
        let nav_entry = nav_map
            .get(proj_id)
            .expect("Should have NAV entry for M0005_2558");
        assert_eq!(
            nav_entry.2,
            dec!(8.1893),
            "Must match Class A NAV, never Class E NAV!"
        );
    }

    #[tokio::test]
    async fn test_email_broker_configs_crud_and_reset() {
        let pool = init_db("sqlite::memory:").await.unwrap();

        // 1. Initial seeded configs should exist
        let configs = Repository::get_email_broker_configs(&pool).await.unwrap();
        assert!(!configs.is_empty(), "Seeded configs must not be empty");
        let ttb = configs
            .iter()
            .find(|b| b.key == "TTB")
            .expect("TTB config exists");
        assert!(ttb.enabled);
        assert_eq!(ttb.sender_emails[0], "estatement@eservice.ttbbank.com");

        // 2. Update config: disable TTB and add a new sender email
        let mut modified = configs.clone();
        for b in &mut modified {
            if b.key == "TTB" {
                b.enabled = false;
                b.sender_emails.push("custom@ttbbank.com".to_string());
            }
        }
        Repository::update_email_broker_configs(&pool, &modified)
            .await
            .unwrap();

        let updated = Repository::get_email_broker_configs(&pool).await.unwrap();
        let ttb_updated = updated.iter().find(|b| b.key == "TTB").unwrap();
        assert!(!ttb_updated.enabled, "TTB should now be disabled");
        assert_eq!(ttb_updated.sender_emails.len(), 2);

        // 3. Reset configs back to default
        let reset = Repository::reset_email_broker_configs(&pool).await.unwrap();
        let ttb_reset = reset.iter().find(|b| b.key == "TTB").unwrap();
        assert!(ttb_reset.enabled, "TTB should be re-enabled after reset");
        assert_eq!(ttb_reset.sender_emails.len(), 1);
    }

    #[tokio::test]
    async fn test_nav_queries_single_class_main_fallback() {
        let pool = init_db("sqlite::memory:").await.unwrap();
        let proj_id = "M0201_2564";

        // 1. Seed single-class fund like TSP4-EXPLORER where SEC NAV records use fund_class_name = 'main'
        sqlx::query(
            "INSERT INTO funds (proj_id, proj_abbr_name, proj_name_th, proj_name_en, last_nav, last_nav_date)
             VALUES (?1, 'TSP4-EXPLORER', 'กองทุนเปิด ทิสโก้ สเปเชียล พลัส 4', 'TISCO Special Plus 4', '12.0018', '2023-11-30')"
        )
        .bind(proj_id)
        .execute(&pool)
        .await
        .unwrap();

        let nav_items = vec![
            crate::sec::models::DailyNavInfo {
                proj_id: proj_id.to_string(),
                unique_id: None,
                fund_class_name: Some("main".to_string()),
                nav_date: "2023-11-02".to_string(),
                net_asset: None,
                last_val: Some(dec!(11.9540)),
                sell_price: Some(dec!(11.9540)),
                buy_price: Some(dec!(11.9540)),
                last_upd_date: None,
            },
            crate::sec::models::DailyNavInfo {
                proj_id: proj_id.to_string(),
                unique_id: None,
                fund_class_name: Some("main".to_string()),
                nav_date: "2023-11-30".to_string(),
                net_asset: None,
                last_val: Some(dec!(12.0018)),
                sell_price: Some(dec!(12.0018)),
                buy_price: Some(dec!(12.0018)),
                last_upd_date: None,
            },
        ];

        Repository::upsert_nav_history(&pool, proj_id, &nav_items)
            .await
            .unwrap();

        // 2. Test get_nav_dates_for_month with fund_abbr = "tsp4-explorer"
        let month_dates =
            Repository::get_nav_dates_for_month(&pool, proj_id, "2023-11", Some("tsp4-explorer"))
                .await
                .unwrap();
        assert_eq!(
            month_dates.len(),
            2,
            "Must find both dates for 'main' class fallback when fund_abbr is passed"
        );
        assert_eq!(month_dates.get("2023-11-02").unwrap(), "11.9540");
        assert_eq!(month_dates.get("2023-11-30").unwrap(), "12.0018");

        // 3. Test get_nav_by_date on exact date
        let nav_res =
            Repository::get_nav_by_date(&pool, proj_id, "2023-11-30", Some("tsp4-explorer"))
                .await
                .unwrap()
                .expect("Must resolve NAV on 2023-11-30");
        assert_eq!(nav_res.nav, dec!(12.0018));
        assert!(nav_res.is_exact_date);

        // 4. Test get_nav_by_date on weekend/holiday date (nearest past date)
        let nav_past =
            Repository::get_nav_by_date(&pool, proj_id, "2023-11-05", Some("tsp4-explorer"))
                .await
                .unwrap()
                .expect("Must resolve nearest past NAV on 2023-11-02");
        assert_eq!(nav_past.nav, dec!(11.9540));
        assert_eq!(nav_past.nav_date, "2023-11-02");
        assert!(!nav_past.is_exact_date);
    }

    #[tokio::test]
    async fn test_market_funds_filtering_concentration_alerts_and_peers() {
        let pool = init_db("sqlite::memory:").await.unwrap();

        sqlx::query(
            r#"
            INSERT INTO funds (proj_id, proj_abbr_name, proj_name_th, proj_name_en, fund_status, last_nav, last_nav_date)
            VALUES
                ('M0311_2564', 'SCBNDQ', 'กองทุนเปิดไทยพาณิชย์ หุ้นยูเอส เอ็นดีคิว', 'SCB US Equity NDQ', 'Registered', '15.2500', '2026-12-03'),
                ('M0123_2560', 'KFNDQ', 'กองทุนเปิดกรุงศรี นาสแดค', 'Krungsri Nasdaq 100', 'Registered', '12.1000', '2026-12-03'),
                ('M0000_2552', 'KF-HIDIV', 'กองทุนเปิดกรุงศรีปันผล', 'Krungsri High Dividend', 'Registered', '7.0500', '2026-12-03')
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO fund_metadata (
                proj_id, fund_class_name, proj_abbr_name, amc_short, category, theme, region,
                master_fund_name, master_fund_group_id, effective_fx_hedge, tax_type, risk_level,
                dividend_policy, total_expense_ratio, return_1y, net_asset, latest_nav, latest_nav_date
            ) VALUES
                ('M0311_2564', 'SCBNDQ(E)', 'SCBNDQ', 'SCBAM', 'Equity', 'Tech', 'US', 'Invesco QQQ Trust', 'invesco qqq trust', 'Unhedged', NULL, 6, 'No', 0.95, 24.5, 2500000000.0, '15.2500', '2026-12-03'),
                ('M0123_2560', 'KFNDQ-A', 'KFNDQ', 'Krungsri', 'Equity', 'Tech', 'US', 'Invesco QQQ Trust', 'invesco qqq trust', 'Hedged', 'SSF', 6, 'No', 1.15, 22.1, 1200000000.0, '12.1000', '2026-12-03'),
                ('M0000_2552', 'HIDIV-D', 'KF-HIDIV', 'Krungsri', 'Equity', 'Dividend', 'Thailand', '', NULL, '', NULL, 6, 'Pay', 2.26, 18.0, 2000000000.0, '7.0500', '2026-12-03')
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO fund_dividends (proj_id, fund_class_name, book_close_date, payment_date, dividend_per_unit)
            VALUES ('M0000_2552', 'HIDIV-D', '2026-02-12', '2026-02-25', 0.22)
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO transactions (id, user_id, proj_id, fund_abbr, platform, trans_type, trans_date, units, unit_price, total_amount)
            VALUES
                ('t1', 'user_a', 'M0311_2564', 'SCBNDQ(E)', 'SCB', 'BUY', '2026-01-10', '100.0', '14.0', '1400.0'),
                ('t2', 'user_a', 'M0123_2560', 'KFNDQ-A', 'BAY', 'BUY', '2026-02-10', '50.0', '11.0', '550.0'),
                ('t3', 'user_b', 'M0000_2552', 'HIDIV-D', 'BAY', 'BUY', '2026-03-01', '200.0', '7.0', '1400.0')
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // Filter by theme = Tech + fx_hedge = UNHEDGED for user_a
        let res = Repository::get_market_funds(
            &pool,
            "user_a",
            &MarketFundsQueryParams {
                theme: Some("Tech".to_string()),
                fx_hedge: Some("UNHEDGED".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(res.total, 1);
        assert_eq!(res.items[0].proj_id, "M0311_2564");
        assert!(res.items[0].is_held_by_user);

        // user_a holds 2 funds sharing master_fund_group_id "invesco qqq trust" -> concentration alert!
        assert_eq!(res.concentration_alerts.len(), 1);
        assert_eq!(
            res.concentration_alerts[0].master_fund_group_id,
            "invesco qqq trust"
        );
        assert_eq!(
            res.concentration_alerts[0].held_funds,
            vec!["KFNDQ".to_string(), "SCBNDQ".to_string()]
        );

        // user_b only holds HIDIV-D -> 0 concentration alerts
        let res_b = Repository::get_market_funds(
            &pool,
            "user_b",
            &MarketFundsQueryParams {
                dividend_only: Some(true),
                held_only: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(res_b.total, 1);
        assert_eq!(res_b.items[0].proj_id, "M0000_2552");
        assert!(res_b.concentration_alerts.is_empty());

        // Detail endpoint for M0311_2564 must include M0123_2560 as master_fund_peer and user_a holding
        let detail = Repository::get_market_fund_detail(&pool, "user_a", "M0311_2564", None, None)
            .await
            .unwrap()
            .expect("detail must exist");
        assert_eq!(detail.master_fund_peers.len(), 1);
        assert_eq!(detail.master_fund_peers[0].proj_id, "M0123_2560");
        assert!(detail.user_holding.is_some());
        assert_eq!(detail.user_holding.unwrap().units, "100.0000");

        // Sorting assertions for total_expense_ratio, latest_nav, fund_class_name, and amc_short
        let by_ter = Repository::get_market_funds(
            &pool,
            "user_a",
            &MarketFundsQueryParams {
                sort_by: Some("total_expense_ratio".to_string()),
                sort_dir: Some("asc".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(
            by_ter
                .items
                .iter()
                .map(|i| i.fund_class_name.as_str())
                .collect::<Vec<_>>(),
            vec!["SCBNDQ(E)", "KFNDQ-A", "HIDIV-D"]
        );

        let by_nav_desc = Repository::get_market_funds(
            &pool,
            "user_a",
            &MarketFundsQueryParams {
                sort_by: Some("latest_nav".to_string()),
                sort_dir: Some("desc".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(by_nav_desc.items[0].fund_class_name, "SCBNDQ(E)");

        let by_class_asc = Repository::get_market_funds(
            &pool,
            "user_a",
            &MarketFundsQueryParams {
                sort_by: Some("fund_class_name".to_string()),
                sort_dir: Some("asc".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(by_class_asc.items[0].fund_class_name, "HIDIV-D");

        let by_amc_desc = Repository::get_market_funds(
            &pool,
            "user_a",
            &MarketFundsQueryParams {
                sort_by: Some("amc_short".to_string()),
                sort_dir: Some("desc".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(by_amc_desc.items[0].amc_short.as_deref(), Some("SCBAM"));
    }

    #[tokio::test]
    async fn test_update_pending_transaction_golden_rule_and_patch_behaviors() {
        let pool = init_db("sqlite::memory:").await.unwrap();
        let user_id = "user_golden";
        sqlx::query(
            r#"
            INSERT INTO pending_transactions (
                id, user_id, sync_batch_id, source_file, platform, raw_fund_name,
                trans_type, trans_date, units, unit_price, total_amount, fee, status
            ) VALUES
                ('stmt-full', ?1, 'b1', 'kbank.pdf', 'KBANK', 'FUND-A', 'SELL', '2026-03-01', '5000.0000', '10.0000', '49950.00', '50.00', 'PENDING'),
                ('stmt-missing-units', ?1, 'b1', 'kbank_order.pdf', 'KBANK', 'FUND-A', 'SELL', '2026-03-02', '0.0000', '10.0000', '950.00', '50.00', 'PENDING'),
                ('manual-row', ?1, 'manual', 'MANUAL_ENTRY', 'KBANK', 'FUND-A', 'BUY', '2026-03-03', '100.0000', '10.0000', '1000.00', '0.00', 'PENDING'),
                ('manual-batch-row', ?1, 'manual_batch', 'MANUAL_BATCH_ENTRY', 'KBANK', 'FUND-A', 'BUY', '2026-03-03', '100.0000', '10.0000', '1000.00', '0.00', 'PENDING'),
                ('patch-units-fee', ?1, 'b1', 'kbank.pdf', 'KBANK', 'FUND-A', 'SELL', '2026-03-04', '100.0000', '10.0000', '1000.00', '0.00', 'PENDING');
            "#,
        )
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

        let empty_patch = || crate::domain::models::PendingPatch {
            proj_id: None,
            fund_abbr: None,
            fund_name_th: None,
            fund_name_en: None,
            trans_type: None,
            trans_date: None,
            units: None,
            unit_price: None,
            total_amount: None,
            fee: None,
            platform: None,
            note: None,
        };

        // 1. Statement row with both units & total_amount: editing fee must NOT alter units or total_amount
        let mut p1 = empty_patch();
        p1.fee = Some(dec!(60.00));
        assert!(Repository::update_pending_transaction(&pool, "stmt-full", user_id, &p1).await.unwrap());
        let r1 = sqlx::query("SELECT units, total_amount, fee FROM pending_transactions WHERE id = 'stmt-full'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r1.get::<String, _>("units"), "5000.0000");
        assert_eq!(r1.get::<String, _>("total_amount"), "49950.00");
        assert_eq!(r1.get::<String, _>("fee"), "60.00");

        // 2. Patching units + fee together MUST recompute total_amount (rounded to 2dp)
        let mut p2 = empty_patch();
        p2.units = Some(dec!(200));
        p2.fee = Some(dec!(10));
        assert!(Repository::update_pending_transaction(&pool, "patch-units-fee", user_id, &p2).await.unwrap());
        let r2 = sqlx::query("SELECT units, total_amount FROM pending_transactions WHERE id = 'patch-units-fee'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r2.get::<String, _>("units"), "200.0000");
        assert_eq!(r2.get::<String, _>("total_amount"), "1990.00");

        // 3. Manual row: editing unit_price must preserve units (100) and recompute total_amount (1100.00)
        let mut p3 = empty_patch();
        p3.unit_price = Some(dec!(11));
        assert!(Repository::update_pending_transaction(&pool, "manual-row", user_id, &p3).await.unwrap());
        let r3 = sqlx::query("SELECT units, total_amount FROM pending_transactions WHERE id = 'manual-row'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r3.get::<String, _>("units"), "100.0000");
        assert_eq!(r3.get::<String, _>("total_amount"), "1100.00");

        // 3b. Manual batch row (MANUAL_BATCH_ENTRY): editing unit_price also preserves units and updates total_amount
        assert!(Repository::update_pending_transaction(&pool, "manual-batch-row", user_id, &p3).await.unwrap());
        let r3b = sqlx::query("SELECT units, total_amount FROM pending_transactions WHERE id = 'manual-batch-row'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r3b.get::<String, _>("units"), "100.0000");
        assert_eq!(r3b.get::<String, _>("total_amount"), "1100.00");

        // 4. Statement row missing units: editing fee keeps bank total_amount and fills missing units
        let mut p4 = empty_patch();
        p4.fee = Some(dec!(50));
        assert!(Repository::update_pending_transaction(&pool, "stmt-missing-units", user_id, &p4).await.unwrap());
        let r4 = sqlx::query("SELECT units, total_amount FROM pending_transactions WHERE id = 'stmt-missing-units'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r4.get::<String, _>("units"), "100.0000");
        assert_eq!(r4.get::<String, _>("total_amount"), "950.00");
    }

    #[tokio::test]
    async fn test_commit_pending_rejects_unknown_type_before_tx_and_skips_buy_fee_assumption() {
        let pool = init_db("sqlite::memory:").await.unwrap();
        let user_id = "user_unknown_check";

        let unk_id = Repository::insert_pending_transaction(
            &pool,
            user_id,
            &crate::domain::models::CreatePendingPayload {
                platform: "KBANK".to_string(),
                raw_fund_name: "FUND-X".to_string(),
                proj_id: Some("M0001".to_string()),
                fund_abbr: Some("FUND-X".to_string()),
                trans_type: "UNKNOWN".to_string(),
                trans_date: "2026-03-10".to_string(),
                units: dec!(100),
                unit_price: dec!(10),
                total_amount: None,
                fee: Some(dec!(50)),
                note: None,
                sync_batch_id: None,
                source_file: None,
            },
        )
        .await
        .unwrap();

        // UNKNOWN must NOT assume BUY (+ fee) -> 1000.00, not 1050.00
        let stored_unk_total: String = sqlx::query_scalar(
            "SELECT total_amount FROM pending_transactions WHERE id = ?1",
        )
        .bind(&unk_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored_unk_total, "1000.00");

        let ok_id = Repository::insert_pending_transaction(
            &pool,
            user_id,
            &crate::domain::models::CreatePendingPayload {
                platform: "KBANK".to_string(),
                raw_fund_name: "FUND-Y".to_string(),
                proj_id: Some("M0001".to_string()),
                fund_abbr: Some("FUND-Y".to_string()),
                trans_type: "BUY".to_string(),
                trans_date: "2026-03-11".to_string(),
                units: dec!(50),
                unit_price: dec!(10),
                total_amount: None,
                fee: Some(dec!(0)),
                note: None,
                sync_batch_id: None,
                source_file: None,
            },
        )
        .await
        .unwrap();

        let err = Repository::commit_pending_transactions(
            &pool,
            &[ok_id.clone(), unk_id.clone()],
            user_id,
        )
        .await
        .unwrap_err();
        let typed = err
            .downcast_ref::<InvalidPendingTransactionsError>()
            .expect("expected InvalidPendingTransactionsError");
        assert_eq!(typed.invalid_ids, vec![unk_id]);

        // Neither row should be committed into transactions
        let committed_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM transactions WHERE user_id = ?1",
        )
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(committed_count, 0);
    }

    #[tokio::test]
    async fn test_update_pending_recalculates_fee_when_changing_from_unknown() {
        let pool = init_db("sqlite::memory:").await.unwrap();
        let user_id = "user_unknown_recalc";
        sqlx::query(
            r#"
            INSERT INTO pending_transactions (
                id, user_id, sync_batch_id, source_file, platform, raw_fund_name,
                trans_type, trans_date, units, unit_price, total_amount, fee, status
            ) VALUES (
                'pend-unk-stmt', ?1, 'b1', 'kbank.pdf', 'KBANK', 'FUND-A',
                'UNKNOWN', '2026-03-12', '100.0000', '10.0000', '1000.00', '50.00', 'PENDING'
            )
            "#,
        )
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

        let patch = crate::domain::models::PendingPatch {
            proj_id: None,
            fund_abbr: None,
            fund_name_th: None,
            fund_name_en: None,
            trans_type: Some("BUY".to_string()),
            trans_date: None,
            units: None,
            unit_price: None,
            total_amount: None,
            fee: None,
            platform: None,
            note: None,
        };
        assert!(
            Repository::update_pending_transaction(&pool, "pend-unk-stmt", user_id, &patch)
                .await
                .unwrap()
        );
        let row = sqlx::query(
            "SELECT trans_type, total_amount FROM pending_transactions WHERE id = 'pend-unk-stmt'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(row.get::<String, _>("trans_type"), "BUY");
        assert_eq!(row.get::<String, _>("total_amount"), "1050.00");
    }
}
