use crate::db::{DbPool, repository::Repository};
use crate::sync::SyncService;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use std::env;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

pub struct DailyNavScheduler;

impl DailyNavScheduler {
    pub const JOB_NAME: &'static str = "DAILY_NAV_SYNC";
    pub const JOB_NAME_MORNING: &'static str = "DAILY_NAV_SYNC_MORNING";

    /// Helper function to calculate current ICT time (UTC+7)
    pub fn now_ict() -> DateTime<Utc> {
        Utc::now() + ChronoDuration::hours(7)
    }

    /// Check if target time matches given hour and minute
    pub fn is_trigger_time(now_ict: DateTime<Utc>, target_hour: u32, target_minute: u32) -> bool {
        let h: u32 = now_ict.format("%H").to_string().parse().unwrap_or(99);
        let m: u32 = now_ict.format("%M").to_string().parse().unwrap_or(99);
        h == target_hour && m == target_minute
    }

    /// Determine which scheduled sync slot matches `now_ict` (morning 10:15 ICT or evening 20:30 ICT).
    pub fn matching_sync_slot(
        now_ict: DateTime<Utc>,
        morning_hm: (u32, u32),
        evening_hm: (u32, u32),
    ) -> Option<(&'static str, u32, u32)> {
        if Self::is_trigger_time(now_ict, morning_hm.0, morning_hm.1) {
            Some((Self::JOB_NAME_MORNING, morning_hm.0, morning_hm.1))
        } else if Self::is_trigger_time(now_ict, evening_hm.0, evening_hm.1) {
            Some((Self::JOB_NAME, evening_hm.0, evening_hm.1))
        } else {
            None
        }
    }

    async fn run_sync_slot(
        pool: &DbPool,
        api_key: &str,
        job_name: &str,
        target_hour: u32,
        target_minute: u32,
        today_prefix: &str,
    ) {
        match Repository::has_successful_sync_today(pool, job_name, today_prefix).await {
            Ok(true) => {
                tracing::debug!(
                    "[Daily NAV Scheduler] Slot {} already executed successfully today ({}). Skipping.",
                    job_name,
                    today_prefix
                );
            }
            Ok(false) => {
                tracing::info!(
                    "[Daily NAV Scheduler] Triggering {} automated NAV & stock sync at {:02}:{:02} ICT...",
                    job_name,
                    target_hour,
                    target_minute
                );

                let log_id = match Repository::insert_scheduled_sync_log(pool, job_name).await {
                    Ok(id) => Some(id),
                    Err(e) => {
                        tracing::error!("[Daily NAV Scheduler] Failed to insert initial log: {e}");
                        None
                    }
                };

                let sync_result = SyncService::sync_held_funds(pool, api_key).await;
                let _ = SyncService::sync_stock_prices(pool).await;

                if let Some(id) = log_id {
                    match sync_result {
                        Ok(count) => {
                            let _ = Repository::complete_scheduled_sync_log(
                                pool,
                                id,
                                "SUCCESS",
                                count as i64,
                                None,
                            )
                            .await;
                            tracing::info!(
                                "[Daily NAV Scheduler] {} completed successfully. Updated {} funds.",
                                job_name,
                                count
                            );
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
                            tracing::error!("[Daily NAV Scheduler] {} failed: {err_msg}", job_name);

                            sentry::with_scope(
                                |scope| {
                                    scope.set_tag("service", "daily-nav-scheduler");
                                    scope.set_tag("slot", job_name);
                                    scope.set_extra(
                                        "target_time",
                                        format!("{:02}:{:02} ICT", target_hour, target_minute)
                                            .into(),
                                    );
                                },
                                || {
                                    sentry::capture_message(
                                        &format!("[Daily NAV Sync Failed] {}", err_msg),
                                        sentry::Level::Error,
                                    );
                                },
                            );
                        }
                    }
                }

                // Sleep 65 seconds so we don't trigger again in the same minute
                sleep(Duration::from_secs(65)).await;
            }
            Err(e) => {
                tracing::error!(
                    "[Daily NAV Scheduler] Error checking today's status for {}: {e}",
                    job_name
                );
            }
        }
    }

    /// Start the twice-daily background scheduler daemon (10:15 ICT morning + 20:30 ICT evening)
    pub fn start(pool: Arc<DbPool>, api_key: String) {
        tokio::spawn(async move {
            let enabled = env::var("DAILY_NAV_SYNC_ENABLED")
                .unwrap_or_else(|_| "true".into())
                .parse::<bool>()
                .unwrap_or(true);

            let morning_hour = env::var("DAILY_NAV_MORNING_HOUR")
                .unwrap_or_else(|_| "10".into())
                .parse::<u32>()
                .unwrap_or(10);

            let morning_minute = env::var("DAILY_NAV_MORNING_MINUTE")
                .unwrap_or_else(|_| "15".into())
                .parse::<u32>()
                .unwrap_or(15);

            let target_hour = env::var("DAILY_NAV_SYNC_HOUR")
                .unwrap_or_else(|_| "20".into())
                .parse::<u32>()
                .unwrap_or(20);

            let target_minute = env::var("DAILY_NAV_SYNC_MINUTE")
                .unwrap_or_else(|_| "30".into())
                .parse::<u32>()
                .unwrap_or(30);

            tracing::info!(
                "[Daily NAV Scheduler] Initialized (Enabled: {}, Morning ICT: {:02}:{:02}, Evening ICT: {:02}:{:02})",
                enabled,
                morning_hour,
                morning_minute,
                target_hour,
                target_minute
            );

            if !enabled {
                return;
            }

            loop {
                // Check every 30 seconds
                sleep(Duration::from_secs(30)).await;

                let ict = Self::now_ict();
                if let Some((slot_job, h, m)) = Self::matching_sync_slot(
                    ict,
                    (morning_hour, morning_minute),
                    (target_hour, target_minute),
                ) {
                    let today_prefix = ict.format("%Y-%m-%d").to_string();
                    Self::run_sync_slot(&pool, &api_key, slot_job, h, m, &today_prefix).await;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_is_trigger_time_matches() {
        // 2026-11-18 20:30:00 UTC
        let dt = Utc.with_ymd_and_hms(2026, 11, 18, 20, 30, 0).unwrap();
        assert!(DailyNavScheduler::is_trigger_time(dt, 20, 30));
        assert!(!DailyNavScheduler::is_trigger_time(dt, 20, 31));
        assert!(!DailyNavScheduler::is_trigger_time(dt, 19, 30));
    }

    #[test]
    fn test_matching_sync_slot_supports_morning_and_evening() {
        let morning = Utc.with_ymd_and_hms(2026, 12, 4, 10, 15, 0).unwrap();
        assert_eq!(
            DailyNavScheduler::matching_sync_slot(morning, (10, 15), (20, 30)),
            Some((DailyNavScheduler::JOB_NAME_MORNING, 10, 15))
        );

        let evening = Utc.with_ymd_and_hms(2026, 12, 4, 20, 30, 0).unwrap();
        assert_eq!(
            DailyNavScheduler::matching_sync_slot(evening, (10, 15), (20, 30)),
            Some((DailyNavScheduler::JOB_NAME, 20, 30))
        );

        let other = Utc.with_ymd_and_hms(2026, 12, 4, 14, 0, 0).unwrap();
        assert_eq!(
            DailyNavScheduler::matching_sync_slot(other, (10, 15), (20, 30)),
            None
        );
    }

    #[test]
    fn test_now_ict_calculation() {
        let utc = Utc::now();
        let ict = DailyNavScheduler::now_ict();
        let diff = (ict - utc).num_hours();
        assert_eq!(diff, 7, "ICT must be UTC+7");
    }
}
