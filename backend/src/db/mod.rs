pub mod repository;
pub mod schema;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Pool, Sqlite};
use std::str::FromStr;

pub type DbPool = Pool<Sqlite>;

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

async fn create_tables(pool: &DbPool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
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
            message_id TEXT PRIMARY KEY,
            broker TEXT,
            subject TEXT,
            email_date TEXT,
            tx_count INTEGER DEFAULT 0,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- 7. ตารางบันทึกไฟล์แนบ PDF ที่เคยถอดรหัสแล้ว (Content Hash)
        CREATE TABLE IF NOT EXISTS processed_attachments (
            file_hash TEXT PRIMARY KEY,
            filename TEXT,
            tx_count INTEGER DEFAULT 0,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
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
        "ALTER TABLE processed_emails ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_user'",
        "ALTER TABLE processed_attachments ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_user'",
    ] {
        let _ = sqlx::query(sql).execute(pool).await;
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
