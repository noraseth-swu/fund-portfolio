use crate::cron::DailyNavScheduler;
use crate::db::{DbPool, repository::Repository};
use chrono::{Datelike, Duration as ChronoDuration, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;
use tokio::sync::Mutex;

const THAI_FUND_NAV_BASE: &str =
    "https://raw.githubusercontent.com/pypptpp/thai-fund-nav/main/data";
const THAI_FUND_NAV_TREE_URL: &str =
    "https://api.github.com/repos/pypptpp/thai-fund-nav/git/trees/main?recursive=1";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MarketBackfillStatus {
    pub is_running: bool,
    pub completed: bool,
    pub range: String,
    pub total_days: usize,
    pub completed_days: usize,
    pub records_inserted: usize,
    pub current_date: Option<String>,
    pub error: Option<String>,
}

static MARKET_BACKFILL_STATE: LazyLock<Mutex<MarketBackfillStatus>> =
    LazyLock::new(|| Mutex::new(MarketBackfillStatus::default()));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSyncResult {
    pub funds_synced: usize,
    pub metadata_rows: usize,
    pub dividends_synced: usize,
    pub nav_rows_synced: usize,
    pub synced_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TotalReturnPoint {
    pub nav_date: String,
    pub nav: f64,
    pub dividend: Option<f64>,
    pub total_return_nav: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct FundsJsonPayload {
    #[serde(default)]
    pub updated: Option<String>,
    #[serde(default)]
    pub funds: Vec<FundJsonItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FundJsonItem {
    pub id: String,
    #[serde(default)]
    pub abbr: String,
    #[serde(default)]
    pub th: String,
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub amc: String,
    #[serde(default)]
    pub amc_th: String,
    #[serde(default)]
    pub cat: String,
    #[serde(default)]
    pub master: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub since: String,
    #[serde(default)]
    pub style: String,
    #[serde(default)]
    pub fx: String,
    #[serde(default)]
    pub master_country: String,
    #[serde(default)]
    pub policy: String,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub classes: HashMap<String, ClassMetaJsonItem>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct ClassMetaJsonItem {
    #[serde(default)]
    pub tax: String,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub who: String,
    #[serde(default)]
    pub isin: String,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct FactsheetJsonPayload {
    #[serde(default)]
    pub updated: Option<String>,
    #[serde(default)]
    pub funds: HashMap<String, HashMap<String, FactsheetEntryJson>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FactsheetEntryJson {
    #[serde(default)]
    pub asof: Option<String>,
    #[serde(default)]
    pub front: Option<f64>,
    #[serde(default)]
    pub back: Option<f64>,
    #[serde(default)]
    pub mgmt: Option<f64>,
    #[serde(default)]
    pub ter: Option<f64>,
    #[serde(default)]
    pub sd1y: Option<f64>,
    #[serde(default)]
    pub rytd: Option<f64>,
    #[serde(default)]
    pub r1y: Option<f64>,
    #[serde(default)]
    pub r3y: Option<f64>,
    #[serde(default)]
    pub r5y: Option<f64>,
    #[serde(default)]
    pub bmytd: Option<f64>,
    #[serde(default)]
    pub bm1y: Option<f64>,
    #[serde(default)]
    pub risk: Option<serde_json::Value>,
}

impl FactsheetEntryJson {
    pub fn parsed_risk_level(&self) -> Option<i64> {
        match &self.risk {
            Some(serde_json::Value::Number(n)) => n.as_i64(),
            Some(serde_json::Value::String(s)) => s.trim().parse::<i64>().ok(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct FactsheetLinksJsonPayload {
    #[serde(default)]
    pub updated: Option<String>,
    #[serde(default)]
    pub links: HashMap<String, HashMap<String, Vec<Option<String>>>>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct DividendsJsonPayload {
    #[serde(default)]
    pub updated: Option<String>,
    #[serde(default)]
    pub payouts: Vec<(String, String, String, Option<String>, f64)>,
    #[serde(default)]
    pub policy: HashMap<String, HashMap<String, String>>,
}

pub type DailyNavRowTuple = (
    String,
    String,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
);

#[derive(Debug, Clone, Deserialize)]
pub struct DailyNavFilePayload {
    pub date: String,
    #[serde(default)]
    pub rows: Vec<DailyNavRowTuple>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubTreeResponse {
    #[serde(default)]
    tree: Vec<GitHubTreeEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubTreeEntry {
    path: String,
}

fn contains_word_token(haystack: &str, token: &str) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric() && c != '&' && c != '.')
        .any(|w| w == token)
}

/// Classify a fund's investment theme and geographic region from its names and master fund.
pub fn classify_theme_and_region(
    name_en: &str,
    abbr: &str,
    name_th: &str,
    master: &str,
) -> (Option<String>, Option<String>) {
    let combined_lower = format!("{} {} {} {}", name_en, abbr, name_th, master).to_lowercase();

    let region = if combined_lower.contains("thaiesg")
        || combined_lower.contains("set50")
        || combined_lower.contains("set100")
        || combined_lower.contains("sethd")
        || combined_lower.contains("thai equity")
        || combined_lower.contains("thailand")
        || combined_lower.contains("หุ้นไทย")
        || combined_lower.contains("ตราสารหนี้ไทย")
        || combined_lower.contains("พันธบัตรรัฐบาล")
    {
        Some("Thailand".to_string())
    } else if combined_lower.contains("s&p 500")
        || combined_lower.contains("s&p500")
        || combined_lower.contains("nasdaq")
        || combined_lower.contains("ndq")
        || combined_lower.contains("us equity")
        || combined_lower.contains("u.s.")
        || combined_lower.contains("usa")
        || combined_lower.contains("russell")
        || combined_lower.contains("dow jones")
        || combined_lower.contains("america")
        || combined_lower.contains("อเมริกา")
        || combined_lower.contains("สหรัฐ")
        || contains_word_token(&combined_lower, "us")
    {
        Some("US".to_string())
    } else if combined_lower.contains("china")
        || combined_lower.contains("chinese")
        || combined_lower.contains("csi 300")
        || combined_lower.contains("csi300")
        || combined_lower.contains("hang seng")
        || combined_lower.contains("hong kong")
        || combined_lower.contains("h-share")
        || combined_lower.contains("a-share")
        || combined_lower.contains("chinext")
        || combined_lower.contains("จีน")
        || combined_lower.contains("ฮ่องกง")
    {
        Some("China".to_string())
    } else if combined_lower.contains("japan")
        || combined_lower.contains("nikkei")
        || combined_lower.contains("topix")
        || combined_lower.contains("ญี่ปุ่น")
    {
        Some("Japan".to_string())
    } else if combined_lower.contains("europe")
        || combined_lower.contains("euro")
        || combined_lower.contains("stoxx")
        || combined_lower.contains("german")
        || combined_lower.contains("ยุโรป")
        || combined_lower.contains("เยอรมัน")
    {
        Some("Europe".to_string())
    } else if combined_lower.contains("india")
        || combined_lower.contains("nifty")
        || combined_lower.contains("sensex")
        || combined_lower.contains("อินเดีย")
    {
        Some("India".to_string())
    } else if combined_lower.contains("vietnam")
        || combined_lower.contains("vn30")
        || combined_lower.contains("เวียดนาม")
    {
        Some("Vietnam".to_string())
    } else if combined_lower.contains("global")
        || combined_lower.contains("world")
        || combined_lower.contains("acwi")
        || combined_lower.contains("all country")
        || combined_lower.contains("ทั่วโลก")
    {
        Some("Global".to_string())
    } else if combined_lower.contains("asia") || combined_lower.contains("เอเชีย") {
        Some("Asia".to_string())
    } else {
        None
    };

    let theme = if combined_lower.contains("money market")
        || combined_lower.contains("ตลาดเงิน")
        || combined_lower.contains("treasury bill")
        || contains_word_token(&combined_lower, "daily")
    {
        Some("Money Market".to_string())
    } else if combined_lower.contains("semiconductor")
        || combined_lower.contains("technology")
        || contains_word_token(&combined_lower, "tech")
        || combined_lower.contains("robotics")
        || combined_lower.contains("artificial intelligence")
        || contains_word_token(&combined_lower, "ai")
        || combined_lower.contains("cyber")
        || combined_lower.contains("fintech")
        || combined_lower.contains("cloud")
        || combined_lower.contains("digital")
        || combined_lower.contains("nasdaq")
        || combined_lower.contains("ndq")
        || combined_lower.contains("qqq")
        || combined_lower.contains("เทคโนโลยี")
    {
        Some("Tech".to_string())
    } else if combined_lower.contains("healthcare")
        || combined_lower.contains("health care")
        || combined_lower.contains("biotech")
        || combined_lower.contains("pharma")
        || combined_lower.contains("genomic")
        || combined_lower.contains("medical")
        || combined_lower.contains("สุขภาพ")
        || combined_lower.contains("การแพทย์")
    {
        Some("Healthcare".to_string())
    } else if combined_lower.contains("gold") || combined_lower.contains("ทองคำ") {
        Some("Gold & Commodities".to_string())
    } else if combined_lower.contains("reit")
        || combined_lower.contains("property")
        || combined_lower.contains("real estate")
        || combined_lower.contains("infrastructure")
        || combined_lower.contains("อสังหา")
        || combined_lower.contains("โครงสร้างพื้นฐาน")
    {
        Some("Property & REIT".to_string())
    } else if combined_lower.contains("dividend")
        || combined_lower.contains("hidiv")
        || combined_lower.contains("high div")
        || combined_lower.contains("ปันผล")
    {
        Some("Dividend".to_string())
    } else if combined_lower.contains("esg")
        || combined_lower.contains("sustainab")
        || combined_lower.contains("clean energy")
        || combined_lower.contains("climate")
        || combined_lower.contains("ยั่งยืน")
    {
        Some("ESG".to_string())
    } else if combined_lower.contains("bond")
        || combined_lower.contains("fixed income")
        || combined_lower.contains("ตราสารหนี้")
        || combined_lower.contains("พันธบัตร")
    {
        Some("Bond".to_string())
    } else {
        None
    };

    (theme, region)
}

/// Normalize a Master Fund name into a noise-stripped canonical key.
pub fn master_key(name: &str) -> String {
    let noise_words: HashSet<&str> = [
        "กองทุนรวม",
        "กองทุนเปิด",
        "กองทุนหลัก",
        "กองทุน",
        "the",
        "fund",
        "funds",
        "sub-fund",
        "subfund",
        "sub",
        "feeder",
        "master",
        "class",
        "share",
        "shares",
        "sicav",
        "ucits",
        "etf",
        "plc",
        "ltd",
        "limited",
        "inc",
        "series",
        "umbrella",
        "of",
        "for",
        "and",
        "in",
        "a",
        "an",
    ]
    .into_iter()
    .collect();

    let cleaned: String = name
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '®' | '™' | '(' | ')' | '[' | ']' | ',' | '.' | '/' | '-' | ':' | '&' => ' ',
            _ => c,
        })
        .collect();

    let tokens: Vec<&str> = cleaned
        .split_whitespace()
        .filter(|w| !w.is_empty() && !noise_words.contains(*w))
        .collect();

    tokens.join(" ")
}

/// Group equivalent Master Fund names by merging shorter keys into a unique longer superset key.
pub fn group_masters(names: &[String]) -> HashMap<String, String> {
    let mut raw_to_key: HashMap<String, String> = HashMap::new();
    let mut distinct_keys: HashSet<String> = HashSet::new();

    for raw in names {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = master_key(trimmed);
        if key.is_empty() {
            continue;
        }
        raw_to_key.insert(raw.clone(), key.clone());
        distinct_keys.insert(key);
    }

    let mut keys: Vec<String> = distinct_keys.into_iter().collect();
    keys.sort_by(|a, b| {
        let wa = a.split_whitespace().count();
        let wb = b.split_whitespace().count();
        wa.cmp(&wb).then_with(|| a.cmp(b))
    });

    let word_sets: HashMap<String, HashSet<&str>> = keys
        .iter()
        .map(|k| (k.clone(), k.split_whitespace().collect::<HashSet<&str>>()))
        .collect();

    let mut parent: HashMap<String, String> = HashMap::new();
    for (idx, short_key) in keys.iter().enumerate() {
        let short_words = &word_sets[short_key];
        if short_words.is_empty() {
            continue;
        }
        let mut supersets: Vec<&String> = Vec::new();
        for long_key in keys.iter().skip(idx + 1) {
            let long_words = &word_sets[long_key];
            if long_words.len() > short_words.len()
                && short_words.iter().all(|w| long_words.contains(w))
            {
                supersets.push(long_key);
            }
        }
        if supersets.len() == 1 {
            parent.insert(short_key.clone(), supersets[0].clone());
        }
    }

    let resolve = |start: &str| -> String {
        let mut cur = start.to_string();
        let mut seen = HashSet::new();
        while let Some(next) = parent.get(&cur) {
            if !seen.insert(cur.clone()) {
                break;
            }
            cur = next.clone();
        }
        cur
    };

    raw_to_key
        .into_iter()
        .map(|(raw, key)| (raw, resolve(&key)))
        .collect()
}

/// Resolve effective FX hedge policy at share-class level (`-H` -> Hedged, `-UH` -> Unhedged).
pub fn effective_fx_hedge(fund_fx: &str, fund_class_name: &str) -> String {
    let cls_upper = fund_class_name.trim().to_uppercase();
    let cls_tokens: Vec<&str> = cls_upper
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    if cls_tokens.contains(&"UH") || cls_upper.ends_with("-UH") || cls_upper.contains("(UH)") {
        return "Unhedged".to_string();
    }
    if cls_tokens.contains(&"H") || cls_upper.ends_with("-H") || cls_upper.contains("(H)") {
        return "Hedged".to_string();
    }

    let fx_lower = fund_fx.trim().to_lowercase();
    if fx_lower.is_empty() {
        return String::new();
    }
    if fx_lower.contains("unhedg") || fx_lower.contains("ไม่ป้องกัน") {
        "Unhedged".to_string()
    } else if fx_lower.contains("dynamic") || fx_lower.contains("ดุลยพินิจ") {
        "Dynamic".to_string()
    } else if fx_lower.contains("hedg") || fx_lower.contains("ป้องกัน") {
        "Hedged".to_string()
    } else {
        fund_fx.trim().to_string()
    }
}

/// Normalize a share-class name by stripping punctuation/brackets/whitespace and uppercasing.
pub fn norm_class_name(name: &str) -> String {
    name.trim()
        .to_uppercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Fuzzy-match a target share-class name against candidate class names.
pub fn fuzzy_match_class<'a>(target: &str, candidates: &'a [String]) -> Option<&'a String> {
    if candidates.is_empty() {
        return None;
    }
    let target_trim = target.trim();

    if let Some(exact) = candidates
        .iter()
        .find(|c| c.trim().eq_ignore_ascii_case(target_trim))
    {
        return Some(exact);
    }

    let target_norm = norm_class_name(target_trim);
    if !target_norm.is_empty()
        && let Some(norm_hit) = candidates
            .iter()
            .find(|c| norm_class_name(c) == target_norm)
    {
        return Some(norm_hit);
    }

    if target_trim.is_empty() || target_trim.eq_ignore_ascii_case("main") {
        if let Some(main_hit) = candidates
            .iter()
            .find(|c| c.trim().is_empty() || c.trim().eq_ignore_ascii_case("main"))
        {
            return Some(main_hit);
        }
        if candidates.len() == 1 {
            return Some(&candidates[0]);
        }
    }

    if !target_norm.is_empty() {
        let mut best: Option<(&String, usize)> = None;
        for cand in candidates {
            let cand_norm = norm_class_name(cand);
            if cand_norm.is_empty() {
                continue;
            }
            if cand_norm.starts_with(&target_norm)
                || cand_norm.ends_with(&target_norm)
                || target_norm.starts_with(&cand_norm)
                || target_norm.ends_with(&cand_norm)
            {
                let diff = cand_norm.len().abs_diff(target_norm.len());
                if best.is_none_or(|(_, best_diff)| diff < best_diff) {
                    best = Some((cand, diff));
                }
            }
        }
        if let Some((cand, _)) = best {
            return Some(cand);
        }
    }

    None
}

/// Strip HTML tags/entities from policy descriptions and truncate safely on UTF-8 char boundaries.
pub fn strip_html_plain(html: &str, limit: usize) -> String {
    let mut out = String::with_capacity(html.len());
    let mut chars = html.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            for tc in chars.by_ref() {
                if tc == '>' {
                    break;
                }
                tag.push(tc);
            }
            let tag_name = tag
                .trim()
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                tag_name.as_str(),
                "p" | "br"
                    | "div"
                    | "li"
                    | "tr"
                    | "td"
                    | "th"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
            ) {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }

    let unescaped = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    let collapsed = unescaped.split_whitespace().collect::<Vec<_>>().join(" ");

    if limit > 0 && collapsed.chars().count() > limit {
        let truncated: String = collapsed.chars().take(limit).collect();
        format!("{}...", truncated.trim_end())
    } else {
        collapsed
    }
}

/// Compute cumulative Total Return NAV series by adding `dividend_per_unit` back on the first
/// trading date `nav_date >= book_close_date` within the series window.
pub fn compute_total_return_series(
    nav_rows: &[(String, f64)],
    dividends: &[(String, f64)],
) -> Vec<TotalReturnPoint> {
    if nav_rows.is_empty() {
        return Vec::new();
    }

    let mut sorted_nav = nav_rows.to_vec();
    sorted_nav.sort_by(|a, b| a.0.cmp(&b.0));

    let first_date = sorted_nav[0].0.as_str();
    let mut sorted_divs: Vec<(String, f64)> = dividends
        .iter()
        .filter(|(dt, amt)| dt.as_str() >= first_date && *amt > 0.0)
        .cloned()
        .collect();
    sorted_divs.sort_by(|a, b| a.0.cmp(&b.0));

    let mut div_idx = 0usize;
    let mut cum_div = 0.0_f64;
    let mut series = Vec::with_capacity(sorted_nav.len());

    for (nav_date, nav) in sorted_nav {
        let mut day_div = 0.0_f64;
        while div_idx < sorted_divs.len() && sorted_divs[div_idx].0 <= nav_date {
            day_div += sorted_divs[div_idx].1;
            cum_div += sorted_divs[div_idx].1;
            div_idx += 1;
        }

        let round6 = |v: f64| (v * 1_000_000.0).round() / 1_000_000.0;
        series.push(TotalReturnPoint {
            nav_date,
            nav: round6(nav),
            dividend: if day_div > 0.0 {
                Some(round6(day_div))
            } else {
                None
            },
            total_return_nav: round6(nav + cum_div),
        });
    }

    series
}

pub struct MarketSyncService;

impl MarketSyncService {
    fn build_http_client() -> Result<reqwest::Client, Box<dyn std::error::Error + Send + Sync>> {
        Ok(reqwest::Client::builder()
            .user_agent("FundPortfolio/1.0 (MarketIntelligence)")
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()?)
    }

    async fn fetch_json<T: serde::de::DeserializeOwned>(
        client: &reqwest::Client,
        url: &str,
    ) -> Result<T, Box<dyn std::error::Error + Send + Sync>> {
        let resp = client.get(url).send().await?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} fetching {}", resp.status(), url).into());
        }
        let body = resp.bytes().await?;
        Ok(serde_json::from_slice(&body)?)
    }

    async fn fetch_daily_file_list(
        client: &reqwest::Client,
    ) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
        let tree: GitHubTreeResponse = Self::fetch_json(client, THAI_FUND_NAV_TREE_URL).await?;
        let mut dates: Vec<String> = tree
            .tree
            .into_iter()
            .filter_map(|e| {
                e.path
                    .strip_prefix("data/daily/")
                    .and_then(|s| s.strip_suffix(".json"))
                    .map(str::to_string)
            })
            .collect();
        dates.sort();
        Ok(dates)
    }

    async fn upsert_daily_payload(
        pool: &DbPool,
        payload: &DailyNavFilePayload,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        if payload.rows.is_empty() {
            return Ok(0);
        }

        let mut tx = pool.begin().await?;
        let mut count = 0usize;

        for (proj_id, class_name, nav_opt, net_asset_opt, sell_opt, buy_opt) in &payload.rows {
            let Some(nav) = nav_opt else {
                continue;
            };
            let nav_str = format!("{nav:.4}");
            let buy_str = buy_opt.map(|v| format!("{v:.4}"));
            let sell_str = sell_opt.map(|v| format!("{v:.4}"));
            let cls = class_name.trim();

            sqlx::query(
                r#"
                INSERT INTO fund_nav_history (
                    proj_id, nav_date, fund_class_name, nav, buy_price, sell_price
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(proj_id, nav_date, fund_class_name) DO UPDATE SET
                    nav = excluded.nav,
                    buy_price = COALESCE(excluded.buy_price, fund_nav_history.buy_price),
                    sell_price = COALESCE(excluded.sell_price, fund_nav_history.sell_price),
                    updated_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(proj_id)
            .bind(&payload.date)
            .bind(cls)
            .bind(&nav_str)
            .bind(&buy_str)
            .bind(&sell_str)
            .execute(&mut *tx)
            .await?;

            if let Some(aum) = net_asset_opt {
                sqlx::query(
                    r#"
                    UPDATE fund_metadata
                    SET net_asset = ?1,
                        latest_nav = CASE
                            WHEN latest_nav_date IS NULL OR latest_nav_date <= ?2 THEN ?3
                            ELSE latest_nav
                        END,
                        latest_nav_date = CASE
                            WHEN latest_nav_date IS NULL OR latest_nav_date <= ?2 THEN ?2
                            ELSE latest_nav_date
                        END
                    WHERE proj_id = ?4 AND fund_class_name = ?5
                    "#,
                )
                .bind(aum)
                .bind(&payload.date)
                .bind(&nav_str)
                .bind(proj_id)
                .bind(cls)
                .execute(&mut *tx)
                .await?;
            }

            count += 1;
        }

        tx.commit().await?;
        Ok(count)
    }

    async fn recompute_missing_returns(
        pool: &DbPool,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let today_ict = DailyNavScheduler::now_ict().date_naive();
        let ytd_cutoff = format!("{:04}-01-01", today_ict.year());
        let d_1m = (today_ict - ChronoDuration::days(30))
            .format("%Y-%m-%d")
            .to_string();
        let d_3m = (today_ict - ChronoDuration::days(90))
            .format("%Y-%m-%d")
            .to_string();
        let d_6m = (today_ict - ChronoDuration::days(180))
            .format("%Y-%m-%d")
            .to_string();
        let d_1y = (today_ict - ChronoDuration::days(365))
            .format("%Y-%m-%d")
            .to_string();

        let rows = sqlx::query(
            r#"
            SELECT proj_id, fund_class_name, nav_date, CAST(nav AS REAL) AS nav_val
            FROM fund_nav_history
            WHERE nav_date >= ?1 AND CAST(nav AS REAL) > 0
            ORDER BY proj_id, fund_class_name, nav_date ASC
            "#,
        )
        .bind(&d_1y)
        .fetch_all(pool)
        .await?;

        let mut series_map: HashMap<(String, String), Vec<(String, f64)>> = HashMap::new();
        for r in rows {
            let pid: String = r.get("proj_id");
            let cls: String = r.get("fund_class_name");
            let dt: String = r.get("nav_date");
            let val: f64 = r.get("nav_val");
            series_map.entry((pid, cls)).or_default().push((dt, val));
        }

        let mut tx = pool.begin().await?;
        for ((pid, cls), pts) in series_map {
            if pts.is_empty() {
                continue;
            }
            let (latest_date, latest_nav) = &pts[pts.len() - 1];
            let pct_since = |base_val: f64| -> Option<f64> {
                if base_val > 0.0 {
                    Some((((latest_nav / base_val) - 1.0) * 100.0 * 100.0).round() / 100.0)
                } else {
                    None
                }
            };

            let r1d = if pts.len() >= 2 {
                pct_since(pts[pts.len() - 2].1)
            } else {
                None
            };
            let r1w = if pts.len() >= 6 {
                pct_since(pts[pts.len() - 6].1)
            } else {
                None
            };
            let first_on_or_after = |cutoff: &str| -> Option<f64> {
                pts.iter()
                    .find(|(dt, _)| dt.as_str() >= cutoff)
                    .map(|(_, v)| *v)
            };
            let r1m = first_on_or_after(&d_1m).and_then(pct_since);
            let r3m = first_on_or_after(&d_3m).and_then(pct_since);
            let r6m = first_on_or_after(&d_6m).and_then(pct_since);
            let rytd = first_on_or_after(&ytd_cutoff).and_then(pct_since);
            let r1y = if pts[0].0.as_str() <= d_1y.as_str() {
                pct_since(pts[0].1)
            } else {
                None
            };

            let latest_nav_str = format!("{latest_nav:.4}");
            sqlx::query(
                r#"
                UPDATE fund_metadata
                SET latest_nav = COALESCE(?1, latest_nav),
                    latest_nav_date = COALESCE(?2, latest_nav_date),
                    return_1d = COALESCE(?3, return_1d),
                    return_1w = COALESCE(?4, return_1w),
                    return_1m = COALESCE(?5, return_1m),
                    return_3m = COALESCE(?6, return_3m),
                    return_6m = COALESCE(?7, return_6m),
                    return_ytd = COALESCE(return_ytd, ?8),
                    return_1y = COALESCE(return_1y, ?9)
                WHERE proj_id = ?10 AND fund_class_name = ?11
                "#,
            )
            .bind(&latest_nav_str)
            .bind(latest_date)
            .bind(r1d)
            .bind(r1w)
            .bind(r1m)
            .bind(r3m)
            .bind(r6m)
            .bind(rytd)
            .bind(r1y)
            .bind(&pid)
            .bind(&cls)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Sync full fund catalog, factsheet metadata (incrementally), factsheet links,
    /// dividend payouts, and recent 21 days of daily NAV snapshots from `thai-fund-nav`.
    pub async fn sync_market_snapshot(
        pool: &DbPool,
    ) -> Result<MarketSyncResult, Box<dyn std::error::Error + Send + Sync>> {
        let log_id = Repository::insert_scheduled_sync_log(pool, "MARKET_SNAPSHOT_SYNC")
            .await
            .ok();

        let sync_res = Self::sync_market_snapshot_inner(pool).await;
        if let Some(id) = log_id {
            match &sync_res {
                Ok(res) => {
                    let _ = Repository::complete_scheduled_sync_log(
                        pool,
                        id,
                        "SUCCESS",
                        res.metadata_rows as i64,
                        None,
                    )
                    .await;
                }
                Err(e) => {
                    let err_msg = e.to_string();
                    let _ = Repository::complete_scheduled_sync_log(
                        pool,
                        id,
                        "FAILED",
                        0,
                        Some(&err_msg),
                    )
                    .await;
                }
            }
        }
        sync_res
    }

    async fn sync_market_snapshot_inner(
        pool: &DbPool,
    ) -> Result<MarketSyncResult, Box<dyn std::error::Error + Send + Sync>> {
        let client = Self::build_http_client()?;

        let funds_url = format!("{THAI_FUND_NAV_BASE}/funds.json");
        let factsheet_url = format!("{THAI_FUND_NAV_BASE}/factsheet.json");
        let links_url = format!("{THAI_FUND_NAV_BASE}/factsheet_links.json");
        let dividends_url = format!("{THAI_FUND_NAV_BASE}/dividends.json");

        let (funds_res, factsheet_res, links_res, div_res, daily_dates_res) = tokio::join!(
            Self::fetch_json::<FundsJsonPayload>(&client, &funds_url),
            Self::fetch_json::<FactsheetJsonPayload>(&client, &factsheet_url),
            Self::fetch_json::<FactsheetLinksJsonPayload>(&client, &links_url),
            Self::fetch_json::<DividendsJsonPayload>(&client, &dividends_url),
            Self::fetch_daily_file_list(&client),
        );

        let funds_payload = funds_res?;
        let factsheet_payload = factsheet_res?;
        let links_payload = links_res?;
        let div_payload = div_res?;
        let daily_dates = daily_dates_res.unwrap_or_default();

        // Load existing factsheet_as_of for incremental updates
        let existing_rows =
            sqlx::query("SELECT proj_id, fund_class_name, factsheet_as_of FROM fund_metadata")
                .fetch_all(pool)
                .await
                .unwrap_or_default();
        let mut existing_as_of: HashMap<(String, String), String> = HashMap::new();
        for r in existing_rows {
            let pid: String = r.get("proj_id");
            let cls: String = r.get("fund_class_name");
            let asof: Option<String> = r.get("factsheet_as_of");
            if let Some(a) = asof
                && !a.trim().is_empty()
            {
                existing_as_of.insert((pid, cls), a);
            }
        }

        // Compute master_fund_group_id across all funds
        let master_names: Vec<String> = funds_payload
            .funds
            .iter()
            .map(|f| f.master.clone())
            .filter(|m| !m.trim().is_empty())
            .collect();
        let master_groups = group_masters(&master_names);

        let mut tx = pool.begin().await?;
        let mut funds_synced = 0usize;
        let mut metadata_rows = 0usize;

        for f in &funds_payload.funds {
            let proj_id = f.id.trim();
            if proj_id.is_empty() {
                continue;
            }
            let plain_policy = strip_html_plain(&f.policy, 1200);
            let master_group_id = master_groups.get(&f.master).cloned();
            let (auto_theme, auto_region) =
                classify_theme_and_region(&f.en, &f.abbr, &f.th, &f.master);
            let final_theme = if !f.theme.trim().is_empty() {
                Some(f.theme.trim().to_string())
            } else {
                auto_theme
            };
            let final_region = if !f.region.trim().is_empty() {
                Some(f.region.trim().to_string())
            } else {
                auto_region
            };

            sqlx::query(
                r#"
                INSERT INTO funds (
                    proj_id, proj_abbr_name, proj_name_th, proj_name_en, fund_status, policy_desc
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(proj_id) DO UPDATE SET
                    proj_abbr_name = COALESCE(NULLIF(excluded.proj_abbr_name, ''), funds.proj_abbr_name),
                    proj_name_th = COALESCE(NULLIF(excluded.proj_name_th, ''), funds.proj_name_th),
                    proj_name_en = COALESCE(NULLIF(excluded.proj_name_en, ''), funds.proj_name_en),
                    fund_status = COALESCE(NULLIF(excluded.fund_status, ''), funds.fund_status),
                    policy_desc = COALESCE(NULLIF(excluded.policy_desc, ''), funds.policy_desc),
                    updated_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(proj_id)
            .bind(&f.abbr)
            .bind(&f.th)
            .bind(&f.en)
            .bind(&f.status)
            .bind(&plain_policy)
            .execute(&mut *tx)
            .await?;
            funds_synced += 1;

            // Collect share classes for this project
            let mut class_names: Vec<String> = f.classes.keys().cloned().collect();
            if class_names.is_empty() {
                class_names.push("main".to_string());
            }
            class_names.sort();

            let proj_facts = factsheet_payload.funds.get(proj_id);
            let proj_fact_keys: Vec<String> = proj_facts
                .map(|m| m.keys().filter(|k| *k != "*").cloned().collect())
                .unwrap_or_default();
            let proj_star_fact = proj_facts.and_then(|m| m.get("*"));

            let proj_links = links_payload.links.get(proj_id);
            let proj_link_keys: Vec<String> = proj_links
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();

            let proj_div_policy = div_payload.policy.get(proj_id);
            let proj_div_keys: Vec<String> = proj_div_policy
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();

            for cls_name in class_names {
                let cls_meta = f.classes.get(&cls_name);
                let tax_type = cls_meta
                    .map(|m| m.tax.trim().to_uppercase())
                    .filter(|s| !s.is_empty());
                let eff_fx = effective_fx_hedge(&f.fx, &cls_name);

                let fact_entry = proj_facts.and_then(|m| {
                    m.get(&cls_name).or_else(|| {
                        fuzzy_match_class(&cls_name, &proj_fact_keys).and_then(|k| m.get(k))
                    })
                });
                let new_as_of = fact_entry
                    .and_then(|e| e.asof.as_deref())
                    .unwrap_or("")
                    .trim();
                let prev_as_of = existing_as_of
                    .get(&(proj_id.to_string(), cls_name.clone()))
                    .map(String::as_str)
                    .unwrap_or("");
                let should_update_factsheet =
                    fact_entry.is_some() && (new_as_of.is_empty() || new_as_of != prev_as_of);

                let link_pair = proj_links.and_then(|m| {
                    m.get(&cls_name).or_else(|| {
                        fuzzy_match_class(&cls_name, &proj_link_keys).and_then(|k| m.get(k))
                    })
                });
                let factsheet_url = link_pair
                    .and_then(|v| v.first())
                    .and_then(|o| o.as_deref())
                    .filter(|s| !s.trim().is_empty());
                let sec_url = link_pair
                    .and_then(|v| v.get(1))
                    .and_then(|o| o.as_deref())
                    .filter(|s| !s.trim().is_empty());

                let div_pol = proj_div_policy
                    .and_then(|m| {
                        m.get(&cls_name).or_else(|| {
                            fuzzy_match_class(&cls_name, &proj_div_keys).and_then(|k| m.get(k))
                        })
                    })
                    .map(|raw| match raw.trim().to_uppercase().as_str() {
                        "Y" | "PAY" => "Pay".to_string(),
                        "N" | "NO" => "No".to_string(),
                        other => other.to_string(),
                    });

                let risk_level = fact_entry
                    .and_then(|e| e.parsed_risk_level())
                    .or_else(|| proj_star_fact.and_then(|e| e.parsed_risk_level()));

                if should_update_factsheet {
                    let fe = fact_entry.expect("fact_entry checked is_some");
                    sqlx::query(
                        r#"
                        INSERT INTO fund_metadata (
                            proj_id, fund_class_name, proj_abbr_name, amc_short, amc_name_th,
                            category, theme, region, master_fund_name, master_fund_group_id,
                            master_country, fx_policy, effective_fx_hedge, tax_type, style,
                            policy_text, inception_date, risk_level, dividend_policy,
                            front_end_fee, back_end_fee, mgmt_fee, total_expense_ratio, sd_1y,
                            return_ytd, return_1y, return_3y, return_5y,
                            benchmark_ytd, benchmark_1y, factsheet_url, sec_url, factsheet_as_of
                        ) VALUES (
                            ?1, ?2, ?3, ?4, ?5,
                            ?6, ?7, ?8, ?9, ?10,
                            ?11, ?12, ?13, ?14, ?15,
                            ?16, ?17, ?18, ?19,
                            ?20, ?21, ?22, ?23, ?24,
                            ?25, ?26, ?27, ?28,
                            ?29, ?30, ?31, ?32, ?33
                        )
                        ON CONFLICT(proj_id, fund_class_name) DO UPDATE SET
                            proj_abbr_name = excluded.proj_abbr_name,
                            amc_short = excluded.amc_short,
                            amc_name_th = excluded.amc_name_th,
                            category = excluded.category,
                            theme = COALESCE(excluded.theme, fund_metadata.theme),
                            region = COALESCE(excluded.region, fund_metadata.region),
                            master_fund_name = excluded.master_fund_name,
                            master_fund_group_id = excluded.master_fund_group_id,
                            master_country = excluded.master_country,
                            fx_policy = excluded.fx_policy,
                            effective_fx_hedge = excluded.effective_fx_hedge,
                            tax_type = COALESCE(excluded.tax_type, fund_metadata.tax_type),
                            style = excluded.style,
                            policy_text = excluded.policy_text,
                            inception_date = excluded.inception_date,
                            risk_level = COALESCE(excluded.risk_level, fund_metadata.risk_level),
                            dividend_policy = COALESCE(excluded.dividend_policy, fund_metadata.dividend_policy),
                            front_end_fee = excluded.front_end_fee,
                            back_end_fee = excluded.back_end_fee,
                            mgmt_fee = excluded.mgmt_fee,
                            total_expense_ratio = excluded.total_expense_ratio,
                            sd_1y = excluded.sd_1y,
                            return_ytd = excluded.return_ytd,
                            return_1y = excluded.return_1y,
                            return_3y = excluded.return_3y,
                            return_5y = excluded.return_5y,
                            benchmark_ytd = excluded.benchmark_ytd,
                            benchmark_1y = excluded.benchmark_1y,
                            factsheet_url = COALESCE(excluded.factsheet_url, fund_metadata.factsheet_url),
                            sec_url = COALESCE(excluded.sec_url, fund_metadata.sec_url),
                            factsheet_as_of = excluded.factsheet_as_of,
                            updated_at = CURRENT_TIMESTAMP
                        "#,
                    )
                    .bind(proj_id)
                    .bind(&cls_name)
                    .bind(&f.abbr)
                    .bind(&f.amc)
                    .bind(&f.amc_th)
                    .bind(&f.cat)
                    .bind(&final_theme)
                    .bind(&final_region)
                    .bind(&f.master)
                    .bind(&master_group_id)
                    .bind(&f.master_country)
                    .bind(&f.fx)
                    .bind(&eff_fx)
                    .bind(&tax_type)
                    .bind(&f.style)
                    .bind(&plain_policy)
                    .bind(&f.since)
                    .bind(risk_level)
                    .bind(&div_pol)
                    .bind(fe.front)
                    .bind(fe.back)
                    .bind(fe.mgmt)
                    .bind(fe.ter)
                    .bind(fe.sd1y)
                    .bind(fe.rytd)
                    .bind(fe.r1y)
                    .bind(fe.r3y)
                    .bind(fe.r5y)
                    .bind(fe.bmytd)
                    .bind(fe.bm1y)
                    .bind(factsheet_url)
                    .bind(sec_url)
                    .bind(fe.asof.as_deref())
                    .execute(&mut *tx)
                    .await?;
                } else {
                    sqlx::query(
                        r#"
                        INSERT INTO fund_metadata (
                            proj_id, fund_class_name, proj_abbr_name, amc_short, amc_name_th,
                            category, theme, region, master_fund_name, master_fund_group_id,
                            master_country, fx_policy, effective_fx_hedge, tax_type, style,
                            policy_text, inception_date, risk_level, dividend_policy,
                            factsheet_url, sec_url
                        ) VALUES (
                            ?1, ?2, ?3, ?4, ?5,
                            ?6, ?7, ?8, ?9, ?10,
                            ?11, ?12, ?13, ?14, ?15,
                            ?16, ?17, ?18, ?19,
                            ?20, ?21
                        )
                        ON CONFLICT(proj_id, fund_class_name) DO UPDATE SET
                            proj_abbr_name = excluded.proj_abbr_name,
                            amc_short = excluded.amc_short,
                            amc_name_th = excluded.amc_name_th,
                            category = excluded.category,
                            theme = COALESCE(excluded.theme, fund_metadata.theme),
                            region = COALESCE(excluded.region, fund_metadata.region),
                            master_fund_name = excluded.master_fund_name,
                            master_fund_group_id = excluded.master_fund_group_id,
                            master_country = excluded.master_country,
                            fx_policy = excluded.fx_policy,
                            effective_fx_hedge = excluded.effective_fx_hedge,
                            tax_type = COALESCE(excluded.tax_type, fund_metadata.tax_type),
                            style = excluded.style,
                            policy_text = excluded.policy_text,
                            inception_date = excluded.inception_date,
                            risk_level = COALESCE(excluded.risk_level, fund_metadata.risk_level),
                            dividend_policy = COALESCE(excluded.dividend_policy, fund_metadata.dividend_policy),
                            factsheet_url = COALESCE(excluded.factsheet_url, fund_metadata.factsheet_url),
                            sec_url = COALESCE(excluded.sec_url, fund_metadata.sec_url),
                            updated_at = CURRENT_TIMESTAMP
                        "#,
                    )
                    .bind(proj_id)
                    .bind(&cls_name)
                    .bind(&f.abbr)
                    .bind(&f.amc)
                    .bind(&f.amc_th)
                    .bind(&f.cat)
                    .bind(&final_theme)
                    .bind(&final_region)
                    .bind(&f.master)
                    .bind(&master_group_id)
                    .bind(&f.master_country)
                    .bind(&f.fx)
                    .bind(&eff_fx)
                    .bind(&tax_type)
                    .bind(&f.style)
                    .bind(&plain_policy)
                    .bind(&f.since)
                    .bind(risk_level)
                    .bind(&div_pol)
                    .bind(factsheet_url)
                    .bind(sec_url)
                    .execute(&mut *tx)
                    .await?;
                }
                metadata_rows += 1;
            }
        }

        // Upsert dividends
        let mut dividends_synced = 0usize;
        for (proj_id, cls_name, book_close_date, payment_date, amount) in &div_payload.payouts {
            sqlx::query(
                r#"
                INSERT INTO fund_dividends (
                    proj_id, fund_class_name, book_close_date, payment_date, dividend_per_unit
                ) VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(proj_id, fund_class_name, book_close_date) DO UPDATE SET
                    payment_date = COALESCE(excluded.payment_date, fund_dividends.payment_date),
                    dividend_per_unit = excluded.dividend_per_unit
                "#,
            )
            .bind(proj_id.trim())
            .bind(cls_name.trim())
            .bind(book_close_date.trim())
            .bind(payment_date.as_deref())
            .bind(amount)
            .execute(&mut *tx)
            .await?;
            dividends_synced += 1;
        }
        tx.commit().await?;

        // Sync recent 21 available daily snapshot files
        let recent_dates: Vec<String> = daily_dates.into_iter().rev().take(21).collect();
        let mut nav_rows_synced = 0usize;
        for date_str in recent_dates.into_iter().rev() {
            let url = format!("{THAI_FUND_NAV_BASE}/daily/{date_str}.json");
            match Self::fetch_json::<DailyNavFilePayload>(&client, &url).await {
                Ok(daily_payload) => {
                    nav_rows_synced += Self::upsert_daily_payload(pool, &daily_payload).await?;
                }
                Err(e) => {
                    tracing::warn!("[Market Sync] Skipping daily file {}: {}", date_str, e);
                }
            }
        }

        Self::recompute_missing_returns(pool).await?;

        let synced_at = DailyNavScheduler::now_ict().to_rfc3339();
        tracing::info!(
            "[Market Sync] Completed: {} funds, {} metadata rows, {} dividends, {} NAV rows",
            funds_synced,
            metadata_rows,
            dividends_synced,
            nav_rows_synced
        );

        Ok(MarketSyncResult {
            funds_synced,
            metadata_rows,
            dividends_synced,
            nav_rows_synced,
            synced_at,
        })
    }

    pub async fn get_backfill_status() -> MarketBackfillStatus {
        MARKET_BACKFILL_STATE.lock().await.clone()
    }

    /// Start background fast bulk backfill from `thai-fund-nav/data/daily/*.json` for `"1Y"`, `"3Y"`, or `"ALL"`.
    pub async fn start_bulk_backfill(
        pool: DbPool,
        range: String,
    ) -> Result<MarketBackfillStatus, String> {
        let normalized_range = match range.trim().to_uppercase().as_str() {
            "1Y" | "" => "1Y".to_string(),
            "3Y" => "3Y".to_string(),
            "ALL" => "ALL".to_string(),
            other => return Err(format!("Unsupported backfill range: {other}")),
        };

        {
            let mut guard = MARKET_BACKFILL_STATE.lock().await;
            if guard.is_running {
                return Ok(guard.clone());
            }
            *guard = MarketBackfillStatus {
                is_running: true,
                completed: false,
                range: normalized_range.clone(),
                total_days: 0,
                completed_days: 0,
                records_inserted: 0,
                current_date: None,
                error: None,
            };
        }

        let initial_status = Self::get_backfill_status().await;

        tokio::spawn(async move {
            let today_ict = DailyNavScheduler::now_ict().date_naive();
            let cutoff_date = match normalized_range.as_str() {
                "1Y" => (today_ict - ChronoDuration::days(365))
                    .format("%Y-%m-%d")
                    .to_string(),
                "3Y" => (today_ict - ChronoDuration::days(365 * 3))
                    .format("%Y-%m-%d")
                    .to_string(),
                _ => "2016-01-01".to_string(),
            };
            let rolling_21_cutoff = (today_ict - ChronoDuration::days(21))
                .format("%Y-%m-%d")
                .to_string();

            let res: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
                let client = Self::build_http_client()?;
                let all_dates = Self::fetch_daily_file_list(&client).await?;

                let existing_rows = sqlx::query(
                    r#"
                    SELECT nav_date
                    FROM fund_nav_history
                    WHERE nav_date >= ?1
                    GROUP BY nav_date
                    HAVING COUNT(*) >= 100
                    "#,
                )
                .bind(&cutoff_date)
                .fetch_all(&pool)
                .await
                .unwrap_or_default();

                let existing_dates: HashSet<String> = existing_rows
                    .into_iter()
                    .map(|r| r.get::<String, _>("nav_date"))
                    .collect();

                let target_dates: Vec<String> = all_dates
                    .into_iter()
                    .filter(|d| {
                        d.as_str() >= cutoff_date.as_str()
                            && (!existing_dates.contains(d)
                                || d.as_str() >= rolling_21_cutoff.as_str())
                    })
                    .collect();

                {
                    let mut guard = MARKET_BACKFILL_STATE.lock().await;
                    guard.total_days = target_dates.len();
                }

                for date_str in target_dates {
                    {
                        let mut guard = MARKET_BACKFILL_STATE.lock().await;
                        guard.current_date = Some(date_str.clone());
                    }

                    let url = format!("{THAI_FUND_NAV_BASE}/daily/{date_str}.json");
                    match Self::fetch_json::<DailyNavFilePayload>(&client, &url).await {
                        Ok(payload) => {
                            let inserted = Self::upsert_daily_payload(&pool, &payload).await?;
                            let mut guard = MARKET_BACKFILL_STATE.lock().await;
                            guard.completed_days += 1;
                            guard.records_inserted += inserted;
                        }
                        Err(e) => {
                            tracing::warn!("[Market Backfill] Failed fetching {}: {}", date_str, e);
                            let mut guard = MARKET_BACKFILL_STATE.lock().await;
                            guard.completed_days += 1;
                        }
                    }
                }

                Self::recompute_missing_returns(&pool).await?;
                Ok(())
            }
            .await;

            let mut guard = MARKET_BACKFILL_STATE.lock().await;
            guard.is_running = false;
            match res {
                Ok(()) => {
                    guard.completed = true;
                    guard.current_date = None;
                }
                Err(e) => {
                    guard.completed = false;
                    guard.error = Some(e.to_string());
                }
            }
        });

        Ok(initial_status)
    }
}

/// Parse date string helper for range calculations.
pub fn range_start_date(range: &str, today_ict: NaiveDate) -> Option<String> {
    let dt = match range.trim().to_uppercase().as_str() {
        "1M" => Some(today_ict - ChronoDuration::days(30)),
        "3M" => Some(today_ict - ChronoDuration::days(90)),
        "6M" => Some(today_ict - ChronoDuration::days(180)),
        "YTD" => NaiveDate::from_ymd_opt(today_ict.year(), 1, 1),
        "1Y" => Some(today_ict - ChronoDuration::days(365)),
        "3Y" => Some(today_ict - ChronoDuration::days(365 * 3)),
        "ALL" => None,
        _ => Some(today_ict - ChronoDuration::days(365)),
    };
    dt.map(|d| d.format("%Y-%m-%d").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_theme_and_region_rules() {
        assert_eq!(
            classify_theme_and_region(
                "SCB US Equity NDQ Fund",
                "SCBNDQ(E)",
                "กองทุนเปิดไทยพาณิชย์ หุ้นยูเอส เอ็นดีคิว",
                "Invesco QQQ Trust"
            ),
            (Some("Tech".to_string()), Some("US".to_string()))
        );
        assert_eq!(
            classify_theme_and_region(
                "K Global Healthcare Equity",
                "K-GHEALTH",
                "กองทุนเปิดเค โกลบอล เฮลท์แคร์",
                "JPMorgan Global Healthcare"
            ),
            (Some("Healthcare".to_string()), Some("Global".to_string()))
        );
        assert_eq!(
            classify_theme_and_region(
                "Krungsri High Dividend Fund",
                "KF-HIDIV",
                "กองทุนเปิดกรุงศรีปันผล",
                ""
            ),
            (Some("Dividend".to_string()), None)
        );
        assert_eq!(
            classify_theme_and_region("1 A.M. DAILY FUND", "1AM-DAILY", "กองทุนเปิดวรรณเดลี่", ""),
            (Some("Money Market".to_string()), None)
        );
        assert_eq!(
            classify_theme_and_region(
                "Bualuang Thai Equity ESG",
                "B-THAIESG",
                "กองทุนรวมไทยเพื่อความยั่งยืน",
                ""
            ),
            (Some("ESG".to_string()), Some("Thailand".to_string()))
        );
    }

    #[test]
    fn test_master_key_and_group_masters_merges_unique_superset() {
        assert_eq!(
            master_key("The Invesco QQQ Trust® (Feeder)"),
            "invesco qqq trust"
        );
        let names = vec![
            "Invesco QQQ Trust".to_string(),
            "Invesco QQQ Trust Series 1".to_string(),
            "JPMorgan Global Healthcare Fund".to_string(),
            "BlackRock World Tech".to_string(),
            "BlackRock World Tech Fund A".to_string(),
        ];
        let grouped = group_masters(&names);
        assert_eq!(
            grouped["Invesco QQQ Trust"],
            grouped["Invesco QQQ Trust Series 1"]
        );
        assert_ne!(
            grouped["Invesco QQQ Trust"],
            grouped["JPMorgan Global Healthcare Fund"]
        );
        // "BlackRock World Tech" has only one superset "BlackRock World Tech Fund A" (key "blackrock world tech a")
        assert_eq!(
            grouped["BlackRock World Tech"],
            grouped["BlackRock World Tech Fund A"]
        );
    }

    #[test]
    fn test_effective_fx_hedge_class_override_and_fallback() {
        assert_eq!(
            effective_fx_hedge("Dynamic hedging", "KKP US500-UH-E"),
            "Unhedged"
        );
        assert_eq!(effective_fx_hedge("Unhedged", "KKP US500-H-A"), "Hedged");
        assert_eq!(
            effective_fx_hedge("Fully hedged (95–105%)", "1AM-DAILY-RA"),
            "Hedged"
        );
        assert_eq!(
            effective_fx_hedge("Dynamic hedging (0–105%)", "tsp5-gogetter-SSF"),
            "Dynamic"
        );
    }

    #[test]
    fn test_norm_class_name_and_fuzzy_match_class() {
        assert_eq!(norm_class_name("SCBNDQ(E)"), "SCBNDQE");
        assert_eq!(norm_class_name("K-USXNDQ-A(A)"), "KUSXNDQAA");

        let candidates = vec![
            "SCBNDQ(A)".to_string(),
            "SCBNDQ(E)".to_string(),
            "SCBNDQ(SSF)".to_string(),
        ];
        assert_eq!(
            fuzzy_match_class("SCBNDQ-E", &candidates).map(String::as_str),
            Some("SCBNDQ(E)")
        );
        assert_eq!(fuzzy_match_class("missing", &candidates), None);
    }

    #[test]
    fn test_strip_html_plain() {
        let html = "<p>Invests in <b>Global&nbsp;Equities</b> &amp; <i>Tech</i>.</p>";
        assert_eq!(
            strip_html_plain(html, 0),
            "Invests in Global Equities & Tech."
        );
        assert_eq!(strip_html_plain("สวัสดี กองทุนรวมไทย", 6), "สวัสดี...");
    }

    #[test]
    fn test_compute_total_return_series_adds_dividend_on_first_nav_ge_xd() {
        let nav_rows = vec![
            ("2026-02-10".to_string(), 10.0),
            ("2026-02-12".to_string(), 9.8),
            ("2026-02-13".to_string(), 9.9),
            ("2026-02-16".to_string(), 9.75),
        ];
        let dividends = vec![
            ("2026-02-01".to_string(), 0.50), // Before chart window -> ignored
            ("2026-02-11".to_string(), 0.20), // Applied on 2026-02-12
            ("2026-02-16".to_string(), 0.15), // Applied on 2026-02-16
        ];

        let series = compute_total_return_series(&nav_rows, &dividends);
        assert_eq!(series.len(), 4);
        assert_eq!(series[0].dividend, None);
        assert_eq!(series[0].total_return_nav, 10.0);

        assert_eq!(series[1].dividend, Some(0.20));
        assert_eq!(series[1].total_return_nav, 10.0);

        assert_eq!(series[2].dividend, None);
        assert_eq!(series[2].total_return_nav, 10.1);

        assert_eq!(series[3].dividend, Some(0.15));
        assert_eq!(series[3].total_return_nav, 10.1);
    }

    #[test]
    fn test_parse_thai_fund_nav_json_fixtures() {
        let funds_json = r#"{
            "v": 3,
            "updated": "2026-12-03T22:59+07:00",
            "funds": [{
                "id": "M0000_2552",
                "abbr": "KF-HIDIV",
                "th": "กองทุนเปิดกรุงศรีหุ้นปันผล",
                "en": "Krungsri Dividend Equity",
                "amc": "Krungsri",
                "amc_th": "บลจ.กรุงศรี",
                "cat": "Equity",
                "master": "",
                "status": "Registered",
                "since": "2009-02-01",
                "style": "Active",
                "fx": "",
                "master_country": "ไทย",
                "policy": "<p>High dividend</p>",
                "classes": {
                    "HIDIV-D": { "tax": "", "types": [], "detail": "", "who": "", "isin": "" }
                }
            }]
        }"#;
        let parsed_funds: FundsJsonPayload = serde_json::from_str(funds_json).unwrap();
        assert_eq!(parsed_funds.funds.len(), 1);
        assert_eq!(parsed_funds.funds[0].id, "M0000_2552");

        let factsheet_json = r#"{
            "updated": "2026-12-02T19:18+07:00",
            "funds": {
                "M0000_2552": {
                    "HIDIV-D": { "asof": "2026-10-30", "front": 1.0, "ter": 2.266, "rytd": 22.32, "r1y": 18.89, "risk": "6" }
                }
            }
        }"#;
        let parsed_fact: FactsheetJsonPayload = serde_json::from_str(factsheet_json).unwrap();
        let entry = &parsed_fact.funds["M0000_2552"]["HIDIV-D"];
        assert_eq!(entry.parsed_risk_level(), Some(6));
        assert_eq!(entry.ter, Some(2.266));

        let links_json = r#"{
            "updated": "2026-12-03T23:02+07:00",
            "links": {
                "M0000_2552": { "HIDIV-D": ["https://amc.pdf", "https://sec.pdf", "2026-10-30", "Monthly"] }
            }
        }"#;
        let parsed_links: FactsheetLinksJsonPayload = serde_json::from_str(links_json).unwrap();
        assert_eq!(
            parsed_links.links["M0000_2552"]["HIDIV-D"][0].as_deref(),
            Some("https://amc.pdf")
        );

        let div_json = r#"{
            "updated": "2026-12-04T15:51+07:00",
            "payouts": [["M0000_2552", "HIDIV-D", "2026-02-12", "2026-02-25", 0.22]],
            "policy": { "M0000_2552": { "HIDIV-D": "Y" } }
        }"#;
        let parsed_div: DividendsJsonPayload = serde_json::from_str(div_json).unwrap();
        assert_eq!(parsed_div.payouts.len(), 1);
        assert_eq!(parsed_div.payouts[0].4, 0.22);

        let daily_json = r#"{
            "date": "2026-11-26",
            "rows": [["M0000_2552", "HIDIV-D", 7.0058, 2572503955.21, 7.076, 7.0058]]
        }"#;
        let parsed_daily: DailyNavFilePayload = serde_json::from_str(daily_json).unwrap();
        assert_eq!(parsed_daily.date, "2026-11-26");
        assert_eq!(parsed_daily.rows[0].2, Some(7.0058));
    }
}
