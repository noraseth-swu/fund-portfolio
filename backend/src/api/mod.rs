pub mod auth;
pub mod handlers;
pub mod payroll_tax;
pub mod statement_reconcile;

use crate::db::DbPool;
use axum::{
    Router,
    http::{HeaderName, HeaderValue, Method, header},
    routing::{delete, get, patch, post, put},
};
use std::path::Path;
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

pub struct AppState {
    pub pool: DbPool,
    pub api_key: String,
    pub gemini_api_key: String,
    pub email_sync_pids: Arc<tokio::sync::Mutex<std::collections::HashMap<String, u32>>>,
}

pub fn create_router(state: Arc<AppState>) -> Router {
    let allowed_origins_raw = std::env::var("ALLOWED_ORIGINS").unwrap_or_default();
    let parsed_origins: Vec<HeaderValue> = allowed_origins_raw
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .filter_map(|s| HeaderValue::from_str(s).ok())
        .collect();

    let cors_origin = if !parsed_origins.is_empty() {
        AllowOrigin::list(parsed_origins)
    } else if auth::allow_insecure_dev_auth() {
        AllowOrigin::any()
    } else {
        // Strict default: only allow explicit localhost origins if ALLOWED_ORIGINS is unset
        AllowOrigin::list([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://localhost:8080"),
        ])
    };

    let cors = CorsLayer::new()
        .allow_origin(cors_origin)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            HeaderName::from_static("x-user-id"),
        ]);

    let mut router = Router::new()
        // Health check & shared metadata
        .route("/api/health", get(handlers::health_check))
        .route(
            "/api/health/migrations",
            get(handlers::migration_health_check),
        )
        .route(
            "/api/transaction-types",
            get(handlers::get_transaction_types),
        )
        .route("/api/debug/sentry-test", get(handlers::sentry_test_trigger))
        .route("/api/cron/status", get(handlers::get_cron_status))
        .route(
            "/api/nav/backfill/status",
            get(handlers::get_nav_backfill_status),
        )
        .route(
            "/api/nav/backfill/start",
            post(handlers::start_nav_backfill),
        )
        .route(
            "/api/nav/backfill/pause",
            post(handlers::pause_nav_backfill),
        )
        .route("/api/brokers", get(handlers::get_brokers))
        // Portfolio summary
        .route("/api/portfolio", get(handlers::get_portfolio))
        // Transactions CRUD
        .route(
            "/api/transactions",
            get(handlers::get_transactions).post(handlers::create_transaction),
        )
        .route(
            "/api/transactions/batch",
            post(handlers::create_transactions_batch),
        )
        .route(
            "/api/transactions/bulk-delete",
            post(handlers::bulk_delete_transactions),
        )
        .route(
            "/api/transactions/{id}",
            delete(handlers::delete_transaction).put(handlers::update_transaction),
        )
        // Staged Import & Pending Transactions
        .route("/api/nav/by-date", get(handlers::get_nav_by_date))
        .route(
            "/api/nav/month-dates",
            get(handlers::get_nav_dates_for_month),
        )
        .route(
            "/api/transactions/pending",
            get(handlers::get_pending_transactions).post(handlers::create_pending_transaction),
        )
        .route(
            "/api/transactions/pending/batch",
            post(handlers::create_pending_transactions_batch),
        )
        .route(
            "/api/transactions/pending/commit",
            post(handlers::commit_pending_transactions),
        )
        .route(
            "/api/transactions/pending/batch-delete",
            post(handlers::batch_delete_pending),
        )
        .route(
            "/api/transactions/pending/{id}",
            patch(handlers::update_pending_transaction)
                .delete(handlers::delete_pending_transaction),
        )
        // Statement AI Parser (PDF / Text via Gemini) & Deterministic Reconcile
        .route("/api/parse/statement", post(handlers::parse_statement))
        .route(
            "/api/transactions/reconcile-statement",
            post(statement_reconcile::reconcile_statement),
        )
        // Funds search & sync
        .route("/api/funds/search", get(handlers::search_funds))
        .route("/api/funds/sync", post(handlers::trigger_sync))
        // Market Explorer & Intelligence (Slice 37.3)
        .route("/api/market/funds", get(handlers::get_market_funds))
        .route("/api/market/coverage", get(handlers::get_market_coverage))
        .route(
            "/api/market/funds/{proj_id}",
            get(handlers::get_market_fund_detail),
        )
        .route("/api/market/sync", post(handlers::trigger_market_sync))
        .route(
            "/api/market/backfill",
            post(handlers::start_market_backfill),
        )
        .route(
            "/api/market/backfill/status",
            get(handlers::get_market_backfill_status),
        )
        // Payroll Slip Scanner & Thai PIT Tax Planner
        .route("/api/payroll/parse", post(payroll_tax::parse_payroll_slip))
        .route(
            "/api/payroll/records",
            get(payroll_tax::get_payroll_records).post(payroll_tax::upsert_payroll_record),
        )
        .route(
            "/api/payroll/records/{id}",
            put(payroll_tax::update_payroll_record).delete(payroll_tax::delete_payroll_record),
        )
        .route("/api/tax/summary", get(payroll_tax::get_tax_summary))
        .route(
            "/api/tax/profile/{year}",
            put(payroll_tax::update_tax_profile),
        )
        // User Settings & Profile
        .route(
            "/api/settings/profile",
            get(handlers::get_user_settings).post(handlers::update_user_settings),
        )
        // Gmail Harvester Actions
        .route(
            "/api/email/test-connection",
            post(handlers::test_email_connection),
        )
        .route("/api/email/sync", post(handlers::sync_email_statements))
        .route("/api/email/sync/start", post(handlers::start_email_sync))
        .route(
            "/api/email/sync/status",
            get(handlers::get_email_sync_status),
        )
        .route("/api/email/sync/cancel", post(handlers::cancel_email_sync))
        .route(
            "/api/email/sync/cache/stats",
            get(handlers::get_sync_cache_stats),
        )
        .route(
            "/api/email/sync/cache/reset",
            post(handlers::reset_sync_cache),
        )
        .route(
            "/api/email/sync/cache/list",
            get(handlers::list_cached_emails),
        )
        .route(
            "/api/email/sync/cache/{message_id}",
            delete(handlers::delete_cached_email),
        )
        .route(
            "/api/email/sync/brokers",
            get(handlers::get_email_brokers).put(handlers::update_email_brokers),
        )
        .route(
            "/api/email/sync/brokers/reset",
            post(handlers::reset_email_brokers),
        )
        .layer(TraceLayer::new_for_http())
        .layer(axum::extract::DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(cors)
        .with_state(state);

    // รองรับการเสิร์ฟหน้าเว็บ Frontend (SPA) โดยตรงจาก Binary ตัวเดียวสำหรับ Homelab
    let dist_path = if Path::new("dist").exists() {
        Some("dist")
    } else if Path::new("../frontend/dist").exists() {
        Some("../frontend/dist")
    } else {
        None
    };

    if let Some(path) = dist_path {
        let serve_dir =
            ServeDir::new(path).fallback(ServeFile::new(format!("{}/index.html", path)));
        router = router.fallback_service(serve_dir);
    }

    router
}
