#![allow(dead_code)]
use super::models::{AmcInfo, DailyNavInfo, FundProfile, SecPagedResponse};
use reqwest::header::{HeaderMap, HeaderValue};
use serde::de::DeserializeOwned;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::time::sleep;

static GLOBAL_SEC_THROTTLE: LazyLock<Arc<Mutex<Option<Instant>>>> =
    LazyLock::new(|| Arc::new(Mutex::new(None)));

/// Build query parameters for `/v2/fund/daily-info/nav` date-range requests.
pub fn build_nav_date_range_query<'a>(
    proj_id: Option<&'a str>,
    start_date: &'a str,
    end_date: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let mut query = Vec::with_capacity(3);
    if let Some(pid) = proj_id
        && !pid.trim().is_empty()
    {
        query.push(("proj_id", pid));
    }
    query.push(("start_nav_date", start_date));
    query.push(("end_nav_date", end_date));
    query
}

#[derive(Clone)]
pub struct SecClient {
    client: reqwest::Client,
    base_url: String,
    last_request_time: Arc<Mutex<Option<Instant>>>,
    min_interval: Duration,
}

impl SecClient {
    pub fn new(api_key: String) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(
            "Ocp-Apim-Subscription-Key",
            HeaderValue::from_str(api_key.trim()).expect("Invalid API key header"),
        );
        headers.insert("Content-Type", HeaderValue::from_static("application/json"));
        headers.insert("Cache-Control", HeaderValue::from_static("no-cache"));

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .user_agent("FundPortfolio/1.0 (Homelab Linux)")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(45))
            .pool_max_idle_per_host(5)
            .build()
            .expect("Failed to build HTTP client");

        Self {
            client,
            base_url: "https://api.sec.or.th".to_string(),
            last_request_time: Arc::clone(&GLOBAL_SEC_THROTTLE),
            // SEC Rule: Delay between requests must be >= 16 ms
            min_interval: Duration::from_millis(16),
        }
    }

    /// หน่วงเวลาเพื่อไม่ให้เกิน Rate Limit และรักษาช่วงเวลา >= 16ms ตามกฎ ก.ล.ต.
    async fn throttle(&mut self) {
        let mut lock = self.last_request_time.lock().await;
        if let Some(last) = *lock {
            let elapsed = last.elapsed();
            if elapsed < self.min_interval {
                sleep(self.min_interval - elapsed).await;
            }
        }
        *lock = Some(Instant::now());
    }

    /// เรียก GET request พร้อมระบบ Retry on 429
    pub async fn get_raw(
        &mut self,
        endpoint: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::Response, Box<dyn std::error::Error + Send + Sync>> {
        let mut retries = 0;
        let max_retries = 5;

        loop {
            self.throttle().await;

            let url = format!("{}{}", self.base_url, endpoint);
            let mut req = self.client.get(&url);
            if !query.is_empty() {
                req = req.query(query);
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    retries += 1;
                    if retries > max_retries {
                        return Err(e.into());
                    }
                    tracing::warn!(
                        "[SEC API Connect Error] Failed to send request to {} (attempt #{}/{}): {}. Retrying in 2s...",
                        endpoint,
                        retries,
                        max_retries,
                        e
                    );
                    sleep(Duration::from_secs(2)).await;
                    continue;
                }
            };

            // ตรวจสอบกรณี Rate Limit เกิน (HTTP Status 429)
            if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                retries += 1;
                if retries > max_retries {
                    return Err(format!(
                        "Exceeded max retries on 429 Too Many Requests for endpoint: {}",
                        endpoint
                    )
                    .into());
                }

                let wait_secs = resp
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(2_u64.pow(retries)); // Fallback เป็น exponential backoff 2, 4, 8s

                eprintln!(
                    "[SEC API 429] Rate limited. Waiting for {} seconds before retry #{}...",
                    wait_secs, retries
                );
                sleep(Duration::from_secs(wait_secs)).await;
                continue;
            }

            return Ok(resp);
        }
    }

    /// ดึงข้อมูลหน้าเดียว จัดการกรณีที่ SEC ตอบกลับเป็น Empty/null ได้อย่างปลอดภัย
    pub async fn get_paged_single<T: DeserializeOwned>(
        &mut self,
        endpoint: &str,
        query: &[(&str, &str)],
    ) -> Result<SecPagedResponse<T>, Box<dyn std::error::Error + Send + Sync>> {
        let resp = self.get_raw(endpoint, query).await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("SEC API Error {}: {}", status, body).into());
        }

        let body_text = resp.text().await.unwrap_or_default();
        let trimmed = body_text.trim();

        if trimmed.is_empty() || trimmed == "\"\"" || trimmed == "null" {
            return Ok(SecPagedResponse {
                message: Some("no data".to_string()),
                page_size: Some(0),
                next_cursor: None,
                items: Vec::new(),
            });
        }

        let data: SecPagedResponse<T> = serde_json::from_str(trimmed)?;
        Ok(data)
    }

    /// ดึงข้อมูลแบบ Pagination (Cursor-based) วนลูปอ่านทุกหน้าจนกว่า next_cursor จะหมด (พร้อม Loop Guards)
    pub async fn get_paged_all<T: DeserializeOwned>(
        &mut self,
        endpoint: &str,
        extra_query: &[(&str, &str)],
        page_size: u32,
    ) -> Result<Vec<T>, Box<dyn std::error::Error + Send + Sync>> {
        let mut all_items = Vec::new();
        let mut cursor: Option<String> = None;
        let page_size_str = page_size.min(100).to_string(); // SEC: สูงสุดไม่เกิน 100
        let mut page_count = 0;

        loop {
            page_count += 1;
            let mut query_params: Vec<(&str, &str)> = vec![("page_size", &page_size_str)];
            query_params.extend_from_slice(extra_query);

            if let Some(ref c) = cursor
                && !c.is_empty()
            {
                query_params.push(("next_cursor", c.as_str()));
            }

            let paged: SecPagedResponse<T> = self.get_paged_single(endpoint, &query_params).await?;
            if paged.items.is_empty() || page_count > 500 {
                break;
            }
            all_items.extend(paged.items);

            // ตรวจสอบ next_cursor ป้องกัน cursor ซ้ำเดิมหรือค่าว่าง
            match paged.next_cursor {
                Some(ref next)
                    if !next.trim().is_empty() && cursor.as_deref() != Some(next.trim()) =>
                {
                    cursor = Some(next.trim().to_string());
                }
                _ => break, // หมดทุกหน้าแล้ว หรือ cursor ซ้ำเดิม สิ้นสุดการวนลูป
            }
        }

        Ok(all_items)
    }

    /// ดึงรายชื่อ บลจ. ทั้งหมด (Asset Management Companies) จาก v2
    pub async fn get_amc_list(
        &mut self,
    ) -> Result<Vec<AmcInfo>, Box<dyn std::error::Error + Send + Sync>> {
        let resp = self
            .get_paged_single::<AmcInfo>("/v2/fund/general-info/amcs", &[])
            .await?;
        Ok(resp.items)
    }

    /// ดึงข้อมูลรายชื่อกองทุน (Fund Profiles) 1 หน้า (100 รายการ) หรือระบุ cursor
    pub async fn get_fund_profiles(
        &mut self,
        cursor: Option<&str>,
    ) -> Result<SecPagedResponse<FundProfile>, Box<dyn std::error::Error + Send + Sync>> {
        let mut query = vec![("page_size", "100")];
        if let Some(c) = cursor {
            query.push(("next_cursor", c));
        }
        self.get_paged_single::<FundProfile>("/v2/fund/general-info/profiles", &query)
            .await
    }

    /// ดึงข้อมูลประวัติ NAV รายวันสำหรับกองทุนที่ระบุ (proj_id) โดยอ่านทุกหน้าจนถึงราคาล่าสุด
    pub async fn get_fund_nav_history(
        &mut self,
        proj_id: &str,
    ) -> Result<Vec<DailyNavInfo>, Box<dyn std::error::Error + Send + Sync>> {
        let query = [("proj_id", proj_id)];
        self.get_paged_all::<DailyNavInfo>("/v2/fund/daily-info/nav", &query, 100)
            .await
    }

    /// Fetch daily NAV records within `[start_date, end_date]` (YYYY-MM-DD),
    /// optionally scoped to a single `proj_id`, or market-wide when `None`.
    pub async fn get_nav_by_date_range(
        &mut self,
        proj_id: Option<&str>,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<DailyNavInfo>, Box<dyn std::error::Error + Send + Sync>> {
        let query = build_nav_date_range_query(proj_id, start_date, end_date);
        self.get_paged_all::<DailyNavInfo>("/v2/fund/daily-info/nav", &query, 100)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::build_nav_date_range_query;

    #[test]
    fn test_build_nav_date_range_query_with_and_without_proj_id() {
        let with_proj = build_nav_date_range_query(Some("M0001_2558"), "2026-11-13", "2026-12-04");
        assert_eq!(
            with_proj,
            vec![
                ("proj_id", "M0001_2558"),
                ("start_nav_date", "2026-11-13"),
                ("end_nav_date", "2026-12-04"),
            ]
        );

        let market_wide = build_nav_date_range_query(None, "2026-12-01", "2026-12-04");
        assert_eq!(
            market_wide,
            vec![
                ("start_nav_date", "2026-12-01"),
                ("end_nav_date", "2026-12-04"),
            ]
        );
    }
}
