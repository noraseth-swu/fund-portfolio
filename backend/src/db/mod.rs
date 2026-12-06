pub mod repository;
pub mod schema;

use crate::domain::models::{Transaction, TransactionType};
use rust_decimal::Decimal;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Pool, Row, Sqlite};
use std::str::FromStr;

pub type DbPool = Pool<Sqlite>;

/// ตรวจสอบรายการ one-time migration ที่ยังไม่ถูกบันทึกใน schema_migrations เพื่อรายงานผ่าน /api/health และ /api/health/migrations
pub async fn pending_startup_migrations(pool: &DbPool) -> Result<Vec<&'static str>, String> {
    const REQUIRED: [&str; 2] = [
        "processed_cache_default_user_backfill_v1",
        "sell_net_proceeds_v1",
    ];
    let mut missing = Vec::new();
    for name in REQUIRED {
        let applied: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM schema_migrations WHERE name = ?1")
                .bind(name)
                .fetch_optional(pool)
                .await
                .map_err(|e| format!("Failed checking migration '{}': {}", name, e))?;
        if applied.is_none() {
            missing.push(name);
        }
    }
    Ok(missing)
}

pub async fn init_db(
    database_url: &str,
) -> Result<DbPool, Box<dyn std::error::Error + Send + Sync>> {
    // กำหนด Options: สร้างไฟล์ถ้ายังไม่มี, เปิดโหมด WAL และ Normal Sync สำหรับความเร็วระดับ Sub-millisecond
    let connection_options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(std::time::Duration::from_secs(30))
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(10)
        .connect_with(connection_options)
        .await?;

    // รัน Migration สร้างตารางอัตโนมัติ
    create_tables(&pool).await?;
    seed_default_brokers(&pool).await?;
    seed_default_email_broker_configs(&pool).await?;
    seed_nav_backfill_progress(&pool).await?;

    Ok(pool)
}

async fn seed_default_brokers(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let defaults = vec![
        (
            "KBANK",
            "ธนาคารกสิกรไทย (K PLUS / K-MyFunds)",
            "Kasikornbank",
            "RETAIL",
        ),
        (
            "SCB",
            "ธนาคารไทยพาณิชย์ (SCB EASY)",
            "Siam Commercial Bank",
            "RETAIL",
        ),
        (
            "INNOVESTX",
            "บล. อินโนเวสท์ เอกซ์ (InnovestX)",
            "InnovestX Securities",
            "RETAIL",
        ),
        (
            "TTB",
            "ธนาคารทหารไทยธนชาต (ttb touch / smart port)",
            "TMBThanachart Bank",
            "RETAIL",
        ),
        (
            "DIME",
            "บล. เคเคพี ไดม์ (Dime!)",
            "KKP Dime Securities",
            "RETAIL",
        ),
        ("FINNOMENA", "ฟินโนมีนา (Finnomena)", "Finnomena", "RETAIL"),
        (
            "STREAMING",
            "Streaming for Fund",
            "Settrade Streaming for Fund",
            "RETAIL",
        ),
        (
            "BAY",
            "ธนาคารกรุงศรีอยุธยา (KMA / Krungsri)",
            "Bank of Ayudhya",
            "RETAIL",
        ),
        (
            "BBL",
            "ธนาคารกรุงเทพ (Bangkok Bank Mobile)",
            "Bangkok Bank",
            "RETAIL",
        ),
        (
            "KTB",
            "ธนาคารกรุงไทย (Krungthai NEXT)",
            "Krungthai Bank",
            "RETAIL",
        ),
        (
            "KKP",
            "ธนาคารเกียรตินาคินภัทร / บล.เกียรตินาคินภัทร",
            "Kiatnakin Phatra",
            "RETAIL",
        ),
        ("PI", "บล. พาย (Pi Financial)", "Pi Securities", "RETAIL"),
        (
            "YUANTA",
            "บล. หยวนต้า (ประเทศไทย)",
            "Yuanta Securities",
            "RETAIL",
        ),
        (
            "PHILLIP",
            "บล. ฟิลลิป (ประเทศไทย)",
            "Phillip Securities",
            "RETAIL",
        ),
        (
            "MAYBANK",
            "บล. เมย์แบงก์ (ประเทศไทย)",
            "Maybank Securities",
            "RETAIL",
        ),
    ];

    for (code, name_th, name_en, cat) in defaults {
        sqlx::query("INSERT OR IGNORE INTO brokers (code, name_th, name_en, category) VALUES (?1, ?2, ?3, ?4)")
            .bind(code)
            .bind(name_th)
            .bind(name_en)
            .bind(cat)
            .execute(pool)
            .await?;
    }

    Ok(())
}

pub(crate) async fn create_tables(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    sqlx::query(
        r#"
        -- 1. ตารางเก็บข้อมูลกองทุน
        CREATE TABLE IF NOT EXISTS funds (
            proj_id TEXT PRIMARY KEY,
            unique_id TEXT,
            proj_abbr_name TEXT,
            proj_name_th TEXT,
            proj_name_en TEXT,
            fund_status TEXT,
            fund_class_name TEXT,
            policy_desc TEXT,
            last_nav TEXT,
            last_nav_date TEXT,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 2. ตารางประวัติราคา NAV รายวัน (รองรับ Multi-class ตามกฎแม่บท SEC Master Rule)
        CREATE TABLE IF NOT EXISTS fund_nav_history (
            proj_id TEXT NOT NULL,
            nav_date TEXT NOT NULL,
            fund_class_name TEXT NOT NULL DEFAULT '',
            nav TEXT NOT NULL,
            buy_price TEXT,
            sell_price TEXT,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (proj_id, nav_date, fund_class_name)
        );

        -- 3. ตารางบันทึกธุรกรรมการซื้อขายพอร์ตของผู้ใช้ (รองรับ Multi-user และ Idempotent Deduplication)
        CREATE TABLE IF NOT EXISTS transactions (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL DEFAULT 'default_user',
            idempotency_key TEXT,
            proj_id TEXT NOT NULL,
            fund_abbr TEXT,
            platform TEXT NOT NULL,           -- 'KBANK', 'TTB', 'DIME', 'SCB', 'OTHER'
            trans_type TEXT NOT NULL,         -- 'BUY', 'SELL', 'DIVIDEND'
            trans_date TEXT NOT NULL,         -- YYYY-MM-DD
            units TEXT NOT NULL,              -- Decimal
            unit_price TEXT NOT NULL,         -- Decimal
            total_amount TEXT NOT NULL,       -- Decimal
            fee TEXT NOT NULL DEFAULT '0.00', -- Decimal
            note TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 4. ตาราง Master Data โบรกเกอร์ / ตัวแทนขาย / บลจ. จาก SEC
        CREATE TABLE IF NOT EXISTS brokers (
            code TEXT PRIMARY KEY,
            name_th TEXT NOT NULL,
            name_en TEXT NOT NULL,
            category TEXT NOT NULL -- 'RETAIL', 'AMC'
        );

        -- Index เพื่อความเร็วในการค้นหาและคำนวณ
        CREATE INDEX IF NOT EXISTS idx_funds_abbr ON funds(proj_abbr_name);
        CREATE INDEX IF NOT EXISTS idx_trans_proj ON transactions(proj_id);
        CREATE INDEX IF NOT EXISTS idx_trans_platform ON transactions(platform);
        CREATE INDEX IF NOT EXISTS idx_trans_date ON transactions(trans_date);
        CREATE INDEX IF NOT EXISTS idx_nav_proj_date ON fund_nav_history(proj_id, nav_date);
        CREATE INDEX IF NOT EXISTS idx_nav_proj_date_class ON fund_nav_history(proj_id, nav_date, fund_class_name);
        CREATE INDEX IF NOT EXISTS idx_nav_proj_class_date ON fund_nav_history(proj_id, fund_class_name, nav_date);

        -- 16. ตาราง Market Intelligence: ข้อมูลเชิงลึกและผลตอบแทนของกองทุนรวม (Slice 37.2)
        CREATE TABLE IF NOT EXISTS fund_metadata (
            proj_id              TEXT NOT NULL,
            fund_class_name      TEXT NOT NULL DEFAULT '',
            proj_abbr_name       TEXT,
            amc_short            TEXT,
            amc_name_th          TEXT,
            category             TEXT,
            theme                TEXT,
            region               TEXT,
            master_fund_name     TEXT,
            master_fund_group_id TEXT,
            master_country       TEXT,
            fx_policy            TEXT,
            effective_fx_hedge   TEXT,
            tax_type             TEXT,
            style                TEXT,
            policy_text          TEXT,
            inception_date       TEXT,
            risk_level           INTEGER,
            dividend_policy      TEXT,
            front_end_fee        REAL,
            back_end_fee         REAL,
            mgmt_fee             REAL,
            total_expense_ratio  REAL,
            sd_1y                REAL,
            return_1d            REAL,
            return_1w            REAL,
            return_1m            REAL,
            return_3m            REAL,
            return_6m            REAL,
            return_ytd           REAL,
            return_1y            REAL,
            return_3y            REAL,
            return_5y            REAL,
            benchmark_ytd        REAL,
            benchmark_1y         REAL,
            net_asset            REAL,
            latest_nav           TEXT,
            latest_nav_date      TEXT,
            factsheet_url        TEXT,
            sec_url              TEXT,
            factsheet_as_of      TEXT,
            updated_at           DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (proj_id, fund_class_name)
        );
        CREATE INDEX IF NOT EXISTS idx_fund_metadata_cat ON fund_metadata(category);
        CREATE INDEX IF NOT EXISTS idx_fund_metadata_amc ON fund_metadata(amc_short);
        CREATE INDEX IF NOT EXISTS idx_fund_metadata_master_group ON fund_metadata(master_fund_group_id);
        CREATE INDEX IF NOT EXISTS idx_fund_metadata_theme ON fund_metadata(theme);
        CREATE INDEX IF NOT EXISTS idx_fund_metadata_region ON fund_metadata(region);

        -- 17. ตารางประวัติการจ่ายเงินปันผลรายกองทุน/คลาส (Slice 37.2)
        CREATE TABLE IF NOT EXISTS fund_dividends (
            proj_id           TEXT NOT NULL,
            fund_class_name   TEXT NOT NULL DEFAULT '',
            book_close_date   TEXT NOT NULL,
            payment_date      TEXT,
            dividend_per_unit REAL NOT NULL,
            created_at        DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (proj_id, fund_class_name, book_close_date)
        );
        CREATE INDEX IF NOT EXISTS idx_fund_dividends_proj ON fund_dividends(proj_id, fund_class_name);
        "#,
    )
    .execute(pool)
    .await?;

    // Idempotent migrations for optional fund_metadata columns
    let _ = sqlx::query("ALTER TABLE fund_metadata ADD COLUMN tax_type TEXT")
        .execute(pool)
        .await;
    let _ = sqlx::query("ALTER TABLE fund_metadata ADD COLUMN latest_nav TEXT")
        .execute(pool)
        .await;
    let _ = sqlx::query("ALTER TABLE fund_metadata ADD COLUMN latest_nav_date TEXT")
        .execute(pool)
        .await;

    // Migration: เพิ่มคอลัมน์ user_id ถ้ายังไม่มีในฐานข้อมูลเดิม
    let _ = sqlx::query(
        "ALTER TABLE transactions ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_user'",
    )
    .execute(pool)
    .await;

    // Migration: เพิ่มคอลัมน์ idempotency_key ถ้ายังไม่มีในฐานข้อมูลเดิม
    let _ = sqlx::query("ALTER TABLE transactions ADD COLUMN idempotency_key TEXT")
        .execute(pool)
        .await;

    // สร้าง Index บน user_id หลังจากมั่นใจว่ามีคอลัมน์แล้ว
    let _ = sqlx::query("CREATE INDEX IF NOT EXISTS idx_trans_user ON transactions(user_id)")
        .execute(pool)
        .await;

    // สร้าง Unique Index บน user_id และ idempotency_key ป้องกันรายการซ้ำ
    let _ = sqlx::query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_trans_idempotency ON transactions(user_id, idempotency_key)",
    )
    .execute(pool)
    .await;

    // 5. ตาราง User Settings สำหรับ Gmail Auto-Sync และการสร้างรหัสผ่านถอดรหัส Statement PDF แต่ละธนาคาร
    let _ = sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS user_settings (
            user_id TEXT PRIMARY KEY,
            gmail_account TEXT,
            gmail_app_password TEXT,
            dob_day TEXT,
            dob_month TEXT,
            dob_year_ce TEXT,
            dob_year_be TEXT,
            national_id_last5 TEXT,
            custom_pdf_passwords TEXT,
            auto_sync_enabled INTEGER DEFAULT 0,
            last_sync_at TEXT,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 6. ตารางบันทึกประวัติอีเมลที่เคยประมวลผลแล้ว (Checkpoint & Resume) ป้องกันการสแกนซ้ำและประหยัด Token 100%
        CREATE TABLE IF NOT EXISTS processed_emails (
            user_id TEXT NOT NULL DEFAULT 'default_user',
            message_id TEXT NOT NULL,
            broker TEXT,
            subject TEXT,
            email_date TEXT,
            tx_count INTEGER DEFAULT 0,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (user_id, message_id)
        );

        -- 7. ตารางบันทึกไฟล์แนบ PDF ที่เคยถอดรหัสแล้ว (Content Hash)
        CREATE TABLE IF NOT EXISTS processed_attachments (
            user_id TEXT NOT NULL DEFAULT 'default_user',
            file_hash TEXT NOT NULL,
            filename TEXT,
            tx_count INTEGER DEFAULT 0,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (user_id, file_hash)
        );

        -- 7b. ตารางติดตาม Migration แบบครั้งเดียว (Idempotent Data Migrations)
        CREATE TABLE IF NOT EXISTS schema_migrations (
            name TEXT PRIMARY KEY,
            applied_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 8. ตารางบันทึกสถานะการถือครองกองทุนสำรองเลี้ยงชีพ (PVD Latest Position Snapshot)
        CREATE TABLE IF NOT EXISTS pvd_positions (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL DEFAULT 'default_user',
            policy_code TEXT NOT NULL,
            policy_name TEXT NOT NULL,
            as_of_date TEXT NOT NULL,
            units TEXT NOT NULL,
            nav TEXT NOT NULL,
            cost TEXT NOT NULL,
            market_value TEXT NOT NULL,
            unrealized_pl TEXT NOT NULL,
            unrealized_pl_pct TEXT NOT NULL,
            statement_file TEXT,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(user_id, policy_code)
        );

        -- 9. ตารางบันทึกประวัติธุรกรรมหุ้นต่างประเทศ (Offshore Stocks e.g. Dime US Stocks) แยกเฉพาะ
        CREATE TABLE IF NOT EXISTS stock_transactions (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL DEFAULT 'default_user',
            idempotency_key TEXT,
            ticker TEXT NOT NULL,
            company_name TEXT,
            platform TEXT NOT NULL,
            trans_type TEXT NOT NULL,
            trans_date TEXT NOT NULL,
            shares TEXT NOT NULL,
            price_usd TEXT NOT NULL,
            total_thb TEXT NOT NULL,
            exchange_rate TEXT,
            fee_thb TEXT DEFAULT '0.00',
            note TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(user_id, idempotency_key)
        );

        -- 10. ตาราง Staging: รายการที่รอ user ตรวจสอบก่อน Commit จริง
        CREATE TABLE IF NOT EXISTS pending_transactions (
            id               TEXT PRIMARY KEY,
            user_id          TEXT NOT NULL DEFAULT 'default_user',
            sync_batch_id    TEXT NOT NULL,
            source_file      TEXT,
            source_email     TEXT,
            platform         TEXT NOT NULL,
            raw_fund_name    TEXT NOT NULL,
            proj_id          TEXT,
            fund_abbr        TEXT,
            fund_name_th     TEXT,
            fund_name_en     TEXT,
            match_confidence TEXT NOT NULL DEFAULT 'NONE',
            trans_type       TEXT NOT NULL,
            trans_date       TEXT NOT NULL,
            units            TEXT NOT NULL,
            unit_price       TEXT NOT NULL,
            nav_source       TEXT NOT NULL DEFAULT 'PDF',
            total_amount     TEXT NOT NULL,
            fee              TEXT NOT NULL DEFAULT '0.00',
            note             TEXT,
            status           TEXT NOT NULL DEFAULT 'PENDING',
            created_at       DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at       DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE INDEX IF NOT EXISTS idx_pending_user_status ON pending_transactions(user_id, status);
        CREATE INDEX IF NOT EXISTS idx_pending_batch ON pending_transactions(sync_batch_id);

        CREATE TABLE IF NOT EXISTS fund_aliases (
            alias TEXT PRIMARY KEY,
            proj_id TEXT NOT NULL,
            canonical_abbr TEXT NOT NULL,
            display_name TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_fund_aliases_canonical ON fund_aliases(canonical_abbr);
        CREATE INDEX IF NOT EXISTS idx_fund_aliases_proj_id ON fund_aliases(proj_id);

        -- 11. ตาราง Master Broker Config สำหรับ Email Harvester
        CREATE TABLE IF NOT EXISTS email_broker_configs (
            broker_key TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            enabled BOOLEAN NOT NULL DEFAULT 1,
            sender_emails TEXT NOT NULL,
            subject_includes TEXT NOT NULL,
            subject_excludes TEXT NOT NULL,
            extraction_type TEXT NOT NULL,
            password_patterns TEXT NOT NULL,
            ai_prompt_variant TEXT NOT NULL DEFAULT 'DEFAULT',
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 12. ตารางประวัติการทำงานของ Background Scheduler Daemon (Slice 33)
        CREATE TABLE IF NOT EXISTS scheduled_sync_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            job_name TEXT NOT NULL,
            triggered_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            completed_at DATETIME,
            status TEXT NOT NULL,
            updated_funds_count INTEGER DEFAULT 0,
            error_summary TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_sched_sync_job_status ON scheduled_sync_logs(job_name, status);
        CREATE INDEX IF NOT EXISTS idx_sched_sync_triggered ON scheduled_sync_logs(triggered_at);

        -- 14. ตารางบันทึกราคาหุ้นต่างประเทศและอัตราแลกเปลี่ยนล่าสุด (US Stocks & FX Quotes)
        CREATE TABLE IF NOT EXISTS stock_prices (
            ticker TEXT PRIMARY KEY,
            price TEXT NOT NULL,
            currency TEXT NOT NULL,
            quote_date TEXT NOT NULL,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 15. ตาราง Checkpoint ติดตามสถานะการทยอยดึงประวัติราคา NAV (Slice 30)
        CREATE TABLE IF NOT EXISTS nav_backfill_progress (
            proj_id TEXT PRIMARY KEY,
            proj_abbr_name TEXT,
            priority INTEGER NOT NULL DEFAULT 2, -- 1: Portfolio fund, 2: Registered general fund
            status TEXT NOT NULL DEFAULT 'PENDING', -- 'PENDING', 'IN_PROGRESS', 'COMPLETED', 'FAILED'
            records_count INTEGER DEFAULT 0,
            min_nav_date TEXT,
            max_nav_date TEXT,
            last_attempt_at DATETIME,
            error_log TEXT,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_nav_backfill_priority_status ON nav_backfill_progress(priority, status);

        -- 16. ตารางเก็บประวัติสลิปเงินเดือนรายเดือน (General Company-Agnostic Monthly Payroll Ledger)
        CREATE TABLE IF NOT EXISTS payroll_records (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            tax_year INTEGER NOT NULL,
            pay_month TEXT NOT NULL,
            employer_name TEXT,
            gross_salary REAL NOT NULL DEFAULT 0,
            bonus REAL NOT NULL DEFAULT 0,
            other_income REAL NOT NULL DEFAULT 0,
            tax_withheld REAL NOT NULL DEFAULT 0,
            social_security REAL NOT NULL DEFAULT 0,
            pvd_employee REAL NOT NULL DEFAULT 0,
            pvd_employer REAL NOT NULL DEFAULT 0,
            other_deductions REAL NOT NULL DEFAULT 0,
            net_pay REAL NOT NULL DEFAULT 0,
            line_items_json TEXT,
            source_type TEXT NOT NULL DEFAULT 'MANUAL',
            note TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(user_id, pay_month)
        );
        CREATE INDEX IF NOT EXISTS idx_payroll_records_user_year ON payroll_records(user_id, tax_year, pay_month);

        -- 17. ตารางเก็บค่าลดหย่อนส่วนตัวและข้อมูลประกอบ ภ.ง.ด.90/91 รายปีภาษี
        CREATE TABLE IF NOT EXISTS tax_profiles (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            tax_year INTEGER NOT NULL,
            income_40_2 REAL NOT NULL DEFAULT 0,
            tax_withheld_40_2 REAL NOT NULL DEFAULT 0,
            personal_allowance REAL NOT NULL DEFAULT 60000,
            spouse_allowance REAL NOT NULL DEFAULT 0,
            child_allowance REAL NOT NULL DEFAULT 0,
            parent_allowance REAL NOT NULL DEFAULT 0,
            disabled_allowance REAL NOT NULL DEFAULT 0,
            parent_health_insurance REAL NOT NULL DEFAULT 0,
            life_insurance REAL NOT NULL DEFAULT 0,
            health_insurance REAL NOT NULL DEFAULT 0,
            pension_insurance REAL NOT NULL DEFAULT 0,
            home_loan_interest REAL NOT NULL DEFAULT 0,
            political_party_donation REAL NOT NULL DEFAULT 0,
            easy_e_receipt REAL NOT NULL DEFAULT 0,
            domestic_travel_allowance REAL NOT NULL DEFAULT 0,
            donation_general REAL NOT NULL DEFAULT 0,
            donation_education_2x REAL NOT NULL DEFAULT 0,
            other_deduction REAL NOT NULL DEFAULT 0,
            nsf_contribution REAL NOT NULL DEFAULT 0,
            pregnancy_childbirth REAL NOT NULL DEFAULT 0,
            social_enterprise REAL NOT NULL DEFAULT 0,
            thai_esgx REAL NOT NULL DEFAULT 0,
            home_construction REAL NOT NULL DEFAULT 0,
            art_purchase REAL NOT NULL DEFAULT 0,
            annualize_projection INTEGER NOT NULL DEFAULT 0,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(user_id, tax_year)
        );
        "#,
    )
    .execute(pool)
    .await;

    // Migration: เพิ่มคอลัมน์ nav_source ถ้ายังไม่มี
    let _ = sqlx::query(
        "ALTER TABLE pending_transactions ADD COLUMN nav_source TEXT NOT NULL DEFAULT 'PDF'",
    )
    .execute(pool)
    .await;

    // Migration: เพิ่มคอลัมน์ลดหย่อน ภ.ง.ด.90 เพิ่มเติมใน tax_profiles (idempotent)
    for sql in [
        "ALTER TABLE tax_profiles ADD COLUMN nsf_contribution REAL NOT NULL DEFAULT 0",
        "ALTER TABLE tax_profiles ADD COLUMN pregnancy_childbirth REAL NOT NULL DEFAULT 0",
        "ALTER TABLE tax_profiles ADD COLUMN social_enterprise REAL NOT NULL DEFAULT 0",
        "ALTER TABLE tax_profiles ADD COLUMN thai_esgx REAL NOT NULL DEFAULT 0",
        "ALTER TABLE tax_profiles ADD COLUMN home_construction REAL NOT NULL DEFAULT 0",
        "ALTER TABLE tax_profiles ADD COLUMN art_purchase REAL NOT NULL DEFAULT 0",
    ] {
        let _ = sqlx::query(sql).execute(pool).await;
    }

    if let Err(err) = migrate_processed_cache_composite_pk(pool).await {
        let msg = format!(
            "Data migration processed_cache_composite_pk failed (continuing startup): {}",
            err
        );
        tracing::error!("{}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
    }
    if let Err(err) = migrate_sell_net_proceeds_v1(pool).await {
        let msg = format!(
            "Data migration sell_net_proceeds_v1 failed (continuing startup): {}",
            err
        );
        tracing::error!("{}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
    }

    // Migration: แก้ไขการ map ชื่อย่อกองทุน TTB จาก ES-GF -> ES-GF-A และ TSF -> TSF-A
    let _ = sqlx::query(
        r#"
        UPDATE transactions SET fund_abbr = 'ES-GF-A' WHERE proj_id = 'M0621_2553' AND (fund_abbr = 'ES-GF' OR fund_abbr IS NULL);
        UPDATE transactions SET fund_abbr = 'TSF-A' WHERE proj_id = 'M0011_2547' AND (fund_abbr = 'TSF' OR fund_abbr IS NULL);
        UPDATE pending_transactions SET fund_abbr = 'ES-GF-A' WHERE fund_abbr = 'ES-GF';
        UPDATE pending_transactions SET fund_abbr = 'TSF-A' WHERE fund_abbr = 'TSF';
        UPDATE fund_aliases SET canonical_abbr = 'ES-GF-A' WHERE proj_id = 'M0621_2553' AND (alias = 'ES-GF' OR canonical_abbr = 'ES-GF');
        UPDATE fund_aliases SET canonical_abbr = 'TSF-A' WHERE proj_id = 'M0011_2547' AND (alias = 'TSF' OR canonical_abbr = 'TSF');
        INSERT OR REPLACE INTO fund_aliases (alias, proj_id, canonical_abbr, display_name)
        VALUES 
            ('ES-GF', 'M0621_2553', 'ES-GF-A', 'ES-GF-A (ES-GF)'),
            ('T-ES-GF', 'M0621_2553', 'ES-GF-A', 'ES-GF-A (T-ES-GF)'),
            ('TSF', 'M0011_2547', 'TSF-A', 'TSF-A (TSF)'),
            ('TSF-A', 'M0011_2547', 'TSF-A', 'TSF-A (TSF-A)'),
            ('TISCOSTRAT', 'M0011_2547', 'TSF-A', 'TSF-A (TISCOSTRAT)'),
            ('TISCOSTRAT-A', 'M0011_2547', 'TSF-A', 'TSF-A (TISCOSTRAT-A)');
        "#
    )
    .execute(pool)
    .await;

    Ok(())
}

struct CacheTableMigrationSpec {
    pragma_sql: &'static str,
    create_new_sql: &'static str,
    drop_tmp_sql: &'static str,
    copy_with_user_sql: &'static str,
    copy_default_user_sql: &'static str,
    drop_old_sql: &'static str,
    rename_sql: &'static str,
}

/// ตรวจสอบว่า cache table (processed_emails / processed_attachments) มี user_id และ composite PK แล้วหรือยัง
async fn inspect_cache_table_schema(
    pool: &DbPool,
    pragma_sql: &'static str,
) -> Result<(bool, bool), Box<dyn std::error::Error + Send + Sync>> {
    let cols = sqlx::query(pragma_sql).fetch_all(pool).await?;
    let mut has_user_id = false;
    let mut pk_count = 0usize;
    let mut user_id_is_pk = false;
    for col in cols {
        let name: String = col.get("name");
        let pk: i64 = col.get("pk");
        if name == "user_id" {
            has_user_id = true;
            if pk > 0 {
                user_id_is_pk = true;
            }
        }
        if pk > 0 {
            pk_count += 1;
        }
    }
    let has_composite_pk = has_user_id && user_id_is_pk && pk_count >= 2;
    Ok((has_user_id, has_composite_pk))
}

async fn rebuild_cache_table_if_needed(
    pool: &DbPool,
    spec: &CacheTableMigrationSpec,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (has_user_id, has_composite_pk) = inspect_cache_table_schema(pool, spec.pragma_sql).await?;
    if has_composite_pk {
        return Ok(());
    }

    let copy_sql = if has_user_id {
        spec.copy_with_user_sql
    } else {
        spec.copy_default_user_sql
    };

    let mut tx = pool.begin().await?;
    sqlx::query(spec.drop_tmp_sql).execute(&mut *tx).await?;
    sqlx::query(spec.create_new_sql).execute(&mut *tx).await?;
    sqlx::query(copy_sql).execute(&mut *tx).await?;
    sqlx::query(spec.drop_old_sql).execute(&mut *tx).await?;
    sqlx::query(spec.rename_sql).execute(&mut *tx).await?;
    tx.commit().await?;

    Ok(())
}

/// แปลง processed_emails และ processed_attachments ให้ใช้ Composite Primary Key (user_id, message_id/file_hash)
/// และย้าย cache ของ 'default_user' ไปยัง user_id จริงเฉพาะกรณีมีผู้ใช้จริงเพียงคนเดียวในระบบ
async fn migrate_processed_cache_composite_pk(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    rebuild_cache_table_if_needed(
        pool,
        &CacheTableMigrationSpec {
            pragma_sql: "PRAGMA table_info(processed_emails)",
            drop_tmp_sql: "DROP TABLE IF EXISTS processed_emails_new",
            create_new_sql: r#"
                CREATE TABLE processed_emails_new (
                    user_id TEXT NOT NULL DEFAULT 'default_user',
                    message_id TEXT NOT NULL,
                    broker TEXT,
                    subject TEXT,
                    email_date TEXT,
                    tx_count INTEGER DEFAULT 0,
                    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                    PRIMARY KEY (user_id, message_id)
                )
            "#,
            copy_with_user_sql: r#"
                INSERT OR IGNORE INTO processed_emails_new
                    (user_id, message_id, broker, subject, email_date, tx_count, created_at)
                SELECT COALESCE(NULLIF(TRIM(user_id), ''), 'default_user'),
                       message_id, broker, subject, email_date, tx_count, created_at
                FROM processed_emails
            "#,
            copy_default_user_sql: r#"
                INSERT OR IGNORE INTO processed_emails_new
                    (user_id, message_id, broker, subject, email_date, tx_count, created_at)
                SELECT 'default_user',
                       message_id, broker, subject, email_date, tx_count, created_at
                FROM processed_emails
            "#,
            drop_old_sql: "DROP TABLE processed_emails",
            rename_sql: "ALTER TABLE processed_emails_new RENAME TO processed_emails",
        },
    )
    .await?;

    rebuild_cache_table_if_needed(
        pool,
        &CacheTableMigrationSpec {
            pragma_sql: "PRAGMA table_info(processed_attachments)",
            drop_tmp_sql: "DROP TABLE IF EXISTS processed_attachments_new",
            create_new_sql: r#"
                CREATE TABLE processed_attachments_new (
                    user_id TEXT NOT NULL DEFAULT 'default_user',
                    file_hash TEXT NOT NULL,
                    filename TEXT,
                    tx_count INTEGER DEFAULT 0,
                    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                    PRIMARY KEY (user_id, file_hash)
                )
            "#,
            copy_with_user_sql: r#"
                INSERT OR IGNORE INTO processed_attachments_new
                    (user_id, file_hash, filename, tx_count, created_at)
                SELECT COALESCE(NULLIF(TRIM(user_id), ''), 'default_user'),
                       file_hash, filename, tx_count, created_at
                FROM processed_attachments
            "#,
            copy_default_user_sql: r#"
                INSERT OR IGNORE INTO processed_attachments_new
                    (user_id, file_hash, filename, tx_count, created_at)
                SELECT 'default_user',
                       file_hash, filename, tx_count, created_at
                FROM processed_attachments
            "#,
            drop_old_sql: "DROP TABLE processed_attachments",
            rename_sql: "ALTER TABLE processed_attachments_new RENAME TO processed_attachments",
        },
    )
    .await?;

    let already_done: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM schema_migrations WHERE name = 'processed_cache_default_user_backfill_v1'",
    )
    .fetch_optional(pool)
    .await?;

    if already_done.is_some() {
        return Ok(());
    }

    let default_user_has_tx: i64 = sqlx::query_scalar(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM transactions WHERE user_id = 'default_user'
            UNION ALL
            SELECT 1 FROM pending_transactions WHERE user_id = 'default_user'
        )
        "#,
    )
    .fetch_one(pool)
    .await?;

    let real_users: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT DISTINCT user_id FROM transactions
        WHERE TRIM(COALESCE(user_id, '')) != '' AND user_id != 'default_user'
        UNION
        SELECT DISTINCT user_id FROM pending_transactions
        WHERE TRIM(COALESCE(user_id, '')) != '' AND user_id != 'default_user'
        "#,
    )
    .fetch_all(pool)
    .await?;

    if default_user_has_tx == 0 && real_users.len() == 1 {
        let sole_user = &real_users[0];
        let mut tx = pool.begin().await?;
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO processed_emails
                (user_id, message_id, broker, subject, email_date, tx_count, created_at)
            SELECT ?1, message_id, broker, subject, email_date, tx_count, created_at
            FROM processed_emails
            WHERE user_id = 'default_user'
            "#,
        )
        .bind(sole_user)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM processed_emails WHERE user_id = 'default_user'")
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
            INSERT OR IGNORE INTO processed_attachments
                (user_id, file_hash, filename, tx_count, created_at)
            SELECT ?1, file_hash, filename, tx_count, created_at
            FROM processed_attachments
            WHERE user_id = 'default_user'
            "#,
        )
        .bind(sole_user)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM processed_attachments WHERE user_id = 'default_user'")
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            "INSERT OR IGNORE INTO schema_migrations (name) VALUES ('processed_cache_default_user_backfill_v1')",
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    } else {
        // ข้ามการย้ายหาก default_user มีธุรกรรมของตัวเอง (โหมด dev), ไม่มีผู้ใช้จริง, หรือมีผู้ใช้หลายคน
        // และบันทึก marker ตั้งแต่วันแรกเพื่อไม่ให้ผู้ใช้คนถัดไปรับ cache เดิมไปโดยไม่ได้ตั้งใจ
        sqlx::query(
            "INSERT OR IGNORE INTO schema_migrations (name) VALUES ('processed_cache_default_user_backfill_v1')",
        )
        .execute(pool)
        .await?;
    }

    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum SellMigrationDecision {
    Convert(Decimal),
    AmbiguousGrossOnly,
    Skip,
}

fn evaluate_legacy_sell_row(
    units: Decimal,
    unit_price: Decimal,
    fee: Decimal,
    stored_total: Decimal,
) -> SellMigrationDecision {
    if fee <= Decimal::ZERO || units <= Decimal::ZERO || unit_price <= Decimal::ZERO {
        return SellMigrationDecision::Skip;
    }
    let tol = Decimal::new(5, 2); // 0.05 บาท
    let net = Transaction::compute_total_amount(&TransactionType::Sell, units, unit_price, fee)
        .round_dp(2);
    let old_with_fee =
        Transaction::compute_total_amount(&TransactionType::Buy, units, unit_price, fee)
            .round_dp(2);

    // แปลงเฉพาะแถวที่ตรงสูตรเก่าชัดเจน (units * unit_price + fee) และยังไม่เท่ากับ net
    if (stored_total - old_with_fee).abs() <= tol && (stored_total - net).abs() > tol {
        return SellMigrationDecision::Convert(net);
    }

    // แถวที่ stored_total ≈ units * unit_price มีความกำกวมกับกรณีที่ unit_price ถูกคำนวณย้อนกลับ (net/units)
    // จึงข้ามการหักค่าธรรมเนียมอัตโนมัติเพื่อไม่ให้หักซ้ำกับยอดสุทธิ
    let gross = (units * unit_price).round_dp(2);
    if (stored_total - gross).abs() <= tol && (stored_total - net).abs() > tol {
        return SellMigrationDecision::AmbiguousGrossOnly;
    }

    SellMigrationDecision::Skip
}

/// แปลงแถว SELL เดิมที่มี fee > 0 ให้ total_amount เป็นยอดสุทธิ (max(0, units * price - fee)) แบบครั้งเดียว
async fn migrate_sell_net_proceeds_v1(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let already_done: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM schema_migrations WHERE name = 'sell_net_proceeds_v1'",
    )
    .fetch_optional(pool)
    .await?;

    if already_done.is_some() {
        return Ok(());
    }

    let mut tx = pool.begin().await?;

    // Audit table so any converted row in sell_net_proceeds_v1 can be inspected or rolled back per row
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS migration_audit_sell_net_proceeds_v1 (
            id TEXT PRIMARY KEY,
            table_name TEXT NOT NULL,
            row_id TEXT NOT NULL,
            old_total_amount TEXT NOT NULL,
            new_total_amount TEXT NOT NULL,
            old_idempotency_key TEXT,
            new_idempotency_key TEXT,
            migrated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        )
        "#,
    )
    .execute(&mut *tx)
    .await?;

    let tx_rows = sqlx::query(
        r#"
        SELECT id, user_id, idempotency_key, proj_id, fund_abbr, platform,
               trans_type, trans_date, units, unit_price, total_amount, fee, note
        FROM transactions
        WHERE CAST(COALESCE(NULLIF(TRIM(fee), ''), '0') AS REAL) > 0
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    for row in tx_rows {
        let trans_type_str: String = row.get("trans_type");
        if TransactionType::try_from_str(&trans_type_str) != Ok(TransactionType::Sell) {
            continue;
        }
        let id: String = row.get("id");
        let fund_abbr: Option<String> = row.get("fund_abbr");
        let trans_date: String = row.get("trans_date");
        let units = Decimal::from_str(row.get::<&str, _>("units")).unwrap_or(Decimal::ZERO);
        let unit_price =
            Decimal::from_str(row.get::<&str, _>("unit_price")).unwrap_or(Decimal::ZERO);
        let stored_total =
            Decimal::from_str(row.get::<&str, _>("total_amount")).unwrap_or(Decimal::ZERO);
        let fee = Decimal::from_str(row.get::<&str, _>("fee")).unwrap_or(Decimal::ZERO);

        match evaluate_legacy_sell_row(units, unit_price, fee, stored_total) {
            SellMigrationDecision::Convert(net) => {
                let existing_key: Option<String> = row.get("idempotency_key");
                let user_id: String = row.get("user_id");
                let new_key = if let Some(ref orig_key) = existing_key {
                    let platform: String = row.get("platform");
                    let proj_id: String = row.get("proj_id");
                    let note: Option<String> = row.get("note");
                    let base_key = Transaction::compute_idempotency_key(
                        &user_id,
                        &platform,
                        &proj_id,
                        fund_abbr.as_deref(),
                        &trans_date,
                        TransactionType::Sell.as_str(),
                        &units,
                        &net,
                        note.as_deref(),
                    );
                    let dup_suffix = orig_key.find(":dup:").map(|pos| &orig_key[pos..]).unwrap_or("");
                    let candidate_key = format!("{}{}", base_key, dup_suffix);

                    let collision: Option<i64> = sqlx::query_scalar(
                        "SELECT 1 FROM transactions WHERE user_id = ?1 AND idempotency_key = ?2 AND id != ?3 LIMIT 1",
                    )
                    .bind(&user_id)
                    .bind(&candidate_key)
                    .bind(&id)
                    .fetch_optional(&mut *tx)
                    .await?;

                    if collision.is_some() {
                        tracing::warn!(
                            "sell_net_proceeds_v1: keeping original idempotency_key for tx {} due to key collision",
                            id
                        );
                        None
                    } else {
                        Some(candidate_key)
                    }
                } else {
                    None
                };

                sqlx::query(
                    r#"
                    INSERT OR IGNORE INTO migration_audit_sell_net_proceeds_v1
                        (id, table_name, row_id, old_total_amount, new_total_amount, old_idempotency_key, new_idempotency_key)
                    VALUES (?1, 'transactions', ?2, ?3, ?4, ?5, ?6)
                    "#,
                )
                .bind(format!("tx:{}", id))
                .bind(&id)
                .bind(format!("{:.2}", stored_total))
                .bind(format!("{:.2}", net))
                .bind(&existing_key)
                .bind(&new_key)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "UPDATE transactions SET total_amount = ?1, idempotency_key = COALESCE(?2, idempotency_key) WHERE id = ?3",
                )
                .bind(format!("{:.2}", net))
                .bind(new_key)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
            }
            SellMigrationDecision::AmbiguousGrossOnly => {
                tracing::warn!(
                    "sell_net_proceeds_v1: skipped ambiguous SELL tx {} ({} on {}) where total_amount matches gross units*price",
                    id,
                    fund_abbr.as_deref().unwrap_or("-"),
                    trans_date
                );
            }
            SellMigrationDecision::Skip => {}
        }
    }

    let pending_rows = sqlx::query(
        r#"
        SELECT id, fund_abbr, trans_date, trans_type, units, unit_price, total_amount, fee
        FROM pending_transactions
        WHERE CAST(COALESCE(NULLIF(TRIM(fee), ''), '0') AS REAL) > 0
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    for row in pending_rows {
        let trans_type_str: String = row.get("trans_type");
        if TransactionType::try_from_str(&trans_type_str) != Ok(TransactionType::Sell) {
            continue;
        }
        let id: String = row.get("id");
        let fund_abbr: Option<String> = row.get("fund_abbr");
        let trans_date: String = row.get("trans_date");
        let units = Decimal::from_str(row.get::<&str, _>("units")).unwrap_or(Decimal::ZERO);
        let unit_price =
            Decimal::from_str(row.get::<&str, _>("unit_price")).unwrap_or(Decimal::ZERO);
        let stored_total =
            Decimal::from_str(row.get::<&str, _>("total_amount")).unwrap_or(Decimal::ZERO);
        let fee = Decimal::from_str(row.get::<&str, _>("fee")).unwrap_or(Decimal::ZERO);

        match evaluate_legacy_sell_row(units, unit_price, fee, stored_total) {
            SellMigrationDecision::Convert(net) => {
                sqlx::query(
                    r#"
                    INSERT OR IGNORE INTO migration_audit_sell_net_proceeds_v1
                        (id, table_name, row_id, old_total_amount, new_total_amount, old_idempotency_key, new_idempotency_key)
                    VALUES (?1, 'pending_transactions', ?2, ?3, ?4, NULL, NULL)
                    "#,
                )
                .bind(format!("pending:{}", id))
                .bind(&id)
                .bind(format!("{:.2}", stored_total))
                .bind(format!("{:.2}", net))
                .execute(&mut *tx)
                .await?;

                sqlx::query("UPDATE pending_transactions SET total_amount = ?1 WHERE id = ?2")
                    .bind(format!("{:.2}", net))
                    .bind(&id)
                    .execute(&mut *tx)
                    .await?;
            }
            SellMigrationDecision::AmbiguousGrossOnly => {
                tracing::warn!(
                    "sell_net_proceeds_v1: skipped ambiguous pending SELL {} ({} on {})",
                    id,
                    fund_abbr.as_deref().unwrap_or("-"),
                    trans_date
                );
            }
            SellMigrationDecision::Skip => {}
        }
    }

    sqlx::query("INSERT OR IGNORE INTO schema_migrations (name) VALUES ('sell_net_proceeds_v1')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(())
}

pub async fn seed_default_email_broker_configs(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM email_broker_configs")
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    if count == 0 {
        let config_str = std::fs::read_to_string("config/email_sync_brokers.json")
            .or_else(|_| std::fs::read_to_string("backend/config/email_sync_brokers.json"))
            .unwrap_or_else(|_| include_str!("../../config/email_sync_brokers.json").to_string());

        let brokers: Vec<serde_json::Value> = serde_json::from_str(&config_str).unwrap_or_default();
        for b in brokers {
            let key = b.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = b.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let sender_emails =
                serde_json::to_string(b.get("sender_emails").unwrap_or(&serde_json::json!([])))
                    .unwrap_or_default();
            let subject_includes =
                serde_json::to_string(b.get("subject_includes").unwrap_or(&serde_json::json!([])))
                    .unwrap_or_default();
            let subject_excludes =
                serde_json::to_string(b.get("subject_excludes").unwrap_or(&serde_json::json!([])))
                    .unwrap_or_default();
            let extraction_type = b
                .get("extraction_type")
                .and_then(|v| v.as_str())
                .unwrap_or("PDF_ATTACHMENT");
            let password_patterns =
                serde_json::to_string(b.get("password_patterns").unwrap_or(&serde_json::json!([])))
                    .unwrap_or_default();
            let ai_prompt_variant = b
                .get("ai_prompt_variant")
                .and_then(|v| v.as_str())
                .unwrap_or("DEFAULT");

            sqlx::query(
                r#"
                INSERT INTO email_broker_configs (
                    broker_key, name, enabled, sender_emails, subject_includes, subject_excludes,
                    extraction_type, password_patterns, ai_prompt_variant
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                ON CONFLICT(broker_key) DO NOTHING
                "#,
            )
            .bind(key)
            .bind(name)
            .bind(enabled)
            .bind(sender_emails)
            .bind(subject_includes)
            .bind(subject_excludes)
            .bind(extraction_type)
            .bind(password_patterns)
            .bind(ai_prompt_variant)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

async fn seed_nav_backfill_progress(
    pool: &DbPool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM nav_backfill_progress")
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    if count == 0 {
        // 1. Populate all Registered funds from funds master
        let _ = sqlx::query(
            r#"
            INSERT OR IGNORE INTO nav_backfill_progress (proj_id, proj_abbr_name, priority, status)
            SELECT proj_id, proj_abbr_name, 2, 'PENDING'
            FROM funds
            WHERE fund_status = 'Registered'
            "#,
        )
        .execute(pool)
        .await;

        // 2. Elevate priority to 1 for all funds in portfolio or fund_aliases
        let _ = sqlx::query(
            r#"
            UPDATE nav_backfill_progress
            SET priority = 1
            WHERE proj_id IN (
                SELECT DISTINCT proj_id FROM transactions
                UNION
                SELECT DISTINCT proj_id FROM fund_aliases
            )
            "#,
        )
        .execute(pool)
        .await;

        // 3. Automatically mark funds that already have historical records as COMPLETED
        let _ = sqlx::query(
            r#"
            UPDATE nav_backfill_progress
            SET status = 'COMPLETED',
                records_count = (SELECT COUNT(*) FROM fund_nav_history WHERE fund_nav_history.proj_id = nav_backfill_progress.proj_id),
                min_nav_date = (SELECT MIN(nav_date) FROM fund_nav_history WHERE fund_nav_history.proj_id = nav_backfill_progress.proj_id),
                max_nav_date = (SELECT MAX(nav_date) FROM fund_nav_history WHERE fund_nav_history.proj_id = nav_backfill_progress.proj_id),
                updated_at = CURRENT_TIMESTAMP
            WHERE proj_id IN (SELECT DISTINCT proj_id FROM fund_nav_history)
            "#,
        )
        .execute(pool)
        .await;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn memory_single_conn_pool() -> DbPool {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap()
    }

    async fn seed_minimal_tx_tables(pool: &DbPool) {
        sqlx::query(
            r#"
            CREATE TABLE transactions (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL DEFAULT 'default_user',
                idempotency_key TEXT,
                proj_id TEXT NOT NULL,
                fund_abbr TEXT,
                platform TEXT NOT NULL,
                trans_type TEXT NOT NULL,
                trans_date TEXT NOT NULL,
                units TEXT NOT NULL,
                unit_price TEXT NOT NULL,
                total_amount TEXT NOT NULL,
                fee TEXT NOT NULL DEFAULT '0.00',
                note TEXT,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE pending_transactions (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL DEFAULT 'default_user',
                sync_batch_id TEXT NOT NULL,
                source_file TEXT NOT NULL,
                source_email TEXT,
                platform TEXT NOT NULL,
                raw_fund_name TEXT NOT NULL,
                proj_id TEXT,
                fund_abbr TEXT,
                fund_name_th TEXT,
                fund_name_en TEXT,
                match_confidence TEXT NOT NULL DEFAULT 'NONE',
                trans_type TEXT NOT NULL,
                trans_date TEXT NOT NULL,
                units TEXT NOT NULL,
                unit_price TEXT NOT NULL,
                nav_source TEXT NOT NULL DEFAULT 'PDF',
                total_amount TEXT NOT NULL,
                fee TEXT NOT NULL DEFAULT '0.00',
                note TEXT,
                status TEXT NOT NULL DEFAULT 'PENDING',
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            "#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_migrate_processed_cache_pre_b5dd853_and_single_user_backfill() {
        let pool = memory_single_conn_pool().await;
        seed_minimal_tx_tables(&pool).await;
        sqlx::query(
            r#"
            CREATE TABLE processed_emails (
                message_id TEXT PRIMARY KEY,
                broker TEXT,
                subject TEXT,
                email_date TEXT,
                tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE processed_attachments (
                file_hash TEXT PRIMARY KEY,
                filename TEXT,
                tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            INSERT INTO processed_emails (message_id, broker, subject, email_date, tx_count)
            VALUES ('<msg-1@example.com>', 'KBANK', 'Confirm', '2026-01-01', 1);
            INSERT INTO processed_attachments (file_hash, filename, tx_count)
            VALUES ('hash-1', 'doc.pdf', 1);
            INSERT INTO transactions (id, user_id, proj_id, platform, trans_type, trans_date, units, unit_price, total_amount)
            VALUES ('tx-1', 'user_sole_1', 'M0001', 'KBANK', 'BUY', '2026-01-01', '100', '10', '1000');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        create_tables(&pool).await.unwrap();
        // Idempotent second call
        create_tables(&pool).await.unwrap();

        let email_user: String = sqlx::query_scalar(
            "SELECT user_id FROM processed_emails WHERE message_id = '<msg-1@example.com>'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(email_user, "user_sole_1");

        let att_user: String = sqlx::query_scalar(
            "SELECT user_id FROM processed_attachments WHERE file_hash = 'hash-1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(att_user, "user_sole_1");

        // Second distinct user must be able to cache the exact same message_id & file_hash
        sqlx::query(
            "INSERT INTO processed_emails (user_id, message_id, broker, tx_count) VALUES ('user_other_2', '<msg-1@example.com>', 'KBANK', 1)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO processed_attachments (user_id, file_hash, filename, tx_count) VALUES ('user_other_2', 'hash-1', 'doc.pdf', 1)",
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_migrate_processed_cache_post_b5dd853_multi_user_does_not_leak() {
        let pool = memory_single_conn_pool().await;
        seed_minimal_tx_tables(&pool).await;
        sqlx::query(
            r#"
            CREATE TABLE processed_emails (
                message_id TEXT PRIMARY KEY,
                broker TEXT,
                subject TEXT,
                email_date TEXT,
                tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                user_id TEXT NOT NULL DEFAULT 'default_user'
            );
            CREATE TABLE processed_attachments (
                file_hash TEXT PRIMARY KEY,
                filename TEXT,
                tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                user_id TEXT NOT NULL DEFAULT 'default_user'
            );
            INSERT INTO processed_emails (message_id, broker, user_id)
            VALUES ('<msg-shared@example.com>', 'TTB', 'default_user');
            INSERT INTO processed_attachments (file_hash, filename, user_id)
            VALUES ('hash-shared', 'shared.pdf', 'default_user');
            INSERT INTO transactions (id, user_id, proj_id, platform, trans_type, trans_date, units, unit_price, total_amount)
            VALUES
                ('tx-a', 'user_a', 'M0001', 'TTB', 'BUY', '2026-01-01', '10', '10', '100'),
                ('tx-b', 'user_b', 'M0001', 'TTB', 'BUY', '2026-01-02', '10', '10', '100');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        create_tables(&pool).await.unwrap();

        let retained_user: String = sqlx::query_scalar(
            "SELECT user_id FROM processed_emails WHERE message_id = '<msg-shared@example.com>'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(retained_user, "default_user");

        // Both user_a and user_b can insert the same message_id without PK collision
        for u in ["user_a", "user_b"] {
            sqlx::query(
                "INSERT INTO processed_emails (user_id, message_id, broker, tx_count) VALUES (?1, '<msg-shared@example.com>', 'TTB', 1)",
            )
            .bind(u)
            .execute(&pool)
            .await
            .unwrap();
        }
    }

    #[tokio::test]
    async fn test_migrate_sell_net_proceeds_v1_idempotent() {
        let pool = memory_single_conn_pool().await;
        seed_minimal_tx_tables(&pool).await;
        sqlx::query(
            r#"
            INSERT INTO transactions (id, user_id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date, units, unit_price, total_amount, fee)
            VALUES
                ('sell-old-buy-formula', 'u1', 'old-key-1', 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-01', '100', '10', '1050.00', '50.00'),
                ('sell-ambiguous-gross-only', 'u1', 'old-key-2', 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-02', '1000', '49.95', '49950.00', '50.00'),
                ('sell-already-net', 'u1', 'old-key-3', 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-03', '100', '10', '950.00', '50.00'),
                ('buy-with-fee', 'u1', 'old-key-4', 'M0001', 'FUND-A', 'KBANK', 'BUY', '2026-01-01', '100', '10', '1050.00', '50.00');
            INSERT INTO pending_transactions (id, user_id, sync_batch_id, source_file, platform, raw_fund_name, trans_type, trans_date, units, unit_price, total_amount, fee)
            VALUES
                ('pend-sell-old-buy', 'u1', 'b1', 'f.pdf', 'TTB', 'FUND-A', 'SELL', '2026-02-04', '200', '12.5', '2525.00', '25.00'),
                ('pend-sell-ambiguous', 'u1', 'b1', 'f2.pdf', 'TTB', 'FUND-A', 'SELL', '2026-02-05', '200', '12.5', '2500.00', '25.00');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        create_tables(&pool).await.unwrap();
        // Run twice to verify idempotency
        create_tables(&pool).await.unwrap();

        let get_tx_amt = |id: &'static str| {
            let p = pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT total_amount FROM transactions WHERE id = ?1")
                    .bind(id)
                    .fetch_one(&p)
                    .await
                    .unwrap()
            }
        };

        // Only unambiguous gross + fee row is converted
        assert_eq!(get_tx_amt("sell-old-buy-formula").await, "950.00");
        // Ambiguous gross-matching row (which matches back-computed net/units price) is NOT double-subtracted
        assert_eq!(get_tx_amt("sell-ambiguous-gross-only").await, "49950.00");
        assert_eq!(get_tx_amt("sell-already-net").await, "950.00");
        assert_eq!(get_tx_amt("buy-with-fee").await, "1050.00");

        let pending_old_buy: String = sqlx::query_scalar(
            "SELECT total_amount FROM pending_transactions WHERE id = 'pend-sell-old-buy'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(pending_old_buy, "2475.00");

        let pending_ambig: String = sqlx::query_scalar(
            "SELECT total_amount FROM pending_transactions WHERE id = 'pend-sell-ambiguous'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(pending_ambig, "2500.00");

        let updated_key: String = sqlx::query_scalar(
            "SELECT idempotency_key FROM transactions WHERE id = 'sell-old-buy-formula'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_ne!(updated_key, "old-key-1");

        // Verify alias 'RED' uses canonical 'SELL' when recomputing idempotency_key
        let pool_alias = memory_single_conn_pool().await;
        seed_minimal_tx_tables(&pool_alias).await;
        sqlx::query(
            r#"
            INSERT INTO transactions (id, user_id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date, units, unit_price, total_amount, fee)
            VALUES ('sell-red-alias', 'u1', 'old-red-key', 'M0001', 'FUND-A', 'KBANK', 'RED', '2026-02-01', '100', '10', '1050.00', '50.00');
            "#,
        )
        .execute(&pool_alias)
        .await
        .unwrap();
        create_tables(&pool_alias).await.unwrap();
        let red_updated_key: String = sqlx::query_scalar(
            "SELECT idempotency_key FROM transactions WHERE id = 'sell-red-alias'",
        )
        .fetch_one(&pool_alias)
        .await
        .unwrap();
        let expected_sell_key = Transaction::compute_idempotency_key(
            "u1",
            "KBANK",
            "M0001",
            Some("FUND-A"),
            "2026-02-01",
            "SELL",
            &Decimal::from_str("100").unwrap(),
            &Decimal::from_str("950.00").unwrap(),
            None,
        );
        assert_eq!(red_updated_key, expected_sell_key);
    }

    #[tokio::test]
    async fn test_migrate_sell_preserves_dup_suffix_and_handles_unique_collision() {
        let pool = memory_single_conn_pool().await;
        seed_minimal_tx_tables(&pool).await;
        sqlx::query(
            "CREATE UNIQUE INDEX idx_trans_idempotency ON transactions(user_id, idempotency_key)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let existing_net_key = Transaction::compute_idempotency_key(
            "u1",
            "KBANK",
            "M0001",
            Some("FUND-A"),
            "2026-02-10",
            "SELL",
            &Decimal::from_str("100").unwrap(),
            &Decimal::from_str("950.00").unwrap(),
            None,
        );

        sqlx::query(
            r#"
            INSERT INTO transactions (id, user_id, idempotency_key, proj_id, fund_abbr, platform, trans_type, trans_date, units, unit_price, total_amount, fee)
            VALUES
                ('sell-net-orig', 'u1', ?1, 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-10', '100', '10', '950.00', '50.00'),
                ('sell-dup-1', 'u1', 'legacy-base:dup:1111', 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-10', '100', '10', '1050.00', '50.00'),
                ('sell-dup-2', 'u1', 'legacy-base:dup:2222', 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-10', '100', '10', '1050.00', '50.00'),
                ('sell-colliding-plain', 'u1', 'legacy-colliding-key', 'M0001', 'FUND-A', 'KBANK', 'SELL', '2026-02-10', '100', '10', '1050.00', '50.00');
            "#,
        )
        .bind(&existing_net_key)
        .execute(&pool)
        .await
        .unwrap();

        // Must NOT error at startup despite two :dup: rows and an existing row owning existing_net_key
        create_tables(&pool).await.unwrap();

        let key1: String = sqlx::query_scalar(
            "SELECT idempotency_key FROM transactions WHERE id = 'sell-dup-1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let key2: String = sqlx::query_scalar(
            "SELECT idempotency_key FROM transactions WHERE id = 'sell-dup-2'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let key_col: String = sqlx::query_scalar(
            "SELECT idempotency_key FROM transactions WHERE id = 'sell-colliding-plain'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        assert!(key1.ends_with(":dup:1111"), "expected :dup:1111 in {}", key1);
        assert!(key2.ends_with(":dup:2222"), "expected :dup:2222 in {}", key2);
        // Colliding plain row keeps its original non-colliding key
        assert_eq!(key_col, "legacy-colliding-key");
    }

    #[tokio::test]
    async fn test_migrate_processed_cache_skips_when_default_user_has_tx_and_marks_empty_db() {
        // Case 1: default_user has its own transactions (dev auth) alongside 1 Clerk user -> never reassign dev cache
        let pool = memory_single_conn_pool().await;
        seed_minimal_tx_tables(&pool).await;
        sqlx::query(
            r#"
            CREATE TABLE processed_emails (
                message_id TEXT PRIMARY KEY,
                broker TEXT, subject TEXT, email_date TEXT, tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE processed_attachments (
                file_hash TEXT PRIMARY KEY,
                filename TEXT, tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            INSERT INTO processed_emails (message_id, broker) VALUES ('<dev@x>', 'KBANK');
            INSERT INTO transactions (id, user_id, proj_id, platform, trans_type, trans_date, units, unit_price, total_amount)
            VALUES
                ('dev-tx', 'default_user', 'M0001', 'KBANK', 'BUY', '2026-01-01', '10', '10', '100'),
                ('clerk-tx', 'user_clerk_1', 'M0001', 'KBANK', 'BUY', '2026-01-02', '10', '10', '100');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        create_tables(&pool).await.unwrap();
        let owner: String = sqlx::query_scalar(
            "SELECT user_id FROM processed_emails WHERE message_id = '<dev@x>'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(owner, "default_user");

        // Case 2: empty DB marks backfill complete immediately so a future Clerk user does not steal dev cache
        let empty_pool = init_db("sqlite::memory:").await.unwrap();
        let marker: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM schema_migrations WHERE name = 'processed_cache_default_user_backfill_v1'",
        )
        .fetch_optional(&empty_pool)
        .await
        .unwrap();
        assert_eq!(marker, Some(1));
    }
}
