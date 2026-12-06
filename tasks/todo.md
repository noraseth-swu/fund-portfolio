# Implementation Tasks & Status

> **Strategic Project Roadmap:** See [tasks/roadmap.md](file:///d:/git/fund-portfolio/tasks/roadmap.md) for long-term vision and Phase 3–5 milestone breakdown.

## Slice 22: SCB Confirmation Notes Brokerage Fee Extraction & DCA Missing Dates Reconciliation
- [x] 22.1 Comprehensive SCB IMAP Audit across 120 Emails: Audited all emails from `Registrar2@email.scb.co.th`, `registrar2@scb.co.th`, and `fundclick.scbam@scb.co.th`. Found exactly 40 transaction confirmation PDFs (73 transactions), 3 semi-annual statements, 16 purchase confirmation notifications, and 17 failed order notifications.
- [x] 22.2 Root-Cause Identification for "ดูเหมือนจะหายไปหลายวัน":
  - Identified 17 failed DCA auto-debit notices from SCBAM ("รายการซื้อกองทุนไม่สำเร็จ เนื่องจากระบบไม่สามารถหักบัญชีได้") covering all seemingly missing regular DCA dates (e.g. 16 Jun 2025, 16 Jul 2025, 29 Jul 2025, 14 Oct 2025, 16 Dec 2025, 17 Feb 2026, 16 Mar 2026, 16 Jun 2026, 17 Aug 2026, 16 Sep 2026, 19 Oct 2026).
  - Identified delivery delay by SCBAM: The 16/01/2026 confirmation statement was emailed on 08/02/2026 (~3 weeks late).
  - Confirmed `2026-01-16` already exists in `transactions` (both `SCBS&P500E` 24.6504 units @ 40.5673 and `SCBNDQ(E)` 66.7049 units @ 14.9914).
- [x] 22.3 SCB Brokerage Fee Extraction & Parser Engine:
  - Added dedicated zero-token fast-path regex parser for SCB Statement of Holding in `email_harvester.py` extracting `ค่าใช้จ่ายในการซื้อขายหลักทรัพย์ (Brokerage Fee)`.
  - Updated Gemini fallback prompt in `email_harvester.py` with explicit SCB brokerage fee guidelines.
  - Added `registrar2@scb.co.th` to `email_sync_brokers.json` and cleaned up `subject_excludes`.
- [x] 22.4 Database Remediation for All 73 SCB Transactions:
  - Extracted ground-truth fees directly from all 40 decrypted statement PDFs: 0.45 THB for regular 1,000 THB purchases up to Sep 2026, 4.47-4.51 THB for initial 10,000 THB purchases on 09/04/2025, and 0.30 THB following SCBAM fee reduction in Oct 2026.
  - Updated `fee` in both `transactions` and `pending_transactions` across all 73 rows.
- [x] 22.5 Full Verification: `cargo test` (13 passed), `npm test` (34 passed), `npm run build` (clean), `python test_harvester.py` (20 passed).
## Slice 1: Backend Fund Alias & Share Class Resolution
- [x] 1.1 Update `insert_pending_transactions_batch` in `backend/src/db/repository.rs` to match via `fund_aliases` first
- [x] 1.2 Update `get_latest_nav_map` in `backend/src/db/repository.rs` to preserve unitholder class `fund_abbr`
- [x] 1.3 Update position tracking key in `backend/src/domain/engine.rs` to support distinct fund classes
- [x] 1.4 Update `match_fund_with_confidence` in `backend/scripts/email_harvester.py` to query `fund_aliases` table
- [x] 1.5 Run Rust unit tests to verify fund alias matching and engine calculations (10/10 passed)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 2: Platform Attribution Integrity (Issuer vs Custodian)
- [x] 2.1 Update `parse_statement` system instructions in `backend/src/api/handlers.rs` for SCBAM vs KBank custodian
- [x] 2.2 Update `email_harvester.py` platform detection logic to check AMC issuer before supervisor
- [x] 2.3 Verify with test script simulating statement with SCBAM issuer and KBank custodian## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 3: Frontend Staged Review UX Polish
- [x] 3.1 Add platform inline dropdown in `TransactionReviewModal.tsx` for manual platform overriding
- [x] 3.2 Verify `FundSearchCombobox.tsx` dropdown z-index and `SCBS&P500E` selection
- [x] 3.3 Run Vitest tests for `TransactionReviewModal.test.tsx` (3/3 passed)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 4: Holdings Table Responsive Polish & Column Drag & Drop
- [x] 4.1 Confirm `HoldingsTable.tsx` column reordering and user-specific persistence (`fund_portfolio_holdings_col_order_${userId}`)
- [x] 4.2 Verify container responsive sizing on desktop and mobile viewports (`max-w-[1720px] 2xl:max-w-[1840px]`)
- [x] 4.3 Run Vitest tests for `HoldingsTable.test.tsx` (4/4 passed)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 5: Quality Review, Code Simplification & Verification
- [x] 5.1 Security check: verify all SQL queries use parameterized arguments (100% parameter bound)
- [x] 5.2 Code cleanup: eliminate redundant code, dead variables, and unused imports
- [x] 5.3 Run full test suites: `cargo test` in backend (10 passed), `npm test -- --run` in frontend (27 passed), `npm run build` in frontend (passed cleanly)
- [x] 5.4 Restart backend server daemon and verify end-to-end functionality## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 6: Email Sync Performance & Cache/Resync Management
- [x] 6.1 Fast IMAP Header Pre-Check in `backend/scripts/email_harvester.py` (fetching header-only to skip 420 emails in 1s instead of downloading MBs)
- [x] 6.2 Backend Sync Cache APIs in `handlers.rs` and `repository.rs` (`/api/email/sync/cache/stats`, `reset`, `list`, `delete`)
- [x] 6.3 Frontend Cache Manager Component `SyncCacheManagerModal.tsx` with Reset options and individual email deletion table
- [x] 6.4 Integrated Cache Manager button into `EmailSyncModal.tsx` and `SettingsModal.tsx`
- [x] 6.5 Full verification: `cargo test` (10/10), `npm test -- --run` (27/27), `npm run build` (clean)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 7: Bilingual High-Contrast Live Log & User-Friendly Formatter
- [x] 7.1 Wait for active background harvester sync to complete (`GET /api/email/sync/status` -> `is_running: false`)
- [x] 7.2 Add bilingual log dictionary keys to `frontend/src/lib/i18n.tsx` for both `th` and `en`
- [x] 7.3 Implement pure transformation utility in `frontend/src/lib/logFormatter.ts` (`formatLiveLog(rawLog, locale)`)
- [x] 7.4 Add unit tests in `frontend/src/test/logFormatter.test.ts` covering Thai and English patterns (6/6 passed)
- [x] 7.5 Update `frontend/src/components/EmailSyncModal.tsx`:
  - [x] Add View Mode toggle: `[ ✨ สรุปเข้าใจง่าย (User-Friendly) ]` (default) vs `[ 💻 ข้อความดิบ (Raw Log) ]`
  - [x] Restyle live log container to always-dark high-contrast terminal (`bg-slate-950 border-slate-800 ring-1 ring-slate-800/80`)
  - [x] Render formatted logs with color-coded badges, platform tags, and high-contrast timestamps
  - [x] Ensure `backend/email_sync.log` remains 100% untouched raw format
- [x] 7.6 Run Vitest (`npm test -- --run`) and production build (`npm run build`) to verify zero regressions (33 passed)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 8: High-Throughput Parallel Email Sync & Multi-Worker AI Parsing (Tier 1 Scaling)
- [x] 8.1 Refactor PDF statement processing in `backend/scripts/email_harvester.py` into a Producer-Consumer pipeline:
  - Producer: Single IMAP connection fetches messages and pushes unparsed PDF bytes to processing queue
  - Consumer Pool: `ThreadPoolExecutor(max_workers=5)` decrypts and invokes `parse_pdf_with_gemini_vision` concurrently
- [x] 8.2 Maintain SQLite thread safety by processing `as_completed(futures)` on the main database writer thread
- [x] 8.3 Add CLI flag `--concurrency <num>` (default: 5) to control worker pool size
- [x] 8.4 Test parallel harvest with `test_harvester.py` and verify speedup and error-handling (16/16 passed)
- [x] 8.5 Verify zero SQLite concurrency locks (`database is locked`) during high-volume sync## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 9: Master Broker Config & Dynamic Harvester Engine
- [x] 9.1 Create default master config definition file `backend/config/email_sync_brokers.json` with existing broker rules
- [x] 9.2 Add `email_broker_configs` table in SQLite with database migration and auto-seeding in `repository.rs`
- [x] 9.3 Implement Dynamic Password Pattern Resolver in `email_harvester.py` supporting `{DD}`, `{MM}`, `{MMM_EN}`, `{YYYY_CE}`, `{YYYY_BE}`, `{NATIONAL_ID_LAST5}`, `{CUSTOM_PWD}`
- [x] 9.4 Refactor `email_harvester.py` main loop to load active brokers from database/config instead of hardcoded tuples
- [x] 9.5 Implement backend endpoints in `backend/src/api/handlers.rs`: `GET /api/email/sync/brokers`, `PUT /api/email/sync/brokers`, `POST /api/email/sync/brokers/reset`
- [x] 9.6 Build UI in `frontend/src/components/SettingsModal.tsx` to enable/disable brokers, edit sender emails, and configure password patterns
- [x] 9.7 Write unit tests in `test_harvester.py` verifying template resolution and config overrides (16/16 passed)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 10: Robust Platform Attribution (Selling Agent vs Fund AMC) & Fund Class Aliasing
- [x] 10.1 Fix Case-Sensitivity bug in `backend/scripts/email_harvester.py`: Use `b_tag_upper = broker_tag.upper()` to strictly match `TTB`, `DIME`, `SCB`, `KBANK`
- [x] 10.2 Enforce Golden Rule: Email sender/broker dictates the transaction platform channel 100%; eliminate fragile ticker prefix platform overrides (`if fcode.startswith("SCB")...`)
- [x] 10.3 Insert precise SEC class aliases in `fund_aliases`:
  - `SCBCHINA(A)` ➔ `M0005_2558` (Canonical: `SCBCHAA`)
  - `SCBCHA(A)`   ➔ `M0005_2558` (Canonical: `SCBCHAA`)
  - `SCBS&P500E`  ➔ `M0643_2555` (Canonical: `SCBS&P500E`)
  - `NDQ(E)`      ➔ `M0266_2564` (Canonical: `SCBNDQ(E)`)
- [x] 10.4 Update `get_latest_nav_map` in `backend/src/db/repository.rs` to query NAV by `(proj_id, fund_class_name)` directly to prevent share-class NAV mismatch
- [x] 10.5 Add one-time database remediation script for `pending_transactions`:
  - Set `platform = 'TTB'` for all 425 items where `source_file LIKE '%ttb%' OR source_email LIKE '%ttb%'`
  - Set `proj_id = 'M0005_2558'` and `fund_abbr = 'SCBCHA(A)'` for the `SCBCHINA(A)` / `SCBCHA(A)` items
- [x] 10.6 Write comprehensive test cases in `backend/scripts/test_harvester.py` covering scenarios (14/14 passed)
- [x] 10.7 Full regression verification: `cargo test` in backend (11 passed), `python test_harvester.py` (14 passed), and `npm test -- --run` in frontend (33 passed)## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 11: Master Rule — SEC Data Model Migration & Class-Accurate NAV Engine
- [x] 11.1 Document SEC Master Rules in `tasks/sec_master_rule.md` (Accuracy First Axiom, Composite Key Architecture, 3-Tier Lookup)
- [x] 11.2 Database Schema Migration in `backend/src/db/mod.rs`: Migrate `fund_nav_history` primary key from `(proj_id, nav_date)` to `(proj_id, nav_date, fund_class_name)`
- [x] 11.3 Update `save_nav_history` in `backend/src/db/repository.rs`: Change conflict resolution to `ON CONFLICT(proj_id, nav_date, fund_class_name) DO UPDATE SET ...`
- [x] 11.4 Update `get_latest_nav_map` and `get_nav_on_date` in `backend/src/db/repository.rs` to enforce 3-tier lookup (Exact Class -> Single Class Project -> Statement Price)
- [x] 11.5 Add Rust unit test in `backend/src/db/repository.rs` asserting that multiple classes on the same date (e.g. `SCBCHAE` 9.4122 and `SCBCHAP` 7.4113) do NOT overwrite each other (passed)
- [x] 11.6 Run `cargo test` to verify zero regression across all database operations## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 12: Production Issue Remediation & Precision Fixes
- [x] 12.1 Issue 1 Fix: Align live scan counter in `frontend/src/components/EmailSyncModal.tsx` so `emails_scanned` and `total_emails` match current broker scope (`{progress?.email_index || 0} / {progress.total_emails}`) without denominator mismatch.
- [x] 12.2 Issue 2 Fix: Refactor `onComplete` in `frontend/src/App.tsx` to immediately open `TransactionReviewModal` (`setIsReviewModalOpen(true)`) and set `reviewPlatformFilter` without blocking nested `.then()` promises.
- [x] 12.3 Issue 3 Fix: KBank Wealth PLUS (`K-WPSPEEDUP`) Ingestion:
  - Add `"wealthplus@kasikornbank.com"` to `sender_emails` in `backend/config/email_sync_brokers.json` and SQLite table `email_broker_configs`.
  - Upgrade `parse_html_table_kasikorn` in `backend/scripts/email_harvester.py` to support ISO `YYYY-MM-DD` date regex and Wealth PLUS HTML table column indexing.
  - Add unit test in `backend/scripts/test_harvester.py` verifying Wealth PLUS email parsing.
- [x] 12.4 Issue 4 Fix: Deduplicate fund search results and upgrade Staged match confidence to EXACT (ตรง 100%):
  - Update SQL query in `search_funds` (`backend/src/db/repository.rs`) to `GROUP BY proj_id, UPPER(proj_abbr_name)` with `MIN(priority)` to eliminate duplicate rows across `funds` and `fund_aliases`.
  - Add defensive client-side deduplication in `FundSearchCombobox.tsx`.
  - Add exact statement aliases for `"TTB SMART PORT 4 EXPLORER FUND": "tsp4-explorer"` and `"EASTSPRING GERMAN EQUITY FUND": "ES-GER"` in `generate_aliases.py` and remediate pending table so they get `EXACT (ตรง 100%)` green badges.
- [x] 12.5 Verification: Run `cargo test` (12/12 passed), `python test_harvester.py` (18/18 passed), `npm test -- --run` (34/34 passed), and `npm run build` (clean in 829ms).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 13: Light Theme Log Console & Progress State Synchronization
- [x] 13.1 Issue Fix: Progress Card State Synchronization:
  - Add fallback parser in `EmailSyncModal.tsx` extracting `broker`, `email_index`, and `total_emails` from `progress.status_text` (e.g. `[TTB] [12/167]`) so the card correctly shows `12 / 167` instead of `0 / 167` or `342 / 78`.
  - In `backend/src/api/handlers.rs`, extract `broker` and `email_index` when serving `/api/email/sync/status`.
  - In `backend/scripts/email_harvester.py`, explicitly record `email_index` and `total_emails` in progress state.
- [x] 13.2 Issue Fix: Adaptive Light/Dark Theme for Live Activity Log Terminal:
  - Change log container in `EmailSyncModal.tsx` from hardcoded dark `bg-[#090d16]` to adaptive: `bg-slate-50 dark:bg-[#090d16] border-slate-200 dark:border-slate-800 text-slate-800 dark:text-slate-100 ring-1 ring-slate-200/80 dark:ring-slate-800/80`.
  - Make log badges in `logFormatter.ts` adaptive with light mode backgrounds/text (`bg-emerald-100 text-emerald-800 border-emerald-300`) and dark mode (`dark:bg-emerald-950 dark:text-emerald-300 dark:border-emerald-500/80`).
  - Make platform badges and Raw Log syntax tokenizer adaptive for Light Theme (dark text on light container).
- [x] 13.3 Verification: Run `cargo test` (12/12 passed), `python test_harvester.py` (18/18 passed), `npm test -- --run` (34/34 passed), and `npm run build` (clean in 826ms).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 14: Dime Mutual Fund Column Overlap Bug & Outlier Transaction Remediation
- [x] 14.1 Root Cause & Solution Documentation in `tasks/plan.md` and `tasks/todo.md`.
- [x] 14.2 Implement Dime Mutual Fund Regex Parser in `email_harvester.py`:
  - Extract tightly spaced columns (`Order ID`, `SUB/RED`, `Fund Code`, `Units`, `Fee`, `Amount`, `NAV`) without AI token cost.
  - Verify `Units * NAV ≈ Amount` mathematically.
- [x] 14.3 Add Defensive Guard in SEC NAV Auto-Correction:
  - When `unit_price` is replaced with `sec_nav`, do NOT scale `units` up to match unverified `total_amount`; recalculate `total_amount = units * sec_nav`.
- [x] 14.4 Database Remediation Script:
  - Fix the 16 corrupted rows in `transactions` (and `pending_transactions`) back to their true amounts (฿1,000.00 each) and units.
  - Recalculate portfolio holdings and verify Dime Market Value drops from ฿2,579,952.96 to ~฿181,918.
- [x] 14.5 Write unit test in `test_harvester.py` verifying Dime concatenated string parsing (20/20 passed).
- [x] 14.6 Verification: Run `cargo test` (13/13 passed), `python test_harvester.py` (20/20 passed), `npm test -- --run` (34/34 passed), and `npm run build` (clean in 813ms).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 15: KBank Wealth PLUS Zero-Fee Preservation (50,000.00 & 5,000.00 THB) & KAsset Rebranding Aliases
- [x] 15.1 Fix `TransactionReviewModal.tsx` (lines 282-285):
  - Do NOT recalculate `total_amount = units * newPrice` when `total_amount` is already present from bank statement/email.
  - Preserve `total_amount` (50,000.00 or 5,000.00) and set `fee = 0.00`.
- [x] 15.2 Add all 18 KAsset Wealth PLUS Rebranding Aliases in `generate_aliases.py` and `fund_aliases`:
  - `WP-LIGHT`, `WP-BALANCED`, `WP-SPARK`, `WP-SPEEDUP`, `WP-ULTIMATE`, `WPBALANCEDRMF`, `WPULTIMATERMF` mapped to canonical `K-WP*` project IDs and classes.
- [x] 15.3 Fix `email_harvester.py` `parse_html_table_kasikorn` (BUG-CRIT-02):
  - Extract `trans_type` dynamically from `cells[1]` ("ซื้อ" / "Purchase" -> BUY, "ขาย" / "ขายคืน" / "Redemption" -> SELL).
- [x] 15.4 Database Remediation Script:
  - Remediate 5 affected `K-WPSPEEDUP` transactions in `transactions` and `pending_transactions` (`2023-10-10` to `total_amount: 50,000.00`, `fee: 0.00`, `unit_price: 8.4649`; and the other four to `total_amount: 5,000.00`, `fee: 0.00`).
- [x] 15.5 Unit test in `test_harvester.py` asserting Wealth PLUS 50,000 purchase preserves 50,000 amount and fee 0.00 (passed).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 16: Transaction History UX Enhancements (Clickable Fund Link to Edit & Real-Time Grand Total Bar)
- [x] 16.1 Backend API for Transaction Editing:
  - Implement `PUT /api/transactions/{id}` in `handlers.rs` and `Repository::update_transaction` in `repository.rs`.
- [x] 16.2 Frontend API Client:
  - Add `updateTransaction(id, data)` in `frontend/src/lib/api.ts`.
- [x] 16.3 Transaction Edit Modal:
  - Support editing existing transactions in `TransactionModal.tsx` (populating existing values, validation, and calling `updateTransaction`).
- [x] 16.4 Interactive Fund Name Button in `TransactionHistoryPage.tsx`:
  - Replace static fund name span with an interactive clickable button opening the edit modal.
- [x] 16.5 Real-Time Grand Total Summary Bar in `TransactionHistoryPage.tsx`:
  - Add a sticky/table-footer calculating `จำนวนรายการ`, `ยอดซื้อรวม (฿)`, `ยอดขายรวม (฿)`, `ยอดสุทธิ (฿)`, and `ค่าธรรมเนียมรวม (฿)` dynamically from `filteredTransactions` rows.
- [x] 16.6 Run Vitest unit tests to verify Grand Total calculations and edit triggers (34/34 passed).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 17: SEC NAV Sync Optimization & Real-Time Date Up-to-Date Verification (`2026-11-12`)
- [x] 17.1 Alias Resolution in `worker.rs` and `handlers.rs` (BUG-HIGH-01):
  - Query `fund_aliases` before `funds` table so statement aliases (`tsp4-explorer`, `WP-SPEEDUP`, `SCBCHINA(A)`) resolve to correct SEC `proj_id`.
- [x] 17.2 Optimize `SyncService::sync_held_funds` in `worker.rs`:
  - Query `fund_aliases` and update NAV records accurately.
- [x] 17.3 Provide explicit user feedback in the UI showing the exact latest NAV date retrieved (e.g. `ข้อมูลล่าสุดถึง 2026-11-12`).
- [x] 17.4 Full regression verification: `cargo test`, `python test_harvester.py`, `npm test -- --run`, and `npm run build`.## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 18: Core Calculation Engine, Stock Asset Integration & Idempotency Hardening
- [x] 18.1 Same-day BUY before SELL ordering in `engine.rs` (BUG-HIGH-02).
- [x] 18.2 Integrate `stock_transactions` into `get_portfolio` (BUG-HIGH-03).
- [x] 18.3 Hardcode removal for `K-USA(UH)` and `M-MINVOL` in `engine.rs` (BUG-MED-01).
- [x] 18.4 Idempotency key collision protection for same-day DCA purchases (BUG-HIGH-04).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 19: SEC Transaction Price Alignment, Date Format & Edit Transaction UI/UX Pro Max
- [x] 19.1 Update `lookup_nav_for_date` in `backend/scripts/email_harvester.py` and `repository.rs` to use `sell_price` for BUY and `buy_price` for SELL from SEC history
- [x] 19.2 Remediate 9 `K-WPSPEEDUP` transactions in 2026 with true SEC `sell_price` (e.g. 2026-11-10 @ 10.1291) and recalculated units in `portfolio.db`
- [x] 19.3 Enforce global `yyyy-mm-dd` date formatting across `HoldingsTable.tsx` and all user-facing date displays
- [x] 19.4 Replace standard `<input type="date">` in `TransactionModal.tsx` with `NavDatePicker` with NAV trading day highlighting and auto-fill
- [x] 19.5 Suppress fund dropdown auto-popup when opening Edit Transaction modal (`showDropdown` only on user interaction)
- [x] 19.6 Redesign fund search dropdown in `TransactionModal.tsx` with high contrast, readable fonts, and prominent NAV chip (UI/UX Pro Max)
- [x] 19.7 Full regression verification: `cargo test` in backend, `npm test` in frontend, and `npm run build`## Slice 20: Database-Wide NAV Pricing & Share-Class Reconciliation
- [x] 20.1 Exhaustive Database Audit: Scanned all 600+ transactions and pending transactions in `portfolio.db` for price-to-amount discrepancies (`abs(units * unit_price - total_amount) > 0.05`).
- [x] 20.2 Pinpoint Share-Class Collision Root Cause: Identified that 44 transactions across SCB (`SCBS&P500E`), TTB (`ES-GF`, `ES-ASIA-A`, `KT-CSBOND-A`) had their `unit_price` corrupted by secondary share-class NAVs (SSF / dividend classes) from legacy SEC sync.
- [x] 20.3 Develop & Execute Automated Remediation (`backend/scripts/remediate_db.py`):
  - Created timestamped database backup (`portfolio.db.backup_*`).
  - Recalculated `unit_price = round(total_amount / units, 4)` for all 43 affected mutual fund rows in `transactions` and `pending_transactions`, aligning with exact SEC `sell_price` for their respective classes.
  - Corrected `KT-CSBOND-A` 2025-02-28 transaction `total_amount` to 650.00 THB.
  - Synchronized `pending_transactions` with `transactions` for 2026 `K-WPSPEEDUP` transactions.
- [x] 20.4 Zero Discrepancy Verification: Confirmed `After: 0 discrepant rows in transactions, 0 in pending_transactions`.
- [x] 20.5 Portfolio Holdings & API Verification: Verified `get_portfolio` calculations for all affected funds (`SCBS&P500E`, `ES-ASIA-A`, `ES-GF`, `KT-CSBOND-A`, `K-WPSPEEDUP`) with 100% cost-basis consistency.
- [x] 20.6 Full Test Suite Run: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean), and `python test_harvester.py` (20/20 passed).## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.
## Slice 21: Unit Calculation Standard (AIMC Truncate), Historical Date NAV Resolution & Smart Tri-Directional Transaction Calculator
- [x] 21.1 Reconcile K-WPSPEEDUP Total Units with App: Identified 0.0008 unit difference caused by standard `round()` vs AIMC standard truncate (`floor(amount / sell_price * 10000) / 10000`). Remediated 2026 transactions in `portfolio.db` to exact 23,843.7048 units.
- [x] 21.2 Fix Share-Class Collision in Month NAV Dates (`repository.rs`): Added `fund_abbr` filtering in `get_nav_dates_for_month` and guarded `sell_price = '0'` so SSF classes never overwrite retail E-class prices with 0.0000.
- [x] 21.3 Historical Date NAV Auto-Fill: Resolved `SCBS&P500E` on `2026-01-16` to exact SEC offer price `40.5673` (not latest 43.7866 or 0.0000).
- [x] 21.4 Real-Time Smart Tri-Directional Calculator in `TransactionModal.tsx`: Added dedicated `Total Amount (THB)` input field with real-time bidirectional reactivity with Units Allocated and Unit Price (NAV).
- [x] 21.5 On-Demand "ดึงราคา NAV" (Fetch NAV) Button: Added interactive button beside Unit Price (NAV) caption to pull historical NAV directly from database for the selected transaction date.
- [x] 21.6 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (34/34 passed), `npm run build` (clean in 826ms), `python test_harvester.py` (20/20 passed), and verified `/api/portfolio` total units.

## Slice 23: TransactionModal Save Failure Investigation, Form Validation Fix & Test Suite
- [x] 23.1 Root Cause Investigation: Identify HTML5 `required` constraint on `totalAmount` blocking form submission silently, and off-screen error banner.
- [x] 23.2 Form Validation Refactor: Add `noValidate` to form, remove `required` constraints, implement smart auto-calculation of units/amount in `handleSingleSubmit`.
- [x] 23.3 Dual Error Display: Add inline validation alert banner immediately above the Save Transaction button.
- [x] 23.4 Automated Test Suite: Create `frontend/src/test/TransactionModal.test.tsx` with 5 unit tests covering form submit, auto-calculation, validation, and edit mode.
- [x] 23.5 Verification: Run full test suite (`npm test`: 39/39 passed across 9 test files, `cargo test`: 13/13 passed, `npm run build`: clean in 811ms).

## Slice 24: Global State Synchronization, Toast Notification System & UI/UX Mutation Audit
- [x] 24.1 Toast Notification System: Create `frontend/src/lib/toast.tsx` (`ToastProvider`, `useToast()`) and wrap at root in `main.tsx`.
- [x] 24.2 Global Data Synchronization: Add `dataVersion` and `triggerDataRefresh` in `App.tsx`; pass `refreshTrigger` to `TransactionHistoryPage` so transaction records update immediately upon save without page exit.
- [x] 24.3 TransactionHistoryPage UX Overhaul: Replace browser `window.confirm` with custom confirmation modal for single deletion; add "+ Record Transaction" button inside History page.
- [x] 24.4 TransactionReviewModal Audit: Replace `window.confirm` calls with styled confirmation modal for Commit All and Delete Selected; add feedback toasts.
- [x] 24.5 Comprehensive Audit Across Components: Verify loading states, disabled buttons during submit, and feedback toasts across `TransactionModal`, `SettingsModal`, and `HoldingsTable`.
- [x] 24.6 Regression Testing: Create `TransactionHistoryPage.test.tsx` and `Toast.test.tsx`; full suite 43/43 tests passing, clean `npm run build`.

## Slice 25: Stock Transactions Integration, SCB Portfolio Reconciliation & Historical NAV Precision
- [x] 25.1 Stock Transactions Integration in Backend: Update `get_all_transactions`, `delete_transaction`, `delete_transactions_bulk`, and `update_transaction` in `backend/src/db/repository.rs` to fetch and mutate `stock_transactions` seamlessly.
- [x] 25.2 Search Funds Extension: Include tickers from `stock_prices` in `search_funds` query.
- [x] 25.3 Stock Display in Transaction History: Add `Stock` tag, `$XX.XX` USD price formatting, and THB total in `frontend/src/components/TransactionHistoryPage.tsx`. Verified search `NVDA` returns all 23 transactions.
- [x] 25.4 SCBS&P500E Transaction Reconciliation: Identified inverted units/price on `2025-07-29` (stored 37.7928 units @ 26.4600; true SEC offer price was 37.7928, correct units 26.4825). Fixed in DB, resulting in exact `1311.1370` units.
- [x] 25.5 SCBNDQ(E) Transaction Reconciliation: Identified fee net-amount deduction on `2025-11-17` (stored 68.1681; true gross investment was 68.1988). Fixed in DB, resulting in exact `3229.8970` units.
- [x] 25.6 Cost Basis & Brokerage Fee Alignment: Clarified that banks calculate cost basis on principal investment (`total_amount`). Updated `backend/src/domain/engine.rs` so `buy_cost = tx.total_amount.abs()`. Live portfolio metrics now match SCB Easy app 100%: Total MVal `109,961.30`, Total P/L `+14,961.30 (+15.75%)`.
- [x] 25.7 Unit Price Auto-Alignment in Modal: Updated `TransactionModal.tsx` to automatically query `getNavByDate` on edit mode and auto-align with official SEC offer price (`44.4663` instead of raw `44.4664`).
- [x] 25.8 Full Regression & Verification: `cargo test` (13/13 passed), `npm test` (43/43 passed across 11 test files), `npm run build` (clean in 789ms), and live API verification on port 8088.

## Slice 26: Stock Holdings De-duplication & Privacy Mode Masking Polish
- [x] 26.1 Backend Ghost Holdings Elimination: In `backend/src/api/handlers.rs` (`get_portfolio`), filtered transactions with `!t.id.starts_with("tx_stk_")` before passing to `CalculationEngine::calculate_portfolio`. Prevented stock transactions from being double-processed as mutual funds with missing NAVs and broken -96% P/L.
- [x] 26.2 Public Market Price Masking Correction: In `frontend/src/components/HoldingsTable.tsx` (`current_nav` column), removed `isPrivacyMode` check from stock price display. Aligned with mutual fund convention where market quotes and quote dates are public market data and remain visible.
- [x] 26.3 Avg Cost Privacy Masking Cleanup: In `HoldingsTable.tsx` (`avg_cost` column), unified privacy mode output to render a single clean `'******'` instead of two stacked `******` lines for stocks.
- [x] 26.4 Full Verification & Regression Testing:
  - Backend unit tests: `cargo test` passed 13/13.
  - Live API check: `/api/portfolio` returned exactly 7 stocks (NVDA, UNH, NVO, OVV, RELY, PRCT, DKNG), all with valid quote dates `(2026-11-13)` and accurate P/L percentages.
  - Frontend test suite: `npm test -- --run` passed 43/43 tests across 11 files.
  - Frontend production build: `npm run build` completed clean in 796ms.
  - Backend daemon restarted and running on port 8088.

## Slice 27: Git Remote Integration, Repository Hygiene & CI/CD Pipeline Setup
- [x] 27.1 Repository Hygiene & .gitignore Audit: Update `.gitignore` to strictly exclude `*.backup_*`, `backend/email_sync.log`, `backend/sync_progress.*`, `__pycache__`, and `scratch/`. Untracked cached runtime logs and pycache.
- [x] 27.2 Secrets & Credential Screening: Verified no secrets, passwords, or private keys are tracked in git. Updated `backend/.env.example` with clean placeholders.
- [x] 27.3 Atomic Commits Decomposition: Split changes into 5 clean, logical commits (backend core, frontend UI/toast, reconciliation & fix, test suite, documentation).
- [x] 27.4 Remote Repository Configuration: Bound origin to `https://github.com/noraseth-swu/fund-portfolio.git`.
- [x] 27.5 GitHub Actions CI Workflow Setup: Created `.github/workflows/ci.yml` with automated quality gates (`cargo test`, `npm test`, `npm run build`).
- [x] 27.6 Safe Push & Remote Verification: Pushed `main` to `origin/main` successfully.
- [x] 27.7 Anti-Slop Audit Report: Completed both DURING and AFTER checks with zero violations, documented in `anti-slop/audit-001-2026-11-16.md`.

## Slice 28: Transaction History Page Privacy Mode Masking
- [x] 28.1 Prop Threading in App.tsx: Pass `isPrivacyMode` state from `App.tsx` down to `TransactionHistoryPage.tsx`.
- [x] 28.2 Column Data Masking: In `TransactionHistoryPage.tsx`, mask sensitive personal financial columns with `******` when `isPrivacyMode` is true:
  - Units (`units`)
  - Total Amount (`total_amount` in THB and foreign currency)
  - Brokerage Fee (`fee`)
  - Table footer net invested and total fees
  - Real-time summary grand total cards (Buy, Sell, Net, Fee)
- [x] 28.3 Header Summary Masking: Mask the aggregated total amount in the header summary text ("X records shown (Total: ****** THB)") and bulk selection bar.
- [x] 28.4 Public Data Preservation: Ensure public market quotes (Effective NAV / Unit Price) and Transaction Dates remain visible, adhering to financial UI standards established in Slice 26.
- [x] 28.5 Automated Test Verification: Add unit test in `TransactionHistoryPage.test.tsx` verifying masking toggles correctly with `isPrivacyMode`.

## Slice 29: Hierarchical Calendar Zoom-Out (Month/Year Picker) in NavDatePicker
- [x] 29.1 Interactive Month/Year Header Button in `NavDatePicker.tsx`: Replace static text span with interactive clickable header toggling between views (`days` -> `months` -> `years`).
- [x] 29.2 Month-Selection Grid View: Implement 12-month grid (`ม.ค.` - `ธ.ค.` / `Jan` - `Dec`) allowing instant month jumping without clicking chevron arrows repeatedly.
- [x] 29.3 Year/Decade Selection Grid View: Implement 12-year decade grid (e.g. 2020 - 2031 / 2563 - 2574) with decade navigation `<` and `>` for quick multi-year historical navigation.
- [x] 29.4 Trading Day NAV Highlights Retention: Ensure that when returning to the day view from a month/year selection, the SEC NAV trading days are dynamically fetched and highlighted seamlessly.
- [x] 29.5 Universal Project-Wide Consistency: Verified that `TransactionModal.tsx` (Single), `BatchTransactionTable.tsx` (Batch), and `TransactionReviewModal.tsx` (Staged) automatically inherit this zoom-out behavior through the shared `NavDatePicker` component.
- [x] 29.6 Automated Unit Tests: Created `NavDatePicker.test.tsx` testing the zoom-out toggle, month selection, year navigation, and day selection (4/4 passed).

## Slice 30: Automated Rate-Paced Historical NAV Backfill from SEC API (Dating to 2023) (Completed)
- [x] 30.1 Two-Tier Backfill Prioritization Strategy:
  - Tier 1 (High Priority): 18 distinct portfolio funds with user transactions backfilled back to `2023-01-01` (or fund inception date).
  - Tier 2 (Standard Priority): 2,419 registered mutual funds from the `funds` master table backfilled incrementally.
- [x] 30.2 SEC Open API Rate Pacing & Quota Management:
  - Implemented adaptive pacing (2500ms delay per fund request) to strictly comply with SEC API rate limits.
  - Implemented exponential backoff and jitter on HTTP 429 (Too Many Requests) or HTTP 5xx errors.
- [x] 30.3 Resumable Checkpoint State Engine (`nav_backfill_progress` table):
  - Track `proj_id`, `status` (`PENDING`, `IN_PROGRESS`, `COMPLETED`, `FAILED`), `records_count`, `min_nav_date`, `max_nav_date`, `last_attempt_at`, and `updated_at`.
  - Ensures backfill worker resumes from the exact last successful fund across server restarts without re-querying completed funds.
- [x] 30.4 Fund Inception Date Guard:
  - Validates SEC API response boundary and handles empty/null responses safely without crashing.
- [x] 30.5 Zero-Duplicate UPSERT & Share-Class Engine:
  - Store fetched daily NAVs into `fund_nav_history` using SQLite `ON CONFLICT(proj_id, nav_date, fund_class_name) DO UPDATE SET nav = excluded.nav, sell_price = excluded.sell_price, buy_price = excluded.buy_price`.
  - Preserves multi-share-class granularity without overwrite collisions.
- [x] 30.6 Background Daemon & Observability Endpoint:
  - Provides backend background worker (`POST /api/nav/backfill/start`, `POST /api/nav/backfill/pause`, `GET /api/nav/backfill/status`).
  - Unit tests created in `backend/src/sync/backfill.rs` (17/17 cargo tests passing).
- [x] 30.7 Frontend Settings UI Integration:
  - Added dedicated Historical NAV Backfill Progress card in `SettingsModal.tsx` with live progress bar, percentage, active fund indicator, and pause/resume button.

## Phase 5: Automation, Observability & Infrastructure Deployment (Completed - Slices 31, 32, 33, 34, 35)

### Slice 31: Production Observability & Error Monitoring (Sentry Full-Stack Integration - Milestone 5.1)
- [x] 31.1 Sentry Configuration & Environment Schema:
  - Add `SENTRY_DSN` to `backend/.env.example` and `VITE_SENTRY_DSN` to `frontend/.env.example`.
  - Document strict PII scrubbing contract (strip bank account numbers, passwords, transaction monetary amounts, and balance figures).
- [x] 31.2 Rust Backend Sentry Integration:
  - Add `sentry` crate (with `tracing` or `actix-web` integration) to `backend/Cargo.toml`.
  - Conditional initialization in `backend/src/main.rs` (graceful no-op when `SENTRY_DSN` is empty/unset).
  - Implement panic hook and global error middleware capturing 500-level internal errors.
  - Implement `before_send` filter to redact sensitive transaction payloads and financial amounts before dispatch.
  - Sanitize environment names (trim surrounding quotes `"`/`'` from docker compose `.env`).
- [x] 31.3 React Frontend Sentry Integration:
  - Install `@sentry/react` in `frontend/package.json`.
  - Conditional initialization in `frontend/src/main.tsx` (active only when `VITE_SENTRY_DSN` is set).
  - Wrap top-level React tree in `<Sentry.ErrorBoundary>` with styled fallback UI.
  - Implement client-side `beforeSend` scrubbing to strip masked `******` fields and financial PII.
- [x] 31.4 Observability Health Check & Verification:
  - Add test endpoint `GET /api/debug/sentry-test` (exposing `event_id` and active `environment`) to verify exception capture.
  - Activated **GitHub Student Developer Pack** (Sponsored Team Plan with 50K errors/mo, valid through Nov 18, 2027).
  - Live production verification: Verified Event `294342eb7e264eba9af407838cc00c75` tagged with `production` on Sentry Dashboard.
  - Verify that running with empty DSN has zero startup delay, no network calls, and zero test suite disruptions (`cargo test`, `npm test`).

### Slice 32: Supply Chain Security, Dependabot & Automated CI Security Audits (Milestone 5.2)
- [x] 32.1 Dependabot Configuration (`.github/dependabot.yml`):
  - Configure automated weekly security updates for `cargo` (target: `/backend`, daily or weekly).
  - Configure automated weekly security updates for `npm` (target: `/frontend`, weekly).
  - Set PR limit, assignees, and conventional commit prefix conventions.
- [x] 32.2 CI Security Scanning Integration (`.github/workflows/ci.yml`):
  - Add `cargo-audit` step against the RustSec Advisory Database.
  - Add `npm audit --audit-level=high` step for frontend production dependencies.
  - Ensure security scanning runs non-blocking on pull requests or gates PRs appropriately.
- [x] 32.3 Local Baseline Vulnerability Audit:
  - Run `cargo audit` locally and resolve/ignore known benign crates if any.
  - Run `npm audit` locally and confirm zero high/critical vulnerabilities.

### Slice 33: Autonomous Daily NAV Sync Daemon & Ingestion Scheduler (Milestone 5.3)
- [x] 33.1 Homelab Background Scheduler Engine (`backend/src/cron`):
  - Implement lightweight, non-blocking asynchronous timer/scheduler in Rust using `tokio::time::interval` or `tokio-cron-scheduler`.
  - Default schedule: Daily at 20:30 ICT (13:30 UTC), configurable via `DAILY_NAV_SYNC_HOUR` / `DAILY_NAV_SYNC_MINUTE` in `.env`.
- [x] 33.2 Automated Closing NAV Synchronization:
  - Worker automatically triggers `trigger_nav_sync` for all active portfolio mutual funds.
  - Rate-limited and graceful: handles SEC API responses with adaptive backoff; records outcome without interrupting concurrent user requests.
- [x] 33.3 Sync Execution History & Status Endpoint (`scheduled_sync_logs` table):
  - Create SQLite table `scheduled_sync_logs` storing `id`, `sync_type`, `started_at`, `completed_at`, `status` (`SUCCESS`, `PARTIAL`, `FAILED`), `funds_updated`, `error_summary`.
  - Add endpoint `GET /api/cron/status` returning daemon health, last sync execution, and next scheduled trigger.
- [x] 33.4 Scheduler Resilience & Unit Tests:
  - Write unit tests in `backend/src/cron/tests.rs` verifying timer calculation, time zone alignment (ICT vs UTC), and error handling on network disconnect.

### Slice 34: Progressive Web App (PWA) & Mobile Cloudflare Tunnel Optimization (Milestone 5.5)
- [x] 34.1 Web App Manifest & Mobile Branding (`frontend/public`):
  - Generate standards-compliant PWA icons: `pwa-192x192.png`, `pwa-512x512.png`, `apple-touch-icon.png`, and `maskable-icon.png`.
  - Create `manifest.webmanifest` defining `name: "Fund Portfolio"`, `short_name: "Portfolio"`, `theme_color: "#4f46e5"`, `background_color: "#020617"`, `display: "standalone"`, `orientation: "any"`.
- [x] 34.2 Service Worker Integration (`vite-plugin-pwa`):
  - Install and configure `vite-plugin-pwa` with `registerType: 'autoUpdate'`.
  - Configure caching strategy for local static assets (CSS, JS, fonts, SVG icons) to enable instant mobile app launch via Cloudflare Tunnel.
- [x] 34.3 Mobile Viewport, Touch Ergonomics & Safe-Area Layout:
  - Add `viewport-fit=cover` in `index.html`.
  - Add CSS utility classes respecting notch and gesture bars (`env(safe-area-inset-top)`, `env(safe-area-inset-bottom)`).
  - Audit all interactive buttons, modal close triggers, and calendar day cells to guarantee minimum 44x44px touch targets per WCAG / `antislop-human` standards.
- [x] 34.4 Cloudflare Tunnel & Mobile Verification:
  - Verify PWA installability prompt in Chrome/Safari mobile emulation.
  - Verify zero layout breaking or horizontal scrolling down to 360px viewport width.

### Slice 35: Private Homelab Containerization & Cloudflare Zero Trust Deployment (Milestone 5.6)
- [x] 35.1 Multi-Stage Production Dockerfiles (`backend/Dockerfile`, `frontend/Dockerfile`, `frontend/nginx.conf`):
  - Multi-stage build for Rust Actix backend using `cargo-chef` for layer caching, creating minimal `debian:bookworm-slim` image with non-root `appuser`.
  - Multi-stage build for Vite React frontend + `nginx:alpine` gateway configured for SPA routing (`try_files`), reverse proxy to `/api/`, IPv6 binding `[::]:80`, and unbuffered SSE live logs.
  - Container health checks (`HEALTHCHECK CMD curl -f http://localhost:8088/api/health || exit 1`).
- [x] 35.2 Automated GitHub Actions CI/CD to GHCR (`.github/workflows/docker-publish.yml`):
  - Workflow to build and push multi-architecture containers to GitHub Container Registry (`ghcr.io/noraseth-swu/fund-portfolio-backend:latest` and `fund-portfolio-web:latest`).
  - Configured `COPY config ./config` in builder stages to ensure embedded JSON broker configurations compile successfully.
  - GitHub token permissions and caching strategy for swift automated image publication.
- [x] 35.3 Dockge-Native Compose Stack & Network Integration (`deploy/dockge/compose.yaml`):
  - Stack definition pulling GHCR images, configuring environment variables, and mapping persistent data directory `./data:/app/data`.
  - Host network/port mapping for Cloudflare Tunnel ingress routing (`http://192.168.31.171:8085`).
- [x] 35.4 SQLite Persistence, Safe File Permissions & Automated Backup Routine:
  - Persistent storage structure for `portfolio.db` and encrypted statements.
  - Resolved SQLite Error 14 (`unable to open database file`) with `chmod 777` permissions and container entrypoint script.
  - Migrated production database: verified live display of 1,150,609.17 THB across 28 holdings and 5 platforms.
  - Automated SQLite backup script (`deploy/scripts/backup-db.sh` & `.ps1`) utilizing `.backup` with 30-day retention rotation before daily 20:30 NAV sync.
- [x] 35.5 Homelab & Dockge Deployment Runbook (`docs/homelab-deployment.md`):
  - Complete guide for Dockge stack creation, `.env` template, and Cloudflare Zero Trust Dashboard Public Hostname mapping + Access OTP/SSO policy.
  - Live deployment verified at `https://fund-portfolio.unique-gistics.co.th` over HTTPS.

---

## Slice 36: Dynamic SEC Master & Price-Assisted Share-Class Resolution (Eliminating Static Dicts)

### Task 36.1: Normalized Project Identification Engine (Regex & Master Search)
**Description:** Implement dynamic project identification that cleans broker statement fund names (removing noise words like 'FUND', 'CLASS', 'กองทุนเปิด', punctuation, whitespace) and matches against SEC `funds` master table (`proj_abbr_name`, `proj_name_en`, `proj_name_th`, and base tickers) without relying on any hardcoded dictionary.
**Acceptance criteria:**
- [x] Broker strings such as "EASTSPRING GIS GLOBAL BOND FUND", "TISCO STRATEGIC FUND", "SCB S&P 500 INDEX FUND" reliably resolve to their SEC `proj_id` (`M0621_2553`, `M0011_2547`, `M0643_2555`).
- [x] No static lookup table is accessed for project matching.
**Verification:**
- [x] Tests pass: `cargo test --test price_assisted_resolution_test test_project_id_resolution_with_messy_broker_strings`
- [x] Manual check: verify resolution across diverse fund names from TTB, SCB, KBank statements.
**Dependencies:** None
**Files likely touched:**
- `backend/src/db/repository.rs`
- `backend/scripts/email_harvester.py`
**Estimated scope:** Medium (2-3 files)

### Task 36.2: Core Price-Assisted Share-Class Resolver
**Description:** Build the core algorithmic resolver that takes `proj_id`, `trans_date`, and transaction `unit_price` (or `total_amount / units`), retrieves all distinct `fund_class_name` daily NAV records from `fund_nav_history` on `trans_date`, and performs mathematical price matching ($|unit\_price - class\_price| < 0.005$).
**Acceptance criteria:**
- [x] Transactions with missing class suffixes (e.g. `ES-GF` @ 12.1120 on 2024-02-28) automatically resolve to `ES-GF-A` with 100% precision.
- [x] Transactions for multi-class funds (e.g. `TSF` @ 71.6857 on 2026-10-28) automatically resolve to `TSF-A`.
- [x] Single-class funds gracefully fall back to base project abbr or `'main'` without failure.
**Verification:**
- [x] Tests pass: `cargo test --test price_assisted_resolution_test test_price_assisted_share_class_resolution`
- [x] Manual check: verified against historical TTB confirmation notes.
**Dependencies:** Task 36.1
**Files likely touched:**
- `backend/src/db/repository.rs`
- `backend/src/domain/engine.rs`
- `backend/src/api/handlers.rs`
**Estimated scope:** Medium (3 files)

### Checkpoint: Dynamic Resolver Engine Foundation
- [x] Both Project Identification and Price Matching resolve accurately on database queries.
- [x] All backend tests pass clean (`cargo test` - 47/47 passed).

### Task 36.3: Heuristic Tiering Fallback & Off-Market Resolution
**Description:** Implement hierarchical tiering when exact price matching is impossible (e.g. transactions executed on non-trading days, holidays, or statement prices with embedded transaction fees).
**Acceptance criteria:**
- [x] Default ranking prioritizes: Tier 1 (Retail Accumulation Class `-A` / base) > Tier 2 (Dividend Class `-D`) > Tier 3 (Tax classes `SSF`/`RMF`/`ThaiESG`).
- [x] Tax classes (`SSF`, `RMF`, `ThaiESG`) are strictly barred from auto-resolution unless explicit tax keywords appear in the document text or account profile.
- [x] Assign confidence score (`EXACT_PRICE_MATCH`, `HEURISTIC_TIER_A`, `AMBIGUOUS_MULTI_CLASS`).
**Verification:**
- [x] Tests pass: `cargo test --test price_assisted_resolution_test test_heuristic_tiering_fallback_when_price_unavailable_or_holiday`
- [x] Manual check: simulate holiday transaction date with multiple share classes.
**Dependencies:** Task 36.2
**Files likely touched:**
- `backend/src/db/repository.rs`
- `backend/src/domain/engine.rs`
**Estimated scope:** Small (2 files)

### Task 36.4: Complete Deprecation & Removal of Static Dictionaries
**Description:** Completely eradicate hardcoded dictionary maps (`KNOWN_FUND_ALIASES` in `email_harvester.py`, manual static entries in `generate_aliases.py`, and legacy dicts). Re-route harvester and parser flows strictly through the dynamic SEC master and price resolver.
**Acceptance criteria:**
- [x] `KNOWN_FUND_ALIASES` dictionary removed from `backend/scripts/email_harvester.py`.
- [x] `generate_aliases.py` only extracts from official SEC PDFs and database, with zero manual hardcoded alias blocks.
- [x] Harvester successfully parses and imports statements for unseen funds without code changes.
**Verification:**
- [x] Tests pass: `python backend/scripts/test_harvester.py`
- [x] Manual check: `git grep "KNOWN_FUND_ALIASES"` returns zero occurrences in application logic.
**Dependencies:** Tasks 36.1, 36.2, 36.3
**Files likely touched:**
- `backend/scripts/email_harvester.py`
- `backend/scripts/generate_aliases.py`
- `backend/scripts/fund_aliases.json`
**Estimated scope:** Medium (3 files)

### Task 36.5: Interactive Multi-Class Review UX in Frontend
**Description:** Enhance `TransactionReviewModal.tsx` so that when a staged transaction has multiple candidate share classes or ambiguous confidence, the UI displays an interactive Share Class selector showing candidate classes alongside their actual NAV on `trans_date`.
**Acceptance criteria:**
- [x] User can view candidate classes (e.g. `ES-GF-A` vs `ES-GF-D`) and switch with a single click in the Staged Review table.
- [x] Selected class updates `fund_abbr` and recalculates staged metrics immediately.
**Verification:**
- [x] Tests pass: `npm run test` in `frontend` (`TransactionReviewModal.test.tsx`)
- [x] Build succeeds: `npm run build` in `frontend`
- [x] Manual check: open Review Modal and verify class dropdown for multi-class funds.
**Dependencies:** Task 36.3
**Files likely touched:**
- `frontend/src/components/TransactionReviewModal.tsx`
- `frontend/src/lib/types.ts`
**Estimated scope:** Small to Medium (2 files)

### Checkpoint: End-to-End System Integrity
- [x] All static dictionaries purged from codebase.
- [x] Dynamic resolution pipeline passes all tests across backend and frontend.
- [x] Staged import review UX allows intuitive user override when needed.

---

## Completed Polish & Backlog Enhancements
- [x] **Email Sync Reliability, Full TH/EN i18n Sweep & Enterprise CI/CD:**
  - เปลี่ยน `is_pid_alive` เป็น `/proc/{pid}/stat` + child reaper, ปิดช่องโหว่ status override (`failed: true`), sync Binary Envelope fields, และบังคับ Timezone `+7` (ICT)
  - เพิ่ม `cryptography>=42.0.0` สำหรับ AES PDF, ครอบ `try/except/finally` ใน `email_harvester.py`, และบังคับ Non-root `USER` ใน Dockerfiles
  - กวาด hardcode ภาษาไทยออกจาก UI 13 ไฟล์ + `translateBackendMessage` + Repo-wide Hardcoded Thai Guard (`70/70` Vitest tests)
  - ติดตั้ง Enterprise CI/CD (`cargo-audit`, `ruff`, `pip-audit`, `tsc -b`, `oxlint`, `Hadolint`, `Trivy`, `Semgrep`, `Gitleaks`, `CodeQL`, `Dependabot`)

---

## Slice 37: Thai Fund NAV Board & SEC Sync Optimization

- [x] **Task 37.1: Rolling 21-Day SEC NAV Sync Optimization** (Done — Commit `4c81908`)
  - `SecClient::get_nav_by_date_range`, `compute_rolling_sync_start_date`, `SyncService::sync_held_funds`, `sync_market_daily_nav`, และ on-demand `maybe_refresh_nav_from_sec` (`67/67` Rust tests)

- [x] **Task 37.2a: Twice-Daily Scheduler & Database Schema (`fund_metadata`, `fund_dividends`)**
  - เพิ่มรอบ Sync เช้า `10:15 ICT` ใน `DailyNavScheduler` (`backend/src/cron/scheduler.rs`) คู่กับ `20:30 ICT`
  - สร้างตาราง `fund_metadata` (รวม `theme`, `region`, `master_fund_group_id`, `effective_fx_hedge`, `policy_text`) และ `fund_dividends` ใน `backend/src/db/mod.rs`

- [x] **Task 37.2b: `thai-fund-nav` Fast Bulk Backfill & Enrichment Engine (`backend/src/sync/market.rs`)**
  - ดึง `data/daily/*.json` (`1Y` | `3Y` | `ALL` ตั้งแต่ 2016) ผ่าน GitHub Trees API (หลีกเลี่ยง 404 วันหยุด)
  - ดึง `funds.json`, `factsheet.json` (incremental cache), `factsheet_links.json`, `dividends.json`
  - Implement Master Fund Grouping (`master_key`, `group_masters`), `hedge_of`, Theme & Region `classify()`, Fuzzy `match_class()`, HTML `plain()`, และ Total Return calculation

- [x] **Task 37.3: Market Explorer REST APIs (`/api/market/*`)**
  - `GET /api/market/funds` (filter: search, category, theme, region, AMC, FX hedge, SSF/RMF/ThaiESG, dividend, held_only; sort & pagination)
  - `GET /api/market/funds/:proj_id` (metadata, share classes, NAV/Total-Return series, dividends, master_fund_peers, user_holding)
  - `POST /api/market/sync` & `POST /api/market/backfill` + `GET /api/market/backfill/status`

- [x] **Task 37.4: Frontend "Fund Explorer / NAV Board" (`FundExplorerPage.tsx` & `FundDetailModal.tsx`)**
  - เพิ่มแท็บ `Fund Explorer` บน Navbar (`App.tsx`) พร้อมระบบค้นหา/กรอง/เรียงลำดับ และ Concentration Warning
  - สร้าง `FundDetailModal.tsx` (กราฟ NAV + Total Return toggle, Share Classes, Master Fund Peers, Dividends & Fees, Factsheet PDF, และปุ่ม `+ Buy` pre-fill `TransactionModal`)
  - ครบ TH/EN 100% ผ่าน Repo-wide Thai Guard + component tests

---

## Slice 38: Payroll Tax Ledger Integrity Fixes (จาก Code Review commit `4034d81`, 2026-12-06)

> พบจากการรีวิวตารางบัญชีเงินเดือนใน `frontend/src/components/PayrollTaxPage.tsx` ทั้ง 3 ข้อเป็นบั๊กเดิม (pre-existing) ไม่ได้เกิดจาก commit `4034d81` ซึ่งเปลี่ยนแค่สีตัวอักษร

- [x] **Task 38.1: แก้เดือน (pay_month) ในแถวที่มีอยู่แล้วได้แถวซ้ำ → ภาษีทั้งปีถูกนับซ้ำ** (Priority: High)
  - **Issue:** ปุ่ม Edit (`PayrollTaxPage.tsx:761`) ส่ง draft ที่ไม่มี `id` ให้ `handleSaveDraft` ส่วน backend upsert ด้วย `ON CONFLICT(user_id, pay_month)` (`backend/src/api/payroll_tax.rs:1026`) เมื่อเปลี่ยนเดือนจึงได้แถวใหม่ ส่วนแถวเดือนเดิมยังอยู่
  - **ตัวอย่าง:** แถว `2026-03` → Edit → เปลี่ยนเป็น `2026-04` → Save → มีทั้ง `2026-03` และ `2026-04` ในยอดเดียวกัน รายได้และภาษีหัก ณ ที่จ่ายรวมทั้งปีเกินจริง
  - **Solution:** เก็บ `id` และ `pay_month` เดิมไว้ใน draft ตอนกด Edit แล้วเลือกทางใดทางหนึ่ง:
    - (แนะนำ) เพิ่ม endpoint `PUT /api/payroll/records/:id` ที่อัปเดตตาม `id` และคืน 409 ถ้าเดือนใหม่ชนกับแถวอื่นที่มีอยู่
    - หรือฝั่ง frontend: ถ้าเดือนเปลี่ยน ให้ลบแถวเดิมหลังบันทึกแถวใหม่สำเร็จ
  - **Verification:** เพิ่มเทส Rust สำหรับการอัปเดตตาม `id` / กรณีเดือนชน และเทส Vitest ว่าแก้เดือนแล้วจำนวนแถวไม่เพิ่ม

- [x] **Task 38.2: ปุ่มลบรายการเงินเดือนลบถาวรทันทีโดยไม่ยืนยัน** (Priority: Medium)
  - **Issue:** ปุ่มถังขยะ (`PayrollTaxPage.tsx:786`, `onClick={() => handleDeleteRecord(r.id)}`) อยู่ติดกับปุ่ม Edit กดพลาดครั้งเดียวข้อมูลเดือนนั้นหายทันทีและกู้คืนไม่ได้
  - **Solution:** ใช้ Confirm Modal ที่มีอยู่แล้วในระบบ (Global Toast & Confirm Modals จาก Slice 24) ก่อนเรียก `deletePayrollRecord` พร้อมข้อความ TH/EN ใน `frontend/src/lib/i18n.tsx`
  - **Verification:** เทส Vitest ว่ากดลบแล้ว `deletePayrollRecord` ยังไม่ถูกเรียกจนกว่าจะกดยืนยัน

- [x] **Task 38.3: แก้ไขแถวที่มาจาก slip PDF แล้ว `source_type` กลายเป็น `MANUAL`** (Priority: Low)
  - **Issue:** การบันทึกจาก inline editor ส่ง `sourceType: 'MANUAL'` ตายตัว (`PayrollTaxPage.tsx:705`) ข้อมูลว่าแถวนั้นมาจาก PDF จึงหายไป
  - **Solution:** เก็บ `source_type` เดิมไว้ใน draft ตอนกด Edit แล้วส่งค่านั้นตอนบันทึก (ใช้ `MANUAL` เฉพาะแถวที่สร้างใหม่ด้วยมือ)
  - **Verification:** เทส Vitest ว่าแก้แถว PDF แล้ว payload ยังส่ง `source_type` เดิม

- [x] **Checkpoint:** รันทั้ง `cargo test` และ `npm test -- --run` ผ่าน

---

## Slice 39: Security Hardening & Financial Calculation Correctness (จาก Full-Project Code Review, 2026-12-06)

> ผลจาก `/code-review` ทั้ง project ทุกข้อยังไม่ได้ผ่านขั้นยืนยันซ้ำ ให้ reproduce ก่อนแก้ทุกครั้ง ลำดับ: 39.1 → 39.4 ก่อน เพราะ 39.1 เป็นช่องโหว่ที่เปิดอยู่บนอินเทอร์เน็ตผ่าน Cloudflare Tunnel

### 🔴 Critical

- [x] **Task 39.1: Authentication bypass — สวมรอยผู้ใช้คนอื่นได้** (`backend/src/api/auth.rs:26`)
  - **Issue:** backend เชื่อ header `X-User-Id` จาก client โดยตรง, Bearer JWT แค่ถอด base64 เอา `sub` โดยไม่ตรวจ signature/`exp`/`iss` และถ้าไม่มี header จะตกเป็น `default_user` ประกอบกับ server bind `0.0.0.0` และ CORS `Any` (`api/mod.rs:26`, `main.rs:142`)
  - **ผลกระทบ:** `curl -H 'X-User-Id: user_abc' .../api/portfolio` หรือ JWT ปลอม → อ่าน/แก้/ลบพอร์ต ธุรกรรม และ settings (Gmail app password, วันเกิด, เลขบัตร 5 ตัวท้าย) ของผู้ใช้อื่นได้
  - **Solution:** ตรวจ JWT ด้วย JWKS ของ Clerk (signature, `exp`, `iss`, `azp`) ตัด `X-User-Id` และ fallback `default_user` ออกใน production (เปิดเฉพาะเมื่อตั้ง env dev ชัดเจน) จำกัด CORS เป็น origin ของแอป
  - **Interim:** เปิด Cloudflare Access บังหน้าโดเมนจนกว่าจะแก้เสร็จ
  - **Verification:** เทส Rust: header `X-User-Id` อย่างเดียว → 401, JWT ลายเซ็นผิด → 401, JWT หมดอายุ → 401, ไม่มี header → 401

- [x] **Task 39.2: หุ้นสหรัฐฯ ที่ ticker ขึ้นต้นด้วย M ถูกจัดเป็นกองทุน** (`backend/src/domain/engine.rs:59`)
  - **Issue:** `is_stock_asset` มีเงื่อนไข `(!p_upper.starts_with('M') || p_upper == "MSFT")` ซึ่งตั้งไว้กัน proj_id ของ SEC แต่ตัด ticker จริง (META, MU, MA, MRVL) ทิ้งด้วย
  - **ผลกระทบ:** META 1 หุ้น $600 ต้นทุน 20,400 บาท → ไม่มี `implied_fx` ใช้ราคา USD เป็น NAV บาท → มูลค่า 600 บาท P/L -97% และ asset_type เป็น FUND
  - **Solution:** แยกด้วยรูปแบบ proj_id ของ SEC (เช่น `^M\d{4}_\d{4}$`) หรือเช็คว่ามีในตาราง funds แทนการดูตัวอักษรแรก
  - **Verification:** unit test `is_stock_asset` กับ META, MU, MA, MSFT (true) และ proj_id SEC (false)

- [x] **Task 39.3: รายการขาย (SELL) คิดค่าธรรมเนียมผิดทิศ → Realized P/L สูงเกินจริง** (`frontend/src/components/TransactionModal.tsx`)
  - **Issue:** ฟอร์มใช้สูตรฝั่งซื้อกับทุกประเภท (`total = units*price + fee`, `units = (amount - fee)/price`) แต่ `engine.rs:144` คิดยอดขายสุทธิเป็น `total_amount - fee` ค่าธรรมเนียมจึงหักล้างกันเอง
  - **ผลกระทบ:** ขาย 100 หน่วย NAV 10 fee 50 ทุน 9 → ได้ Realized P/L +100 แทน +50
  - **Solution:** ถ้า SELL ใช้ `total = units*price - fee` และ `units = (amount + fee)/price` และเขียนความหมายของ `total_amount` ให้ตรงกันทั้ง frontend และ engine (ตรวจ BatchTransactionTable ด้วย)
  - **Phase A Note:** แก้ fallback/Golden Rule ฝั่ง backend (`handlers.rs`, `repository.rs`), `email_harvester.py`, CSV/Review queue, `transactionMath.ts` (clamp negative fee), และ `sell_net_proceeds_v1` (แปลงเฉพาะ `units*price + fee` โดยคง `:dup:` และตรวจ UNIQUE collision) แล้ว; **ยังค้าง:** (1) `TransactionModal.tsx:480` ยอดรวมในฟอร์ม SELL (Phase B), (2) ตรวจแถว `SELL` กำกวม (`stored_total == units*price` ที่มี `fee > 0`) ที่ migration ข้ามไว้จาก warning log, (3) **สำรอง `portfolio.db` บน homelab ก่อน deploy**
  - **Verification:** Vitest สูตรคำนวณ SELL ทั้งสามทิศทาง + Rust test Realized P/L กรณีมีค่าธรรมเนียม + ทดสอบ `:dup:` และ Golden Rule ใน Review queue

- [x] **Task 39.4: รายการซ้ำถูกทิ้งเงียบๆ แต่ UI ขึ้นว่าบันทึกสำเร็จ** (`backend/src/api/handlers.rs:400`)
  - **Issue:** `create_transaction` ตอบ 201 พร้อม `inserted:false` เมื่อ idempotency_key ชน (key = user, platform, fund, date, type, units, amount, note) แต่ `createTransaction` ใน `lib/api.ts` และ `TransactionModal.tsx:340` ไม่ดู `inserted`
  - **ผลกระทบ:** DCA กองเดียวกัน 1,000 บาทสองครั้งในวันเดียว → ครั้งที่สองหาย พอร์ตขาด 1,000 บาท
  - **Solution:** ตอบ 409 หรือให้ frontend เช็ค `inserted` แล้วถามผู้ใช้ว่า "พบรายการซ้ำ ต้องการบันทึกเพิ่มหรือไม่" (กรณียืนยันให้ใส่ตัวแยก เช่น sequence ลง key) และแก้ return type ของ `createTransaction` ให้ตรงกับ `{success, inserted, transaction}`
  - **Verification:** Rust test สร้างรายการเหมือนกันสองครั้ง + Vitest ว่าแสดงข้อความรายการซ้ำ

### 🟠 High

- [x] **Task 39.5: ประเภทรายการที่ไม่รู้จักถูกนับเป็น BUY** (`backend/src/domain/models.rs:67`)
  - **Issue:** `TransactionType::from_str` คืน `Buy` เป็นค่า default และ `commit_pending_transactions` (`db/repository.rs` ~2190) ใส่ `trans_type` ดิบลงตารางโดยไม่ validate
  - **ผลกระทบ:** Gemini/CSV ส่ง `REDEMPTION` หรือ `SWITCH OUT` → หน่วยและต้นทุนเพิ่มแทนที่จะลด
  - **Solution:** ให้ `from_str` คืน `Result` แล้ว reject ค่าที่ไม่รู้จักทั้งตอนสร้าง/แก้ pending และตอน commit พร้อม map คำพ้อง (`REDEMPTION`, `RED`, `SWITCH OUT`, `SWO` → SELL; `SUBSCRIPTION`, `SWITCH IN`, `SWI` → BUY)

- [x] **Task 39.6: ค่าลับถูกส่งให้ Python harvester ทาง command-line** (`backend/src/api/handlers.rs:1338`, ~1049, ~1713)
  - **Issue:** Gmail app password, Gemini API key, วันเกิด และเลขบัตร 5 ตัวท้ายอยู่ใน argv ของ `start_email_sync`, `sync_email_statements`, `test_email_connection` ดูได้ด้วย `ps -ef` หรือ `/proc/<pid>/cmdline`
  - **Solution:** ส่งผ่าน env var ของ child process หรือเขียนเป็น JSON ลง stdin แล้วปรับ `email_harvester.py` ให้อ่านจากช่องทางนั้น

- [x] **Task 39.7: endpoint Email Sync ไม่แยกตามผู้ใช้** (`backend/src/api/handlers.rs`, `backend/src/db/mod.rs`, `backend/scripts/email_harvester.py`)
  - **Phase A Note:** ปรับ `processed_emails` / `processed_attachments` เป็น Composite PK `(user_id, message_id/file_hash)` พร้อม single-user `'default_user'` backfill และใส่ `user_id` ในทุก insert ของ harvester แล้ว
  - **Issue:** `cancel_email_sync`, `get_email_sync_status`, `list_cached_emails`, `delete_cached_email`, `update_email_brokers`, `reset_email_brokers` รับ `_auth` แต่ไม่ใช้ ใช้ PID, `sync_progress` และ `email_sync.log` แบบ global และ query `processed_emails` ไม่มี `WHERE user_id = ?`
  - **ผลกระทบ:** ผู้ใช้ B ยกเลิกการสแกนของ A ได้ และเห็นหัวเรื่องอีเมลการเงินของทุกคน
  - **Solution:** เก็บ PID, progress และ log แยกตาม `user_id` และเพิ่มเงื่อนไข `user_id` ในทุก query ของ cache

- [x] **Task 39.8: วันที่เริ่มต้นในฟอร์มเป็น UTC → ก่อน 07:00 น. ได้วันที่ของเมื่อวาน**
  - **Issue:** ใช้ `new Date().toISOString().split('T')[0]` ที่ `TransactionModal.tsx` บรรทัด 43, 58, 86, 118, 130, `BatchTransactionTable.tsx:44`, `TransactionReviewModal.tsx:244, 606`
  - **Solution:** สร้าง helper `todayLocalISO()` ใน `lib/` (เช่น `toLocaleDateString('sv-SE')`) แล้วใช้แทนทุกจุด
  - **Verification:** Vitest ด้วย fake timer ตั้งเวลา 06:30 ICT

- [x] **Task 39.9: Thai ESGX ปี 2025 ถูกรวมเพดานกับ Thai ESG** (`frontend/src/lib/thaiPit.ts:138`, `backend/src/api/payroll_tax.rs:532`)
  - **Issue:** ESGX มีวงเงินแยก (เงินใหม่ 300,000 และวงเงินสับเปลี่ยนจาก LTF) แต่ระบบรวมเข้า cap 30%/300,000 ของ Thai ESG
  - **ผลกระทบ:** ซื้อ Thai ESG 300,000 + ESGX 300,000 → ได้ลดหย่อนรวม 300,000 แทน 600,000 ภาษีสูงเกินจริงราว 90,000 บาท (ที่อัตรา 30%)
  - **Solution:** เพิ่ม cap ของ `thai_esgx` แยกใน `TaxYearRules` ทั้ง Rust และ TS แล้วไม่นำไปรวมกับ `thai_esg_amount` (ยืนยันเงื่อนไขกับประกาศกรมสรรพากรก่อน)

- [x] **Task 39.10: PVD ส่วนเกิน 10,000 บาทยังไม่มีเพดาน 15% ของค่าจ้าง** (`backend/src/api/payroll_tax.rs`)
  - **Solution:** จำกัดส่วนยกเว้นที่ `min(pvd_total - 10,000, 15% ของค่าจ้าง)` และรวมกับกลุ่มเกษียณ 500,000 ตามเดิม

- [x] **Task 39.11: `update_transaction` อาจได้ 500 และไม่ resolve share class** (`backend/src/api/handlers.rs`)
  - **Issue:** คำนวณ idempotency_key ใหม่ตอนแก้ไขแล้วอาจชน UNIQUE กับรายการอื่น และไม่ resolve `proj_id`/share class เหมือนตอน insert
  - **Solution:** ตอบ 409 พร้อมข้อความเมื่อชน และเรียก resolver ตัวเดียวกับ path insert

### ⚪ Rule compliance

- [ ] **Task 39.12: การคำนวณภาษีใช้ `f64`** (`backend/src/api/payroll_tax.rs:444` ทั้งไฟล์)
  - **Issue:** ผิดกฎ Financial Precision ใน CLAUDE.md (ห้ามใช้ `f64` กับเงิน)
  - **Solution:** ย้าย struct และฟังก์ชัน compute ไปใช้ `rust_decimal::Decimal` (ทำพร้อม 39.9/39.10 เพื่อลดงานซ้ำ)

- [ ] **Checkpoint:** รันทั้ง `cargo test` และ `npm test -- --run` ผ่าน + ทดสอบ 39.1 กับโดเมน production หลัง deploy

---

## Slice 40: UI/UX & Accessibility Overhaul (จาก Full-Project UI/UX Review, 2026-12-06)

> ผลจากการรีวิวโค้ดฝั่ง frontend (ยังไม่ได้ทดสอบในเบราว์เซอร์จริง) แนะนำให้ทำ 40.1 (Modal กลาง) ก่อน เพราะแก้ปัญหาซ้ำได้ทั้ง 12 modal

### A. ปัญหาร่วมทั้งแอป

- [ ] **Task 40.1: คอมโพเนนต์ `<Modal>` กลาง (keyboard & a11y)**
  - **Issue:** 12 modal กด Esc ปิดไม่ได้, Tab หลุดไปหน้าหลัง (ไม่มี focus trap), มีแค่ `FundDetailModal` ที่ใส่ `role="dialog"`/`aria-modal`, และหน้าหลังยังเลื่อนได้
  - **Solution:** สร้าง `components/ui/Modal.tsx` (Esc ปิด, focus trap, คืนโฟกัสเมื่อปิด, `role="dialog"`, `aria-labelledby`, ล็อก scroll ของ body, ถามยืนยันถ้ามีข้อมูลที่ยังไม่บันทึก) แล้วย้าย modal ทั้งหมดมาใช้

- [ ] **Task 40.2: มาตรฐานการลบ / การยืนยัน**
  - **Issue:** `TransactionHistoryModal.tsx:38` ใช้ `confirm()` และใช้ `alert()` อีก 3 จุด (`TransactionHistoryModal.tsx:46`, `SyncCacheManagerModal.tsx:143, 156`) ส่วน `TransactionReviewModal.tsx:1238` ลบรายการทันทีโดยไม่ถาม (หน้าภาษีอยู่ใน 38.2 แล้ว)
  - **Solution:** สร้าง `useConfirm()` จากกล่องยืนยันของ `TransactionHistoryPage.tsx:932` แทน `confirm()` ทั้งหมด และเปลี่ยน `alert()` เป็น toast

- [ ] **Task 40.3: ขนาดตัวอักษรขั้นต่ำ**
  - **Issue:** ใช้ `text-[8px]`–`text-[10px]` 68 จุด (มากสุด `TransactionReviewModal` 16, `HoldingsTable` 9) ภาษาไทยอ่านยาก
  - **Solution:** ขั้นต่ำ 12px (`text-xs`) สำหรับเนื้อหา และ 11px เฉพาะ badge

- [ ] **Task 40.4: Focus indicator**
  - **Issue:** `outline-none` 34 จุดแต่มี `focus-visible` แค่ 1 จุด ผู้ใช้คีย์บอร์ดไม่เห็นโฟกัส
  - **Solution:** เพิ่ม style กลาง `focus-visible:ring-2 focus-visible:ring-indigo-500` ให้ปุ่มและ input ทุกตัว

- [ ] **Task 40.5: ขนาดพื้นที่กดของปุ่มไอคอน**
  - **Issue:** ปุ่มไอคอนบน header และปุ่ม Edit/Delete ในตารางราว 22–26px ต่ำกว่า 44px ที่ Milestone 5.5 ระบุ
  - **Solution:** ขยายพื้นที่กดเป็นอย่างน้อย 44×44px บนจอสัมผัส (ไอคอนคงขนาดเดิมได้)

- [ ] **Task 40.6: ข้อความที่ยังไม่ผ่าน i18n**
  - **Issue:** error fallback ภาษาอังกฤษ (`'Failed to ...'`) 29 จุด, `aria-label="Toggle Theme"` และ `Syncing` ใน `App.tsx:447, 469`, `aria-label` `Edit/Delete ${month}` ใน `PayrollTaxPage.tsx`
  - **Solution:** ย้ายเข้า `lib/i18n.tsx` ทั้ง TH/EN และขยาย Repo-wide Thai Guard test ให้จับ English literal ใน `aria-label` และ toast ด้วย

- [ ] **Task 40.7: ระบบธีมสว่างที่เขียน CSS ทับ**
  - **Issue:** หลาย modal ใช้ `bg-slate-900`/`border-slate-800` โดยไม่มี `dark:` (เช่น `TransactionModal.tsx:470`, `CsvImportModal.tsx:517`) แล้วพึ่ง `html.light .bg-slate-900` ใน `index.css` คลาสใหม่ที่ลืมใส่ใน CSS จะพังเฉพาะธีมสว่าง ไม่ตรงกฎ Dark/Light ใน CLAUDE.md
  - **Solution:** ย้ายไปใช้คู่ `bg-white dark:bg-slate-900` ทีละคอมโพเนนต์ แล้วลบ override ใน `index.css` ออกเมื่อครบ

- [ ] **Task 40.8: เคารพ `prefers-reduced-motion`**
  - **Issue:** ปุ่ม "รอตรวจทาน" และปุ่มสถานะสแกนอีเมลใน `App.tsx:428, 440` ใช้ `animate-pulse` ตลอดเวลา
  - **Solution:** ใช้ badge จุดสีแทนการกะพริบทั้งปุ่ม และใส่ `motion-safe:` ให้ animation ทั้งหมด

### B. Navigation & Dashboard (`App.tsx`)

- [x] **Task 40.9: เก็บหน้าปัจจุบันใน URL**
  - **Issue:** `activeView` เป็น state อย่างเดียว refresh แล้วกลับ dashboard, ปุ่ม Back / ปัดย้อนกลับใน PWA หลุดออกจากแอป, แชร์ลิงก์ตรงไปหน้าใดหน้าหนึ่งไม่ได้
  - **Solution:** ใช้ hash route (`#/history`, `#/explorer`, `#/payroll`) หรือ router ที่รองรับ `history.pushState`

- [ ] **Task 40.10: Header บนมือถือ**
  - **Issue:** แท็บ 4 แท็บแสดงข้อความตลอด (`App.tsx:310`) + ปุ่มด้านขวา 8 ปุ่ม ล้น/แน่นบนจอแคบ
  - **Solution:** ซ่อนข้อความแท็บบน `< sm` (ไอคอน + `aria-label`) หรือย้ายเป็น bottom tab bar บนมือถือ และรวมปุ่มรอง (theme, ภาษา, settings) เป็นเมนูเดียว

- [ ] **Task 40.11: Semantic ของ nav และการ์ดแพลตฟอร์ม**
  - **Issue:** การ์ดแพลตฟอร์มเป็น `<div onClick>` (`App.tsx:592`) กด Tab ไม่ถึงและไม่บอกสถานะที่เลือก แท็บ nav ไม่มี `aria-current`
  - **Solution:** เปลี่ยนการ์ดเป็น `<button aria-pressed>` และใส่ `aria-current="page"` ให้แท็บที่เลือก

### C. แต่ละหน้า

- [x] **Task 40.12: Review Queue ไม่ควรเลือกทุกรายการไว้ก่อน** (`TransactionReviewModal.tsx:257`)
  - **Issue:** เปิดมาแล้วเลือกทุกรายการ ผู้ใช้กด Commit ได้โดยไม่ตรวจ ขัดกับเจตนา Staged Import
  - **Solution:** เลือกไว้เฉพาะ `match_confidence = EXACT` ส่วน `FUZZY`/`NONE` ให้ผู้ใช้เลือกเอง พร้อมแสดงจำนวนที่ยังไม่ได้ตรวจ

- [x] **Task 40.13: Fund Explorer ตัวเลือก "ทั้งหมด" ดึง 20,000 แถว** (`FundExplorerPage.tsx:150`)
  - **Solution:** ตัดตัวเลือก "ทั้งหมด" หรือใช้ virtualized list (เช่น `@tanstack/react-virtual`)

- [x] **Task 40.14: หน้าประวัติไม่มีการแบ่งหน้า** (`TransactionHistoryPage.tsx`)
  - **Solution:** แบ่งหน้าหรือ virtualize เมื่อรายการเกินราว 200 แถว (คงยอดรวมตามตัวกรองไว้ตามเดิม)

### D. หน้าภาษีเงินเดือน (`PayrollTaxPage.tsx`) — เสริมจาก Slice 38

- [x] **Task 40.15: ตารางกระพริบและยิง API ทุกครั้งที่พิมพ์โบนัส**
  - **Issue:** `expectedBonus`/`forecastEnabled` อยู่ใน deps ของ `loadAll` (บรรทัด 154) และ loading แทนที่ตารางทั้งก้อน (บรรทัด 720)
  - **Solution:** debounce ช่องโบนัส, โหลดเฉพาะ tax summary ไม่ต้องโหลดตารางใหม่, ระหว่างโหลดแสดงข้อมูลเดิม

- [ ] **Task 40.16: checkbox "ประมาณการครบ 12 เดือน" สองอันทำงานคนละแบบ**
  - **Issue:** อันบน header (บรรทัด 584) บันทึกลงเซิร์ฟเวอร์ทันทีและส่งค่าลดหย่อนที่ยังไม่ได้บันทึกไปด้วยเงียบๆ อันในกล่องพยากรณ์ (บรรทัด 844) เปลี่ยนแค่หน้าจอ
  - **Solution:** รวมเหลืออันเดียว หรือแยกชื่อให้ชัด และไม่ส่งค่าลดหย่อนที่ยังไม่บันทึกไปพร้อมกัน

- [x] **Task 40.17: พื้นที่อัปโหลดสลิปลากไฟล์มาวางไม่ได้และกด Tab ไม่ถึง** (บรรทัด 610)
  - **Solution:** เพิ่ม `onDragOver`/`onDrop` (พร้อม highlight ตอนลากผ่าน) และเปลี่ยนเป็น `<button>` หรือใส่ `role="button"`, `tabIndex={0}`, `onKeyDown`

- [ ] **Task 40.18: ฟอร์มเพิ่ม/แก้ไขรายการเดือน**
  - **Issue:** ใช้หัวข้อ "ตรวจสอบตัวเลขที่สแกนได้" ทั้งตอนเพิ่มเองและแก้ไข, กด Edit แถวอื่นแล้วทับข้อมูลที่พิมพ์ค้างโดยไม่เตือน, ฟอร์มโผล่เหนือตารางโดยไม่เลื่อนจอไปให้
  - **Solution:** แยกหัวข้อ "เพิ่มรายการ" / "แก้ไขเดือน YYYY-MM", ถามก่อนทับ draft, `scrollIntoView` + โฟกัสช่องแรก

- [x] **Task 40.19: ช่องเดือนเป็นข้อความอิสระ** (บรรทัด 1245)
  - **Solution:** ใช้ `<input type="month">` หรือ dropdown 12 เดือนที่ผูกกับปีภาษี

- [ ] **Task 40.20: ปุ่มบันทึกไม่มีสถานะกำลังบันทึก** (บรรทัด 674, 705, 914)
  - **Solution:** ใส่ `disabled` + spinner ระหว่างบันทึก และสไตล์ `disabled:opacity-50`

- [x] **Task 40.21: ปีภาษีฮาร์ดโค้ด** (บรรทัด 92, 576–578)
  - **Solution:** คำนวณค่าเริ่มต้นและตัวเลือกจากปีปัจจุบัน (ปีนี้ย้อนหลัง 2–3 ปี)

- [ ] **Task 40.22: `CommaNumberInput` ตัดค่าเกินเพดานเงียบๆ** (`CommaNumberInput.tsx`)
  - **Issue:** พิมพ์ 50,000 เมื่อเพดาน 30,000 ช่องยังแสดง 50000 แต่ใช้ 30,000 คำนวณจนกว่าจะ blur
  - **Solution:** แสดงค่าที่ถูกตัดทันที หรือแสดงข้อความ "สูงสุด 30,000" ใต้ช่อง

- [ ] **Task 40.23: แก้ค่าลดหย่อนได้สองที่**
  - **Issue:** ช่องแก้ค่าลดหย่อนในการ์ดสรุปภาษี และฟอร์ม ภ.ง.ด.90/91 แก้ `profileDraft` ชุดเดียวกัน
  - **Solution:** เหลือที่เดียว (ฟอร์ม ภ.ง.ด.) และให้ปุ่มในการ์ดสรุปเลื่อนไปที่ฟอร์มนั้น

- [ ] **Task 40.24: Polish หน้าภาษีอื่นๆ**
  - ชื่อช่องค่าลดหย่อนถูก `truncate` โดยไม่มี `title` (บรรทัด 894)
  - ตาราง 10 คอลัมน์บนมือถือ: ตรึงคอลัมน์เดือนและปุ่ม หรือแสดงเป็นการ์ดบนจอเล็ก
  - privacy mode ยังแสดงตัวเลขในช่องกรอก what-if และช่องค่าลดหย่อน
  - ปุ่ม X ปิดกล่อง (บรรทัด 657, 693) ไม่มี `aria-label` และไม่มีสี hover ในธีมมืด

- [ ] **Checkpoint:** `npm test -- --run` ผ่าน + ตรวจด้วยคีย์บอร์ดอย่างเดียว (Tab/Esc/Enter) ทุกหน้า + ตรวจบนจอ 375px ทั้งธีมสว่างและมืด

---

## Urgent Hotfix: Review Fixes หลัง commit `b5dd853` (2026-12-07, Completed)

> แก้ regression และบั๊กที่พบจากการ review commit `b5dd853` และ Phase A รวม 5 รอบ ผ่าน `cargo test` (127), harvester (30), Vitest (96) และ `tsc -b`

- [x] **Email cache ไม่สแกนซ้ำไม่รู้จบ:** `processed_emails` / `processed_attachments` เป็น composite PK `(user_id, key)`, backfill จาก `default_user` เฉพาะเมื่อ `default_user` ไม่มีธุรกรรมและมี user จริงคนเดียว, marker `processed_cache_default_user_backfill_v1` บันทึกเสมอ, migration ฝั่ง Python ห่อ `BEGIN IMMEDIATE`
- [x] **Migration `sell_net_proceeds_v1`:** แปลงเฉพาะแถวที่ตรงสูตรเก่า `units*price + fee`, ข้ามแถวกำกวมพร้อม warning, เก็บ suffix `:dup:` และตรวจ UNIQUE ก่อน UPDATE, ใช้ `SELL` เป็นชื่อมาตรฐานใน idempotency key, บันทึกยอดเดิมลง `migration_audit_sell_net_proceeds_v1`, error ไม่ทำให้ startup ล้ม (log + Sentry)
- [x] **Health check:** `/api/health` ตอบ 200 เสมอ (`ok` / `degraded`) และ `/api/health/migrations` ตอบ 503 เมื่อ migration ค้าง ไม่ส่ง error ดิบออกภายนอก
- [x] **Review Queue Golden Rule:** แถว statement ที่มีทั้ง units และ total คงทั้งสองค่า (แสดง badge เมื่อไม่สอดคล้อง), แถว manual (`MANUAL_ENTRY` / `MANUAL_BATCH_ENTRY`) คง units แล้วคำนวณ total ใหม่, PATCH `{units, fee}` คำนวณ total ใหม่, เปลี่ยน share class / เลือกกองทุนใช้กฎเดียวกัน, เปลี่ยนประเภทจาก `UNKNOWN` คำนวณยอดรวมค่าธรรมเนียมใหม่
- [x] **ประเภทธุรกรรม:** `backend/config/transaction_types.json` เป็นต้นฉบับเดียว (Rust `include_str!`, Python, TS ผ่าน `GET /api/transaction-types`) พร้อมเทสเทียบความตรงกัน, ค่าที่ไม่รู้จักหรือค่าว่างเป็น `UNKNOWN` (ไม่ใช่ BUY), KBank parser รองรับ `Switching In` / `Sub` / `Red` และตัดประเภทออกจาก dedup key
- [x] **Commit pending:** ตรวจแถว `UNKNOWN` ก่อนเริ่ม transaction แล้วตอบ 400 พร้อม `invalid_ids`, UI โหลดรายการใหม่และไฮไลต์แถวที่ต้องแก้
- [x] **harvester:** แปลงรายการขายเป็นยอดสุทธิเฉพาะกรณี `units*price + fee` ชัดเจน กรณีราคาอาจคำนวณย้อนจากยอดสุทธิคงค่าเดิมพร้อม warning
- [x] **Precision:** ยอดเงิน / ค่าธรรมเนียมปัด 2 ตำแหน่ง, units / unit_price 4 ตำแหน่ง, `computeTotalAmount` ตัดค่าธรรมเนียมติดลบเป็น 0
- [x] **Docker:** root `Dockerfile` copy `backend/config` แล้ว

---

## Pre-Deploy Plan: งานที่ต้องเสร็จก่อน deploy (2026-12-07)

> ลำดับงานที่เหลือทั้งหมด รายละเอียดของแต่ละข้ออยู่ใน Slice 39 / 40 / 41 ด้านบนและด้านล่าง

- [x] **Phase 1 — Security (39.1 ส่วนที่เหลือ, 39.6):** จำกัดการดึง JWKS (single-flight + cooldown), บังคับ `iss` / `azp` / `aud` (ขาด env แล้วบูตไม่ขึ้น), เทส JWT ด้วย RS256 จริง (ลายเซ็นผิด, `exp` หมดอายุ, `X-User-Id` อย่างเดียว), ยืนยันว่าไม่มีค่าลับใน argv ทั้ง 3 path *(Done 2026-12-07)*
  - JWKS: `fetched_at` เปลี่ยนเฉพาะตอนดึงสำเร็จ แยก `last_attempt_at`, cache ว่าง backoff 3 วินาที, cooldown 8 วินาที, ดึงล้มใช้กุญแจเดิมต่อ, กรอง `iss` / `azp` ก่อนแตะ JWKS
  - startup ล้มถ้าขาด `CLERK_ISSUER` / `CLERK_AUTHORIZED_PARTIES` หรือเปิด `ALLOW_INSECURE_DEV_AUTH` คู่กับ JWKS, ตัด `/` ท้าย issuer และ azp, `aud` ตรวจเมื่อตั้ง `CLERK_AUDIENCE` เท่านั้น (Clerk session token ไม่มี `aud`)
  - harvester ลบ flag ค่าลับออกจาก argparse รับจาก env `HARVESTER_*` อย่างเดียว พร้อมเทสรัน process จริง
- [x] **Phase 2 — ความถูกต้องของตัวเลข:** ยอดรวมฟอร์ม SELL ใน `TransactionModal.tsx:480-488`, กล่องเตือนรายการซ้ำขึ้นสองกล่อง, stale closure ของ `loadAll` ใน `PayrollTaxPage.tsx`, `update_payroll_record` ชน UNIQUE ได้ 500, ตรวจยืนยัน 39.5 และ 39.11 *(Done 2026-12-07)*
- **ข้อสังเกตจาก review Phase 1–2 (ไม่ blocking):**
  - [ ] **JWKS prefilter กันได้แค่ทราฟฟิกขยะ:** payload ยังไม่ได้ตรวจลายเซ็น ผู้โจมตีปลอม `iss` / `azp` ที่ถูกต้องได้ (ค่าเห็นได้จาก token จริง) จึงสั่ง refresh ได้ 1 ครั้งต่อ 8 วินาที และบล็อก `kid` ใหม่หลังหมุนกุญแจได้ไม่เกิน 8 วินาที — ยอมรับได้ตอนนี้ ถ้าต้องการปิดสนิทให้พิจารณา rate limit ต่อ IP ที่ Cloudflare หรือให้ frontend retry เมื่อได้ 401 `Unknown JWT key id`
  - [ ] **หน้าภาษี: โหลดรายการล้มตอนเปลี่ยนปีแล้วการ์ดสรุปยังแสดงตัวเลขของปีก่อน** (`PayrollTaxPage.tsx:179`): effect ข้ามเมื่อ `summaryRequest.taxYear !== taxYear` → ล้าง `summary` ทันทีเมื่อเปลี่ยน `taxYear` หรือแสดงสถานะว่าข้อมูลยังไม่ใช่ปีที่เลือก
  - [ ] **i18n:** `'Failed to load tax summary'` ใน `PayrollTaxPage.tsx:204` เป็นข้อความอังกฤษฮาร์ดโค้ด (รวมกับ Task 40.6)
  - [ ] **Deploy env:** ต้องตั้ง `CLERK_ISSUER` และ `CLERK_AUTHORIZED_PARTIES` ใน Dockge stack และห้ามตั้ง `ALLOW_INSECURE_DEV_AUTH` ไม่อย่างนั้น backend บูตไม่ขึ้น
- [ ] **Phase 3 — Slice 41** (`entry_origin` / `amount_basis` และงานที่ย้ายมา)
- [ ] **Phase 4 — 39.12:** ย้าย `payroll_tax.rs` ไปใช้ `Decimal` ทั้งไฟล์
- [ ] **Phase 5 — Slice 40 ที่เหลือ:** แก้ modal stack (Esc / Tab ซ้อนกล่อง) แล้วย้าย modal อีก 10 ตัวไปใช้ `<Modal>`, 40.2–40.8, 40.10–40.11, 40.15–40.16, 40.18, 40.20, 40.22–40.24
- [ ] **Phase 6 — เอกสาร:** ติ๊กสถานะ todo / roadmap ให้ตรงจริง, ปรับบรรทัด Status ใน roadmap, จำนวนเทสใน CLAUDE.md
- [ ] **Phase 7 — Deploy:** เทสครบทุกชุด → review รอบสุดท้าย → สำรอง `portfolio.db` (ปิด auto-pull ถ้ามี) → push / รอ CI → ตั้ง env `CLERK_ISSUER`, `CLERK_AUTHORIZED_PARTIES` → restart → ตรวจ `/api/health`, `/api/health/migrations`, ตาราง `migration_audit_sell_net_proceeds_v1`, Realized P/L เทียบแอปธนาคาร, `X-User-Id` ปลอมได้ 401, sync อีเมลไม่สแกนซ้ำ → ถ้ามีปัญหาคืน DB และ rollback image

---

## Slice 41: Explicit `entry_origin` & `amount_basis` Metadata (ถัดจาก Urgent Hotfix)

> เปลี่ยนจากการอนุมาน `source_file` / สูตรตัวเลขเป็นการบันทึก metadata ตรงๆ ทั้งระบบ เพื่อปิดปัญหาค้างเรื่อง statement vs manual และการเดา `NET`/`GROSS`

- [ ] **Task 41.1: เพิ่มคอลัมน์ `entry_origin` (`STATEMENT` / `MANUAL`) และ `amount_basis` (`NET` / `GROSS` / `UNKNOWN`) ใน `pending_transactions` และ `transactions`**
  - **Parser / Harvester / CSV / Reconcile / Forms:** ระบุ `entry_origin` และ `amount_basis` ตั้งแต่นำเข้า หรือกรอกฟอร์ม; ถ้า `amount_basis = UNKNOWN` ไม่แปลงค่าอัตโนมัติ แต่แสดงให้ผู้ใช้ตรวจสอบ
  - **Update / Commit / Duplicate Check (`email_harvester.py:1251`):** อ่านกฎการคงยอด/คำนวณใหม่จาก `entry_origin` และ `amount_basis` โดยตรงแทนการเช็ค `source_file` หรือเทียบ `total_amount` กับสูตร; จัดการแถว statement ที่ขาด `units` ให้ `repository.rs` คง `total_amount` ได้แม้ UI ส่ง `units` ที่เติมมาให้ด้วย
  - **Reconcile & CSV (`statement_reconcile.rs:448`, `CsvImportModal.tsx:333`):** เปลี่ยน `statement_reconcile.rs` ให้ไม่ใช้ `TransactionType::from_str` ตีค่าแปลกเป็น BUY และเพิ่ม dropdown เลือกประเภทให้แถว `UNKNOWN` ในหน้า CSV/Reconcile
  - **Hardening เพิ่มเติม:** ปรับ Dime table fast-path (`email_harvester.py:718, 745`) ให้ไม่เดา SELL อัตโนมัติ, เรียก `LazyLock::force` สำหรับ `TRANSACTION_TYPE_ALIAS_MAP` ใน `main.rs` เพื่อให้ panic ทันทีตอนบูตหาก JSON พัง, กัน TOCTOU ระหว่างตรวจกับเริ่ม transaction ใน `commit_pending_transactions`, และเพิ่ม `COPY backend/Cargo.lock` ใน root `Dockerfile`
  - **Migration Audit:** ตรวจสอบแถว `amount_basis = UNKNOWN` ที่เหลือจากการไม่เดาอัตโนมัติใน UI คิวตรวจทาน / รายงานตรวจสอบ (และดูตาราง `migration_audit_sell_net_proceeds_v1` สำหรับแถวที่ถูกแปลง)



