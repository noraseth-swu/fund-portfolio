# Fund Portfolio Management System: Updated Engineering Roadmap

**Document Version:** 2.2  
**Updated:** 2026-12-06  
**Status:** Active & Aligned with Slices 1–35 (Phases 1, 2, 5 Completed 100%; Phase 3 Next Priority)  
**Reference Documents:** [tasks/plan.md](file:///d:/git/fund-portfolio/tasks/plan.md), [tasks/todo.md](file:///d:/git/fund-portfolio/tasks/todo.md), [spec.md](file:///d:/git/fund-portfolio/spec.md)

---

## 1. Executive Summary & Impact Analysis of Recent Bug Fixes

ในช่วง Slice 1 ถึง Slice 25 ได้มีการแก้ไขบั๊กเชิงลึกและปรับโครงสร้างสถาปัตยกรรม (Architectural Refactoring) ครั้งใหญ่มากกว่า 50 ประเด็น ซึ่งส่งผลกระทบเชิงบวก (High Positive Impact) ต่อ Roadmap ทั้งระบบ ดังนี้:

### 1.1 การปลดล็อกความแม่นยำของฐานข้อมูล (Data Integrity Unlocked)
- **ปัญหาเดิม:** 
  - หน่วยลงทุนคลาดเคลื่อนจากการปัดเศษทศนิยม (`round` vs `AIMC truncate`)
  - ราคาต้นทุน (Cost Basis) ถูกบวกค่าธรรมเนียม (Fee) ซ้ำซ้อน ทำให้ผลตอบแทน P/L พอร์ตเพี้ยนจากแอปธนาคาร
  - ปัญหาราคา NAV สลับ Share-Class (SSF ชน E-Class) และรายการสลับคอลัมน์ (เช่น SCBS&P500E วันที่ 2025-07-29)
- **Impact ต่อ Roadmap:** 
  - ก่อนหน้านี้ **ไม่สามารถทำฟีเจอร์ Analytics, กราฟผลตอบแทนย้อนหลัง (Performance Charts) หรือ Tax Planning ได้** เพราะตัวเลขต้นทุนและหน่วยลงทุนฐานผิดพลาด
  - ปัจจุบัน พอร์ตได้รับการ Reconcile ตรงกับแอปสถาบันการเงิน (SCB Easy, K PLUS, Dime) **ตรง 100% ระดับทศนิยม 4 ตำแหน่ง** ทำให้สามารถเริ่มสร้างโมดูลการวิเคราะห์พอร์ตขั้นสูงได้อย่างมั่นใจ

### 1.2 การหลอมรวมสินทรัพย์ (Unified Multi-Asset Architecture)
- **ปัญหาเดิม:** หุ้นต่างประเทศ (US Stocks จาก Dime) ถูกแยกเก็บใน `stock_transactions` และไม่เคยแสดงในหน้า Transaction History
- **Impact ต่อ Roadmap:**
  - Backend ได้รวม API `/api/transactions` ให้ส่งคืนทั้งกองทุนรวมและหุ้นสหรัฐฯ พร้อมรองรับ CRUD ครบถ้วน
  - ทำให้ Roadmap การทำ **Asset Allocation Pie Chart (กองทุนไทย vs หุ้นสหรัฐฯ vs กองทุนสำรองเลี้ยงชีพ PVD)** สามารถดึงข้อมูลจากจุดเดียวได้ทันทีโดยไม่ต้องเขียนโค้ดแยกฝั่ง

### 1.3 ความเป็น Reactive และระบบ State ทั่วทั้งระบบ (Global Reactive Sync)
- **ปัญหาเดิม:** หน้าประวัติธุรกรรมไม่อัปเดตเมื่อบันทึกข้อมูลใหม่ และไม่มี Feedback แจ้งเตือนผู้ใช้
- **Impact ต่อ Roadmap:**
  - เพิ่ม `ToastProvider`, `dataVersion` และ `refreshTrigger` ทั่วทั้งแอป ทำให้เมื่อต่อยอดระบบ Auto-Sync ประจำวัน หน้าจอ Dashboard และ History จะอัปเดตตัวเองแบบ Real-time โดยไม่ต้องรีโหลดหน้าเว็บ

---

## 2. Updated Project Roadmap (Phases & Milestones)

```mermaid
flowchart TD
    subgraph Phase1["Phase 1: Core Engine & Precision Ingestion (COMPLETED)"]
        P1A["SEC Master & 166 Aliases"]
        P1B["Automated Harvester & PDF Decryption"]
        P1C["AIMC 4-Dec Precision & Cost Basis"]
        P1D["Reconciliation with Bank Apps (SCB, KBank, Dime)"]
    end

    subgraph Phase2["Phase 2: Modern UX & Reactive Mutation (COMPLETED)"]
        P2A["Staged Review Modal & Bank Filters"]
        P2B["NavDatePicker & Trading Day Highlighting"]
        P2C["Unified Transaction History (Fund + Stock)"]
        P2D["Global Toast System & Confirm Modals"]
    end

    subgraph Phase3["Phase 3: Portfolio Analytics & Visualizations (NEXT PRIORITY)"]
        P3A["Historical Portfolio Growth Chart"]
        P3B["Asset Allocation Breakdown (Pie/Donut)"]
        P3C["Benchmark Comparison (S&P500 / SET50)"]
        P3D["Dividend Tracking & Income Summary"]
    end

    subgraph Phase4["Phase 4: Thai Tax Optimization & SSF/RMF Tracker"]
        P4A["Tax Allowance Tracking (SSF, RMF, ThaiESG)"]
        P4B["Holding Period Compliance & Lock-in Alert"]
        P4C["Annual Tax Deduction PDF/CSV Export"]
    end

    subgraph Phase5["Phase 5: Automation, Resilience & Privacy Mode"]
        P5A["Automated Daily SEC NAV Background Worker"]
        P5B["Local Privacy Mode (Ollama / OpenThai Option)"]
        P5C["Mobile PWA / Responsive Touch Optimization"]
    end

    Phase1 --> Phase2
    Phase2 --> Phase3
    Phase3 --> Phase4
    Phase4 --> Phase5
```

---

## 3. รายละเอียดสถานะของแต่ละ Phase

### ✅ Phase 1: Core Engine & Precision Ingestion (เสร็จสมบูรณ์ 100%)
- [x] **SEC Fund Master & Alias Database:** จัดทำฐานข้อมูล 166 กองทุน Eastspring/TMB/Thanachart และ Class Tickers
- [x] **Email & Statement Ingestion:** ดึงข้อมูลอัตโนมัติจาก K PLUS, SCB Easy, TTB, Dime และ K-PVD
- [x] **Smart Statement Password Decryption:** ปลดล็อกรหัสผ่านไฟล์ PDF สลิปและหนังสือรับรอง (วันเกิด / เลขบัตร ปชช.) อัตโนมัติ
- [x] **Precision Calculation Engine (`engine.rs`):** 
  - มาตรฐาน AIMC Truncate 4 ตำแหน่ง (`truncate4`)
  - แยก Offer Price (ราคาเสนอขาย) และ Bid Price (ราคารับซื้อคืน)
  - ต้นทุนคำนวณจากยอดลงทุนสุทธิ (`total_amount`) สอดคล้องกับแอปธนาคาร
- [x] **100% Portfolio Reconciliation:** ตรวจสอบและ Reconcile พอร์ต SCB, KBank, Dime ให้ตรงกับหน้าแอปสถาบันการเงินทุกจุด

---

### ✅ Phase 2: Modern UI/UX & Reactive Workflows (เสร็จสมบูรณ์ 100%)
- [x] **Staged Review Queue (`TransactionReviewModal`):** ระบบพักรายการตรวจสอบก่อนเข้าพอร์ตจริง พร้อมฟิลเตอร์แยกตามธนาคาร
- [x] **NavDatePicker Component:** ปฏิทินแสดงไฮไลท์เฉพาะวันที่มีราคา NAV ซื้อขายจริง พร้อมดึงราคา NAV ประจำวันอัตโนมัติ
- [x] **Unified Transaction Modal:** รองรับทั้ง Single Entry และ Multi-row Batch Entry พร้อมเครื่องมือคำนวณสามทิศทาง (Amount ↔ Units ↔ Price)
- [x] **Global Reactive State & Toast Feedback:** ระบบแจ้งเตือนผลการบันทึก/ลบ/อัปเดต และ Trigger การ Refresh ข้อมูลแบบ Real-time
- [x] **Unified Transaction History:** แสดงประวัติธุรกรรมครบถ้วนทั้งกองทุนรวมและหุ้นสหรัฐฯ พร้อม Tag แยกประเภท และรองรับค้นหาด้วย Ticker

---

### 🚀 Phase 3: Portfolio Analytics & Visualizations (สถานะ: พร้อมดำเนินการทันที - Next Priority)
*เนื่องจากฐานข้อมูลได้รับการ Reconcile จนมีความถูกต้อง 100% แล้ว จึงสามารถเริ่มพัฒนาชุดวิเคราะห์ผลตอบแทนได้ทันที*

1. **Milestone 3.1: Historical Portfolio Value Time-Series Chart (กราฟมูลค่าพอร์ตย้อนหลัง)**
   - คำนวณมูลค่ารวมของพอร์ตในแต่ละวัน (Daily Portfolio Net Worth) โดยใช้ยอดหน่วยคงเหลือสะสม ณ วันนั้นๆ คูณด้วย NAV ย้อนหลังใน `fund_nav_history`
   - แสดงผลกราฟ Interactive Area/Line Chart พร้อมเลือกช่วงเวลา (`1M`, `3M`, `6M`, `1Y`, `YTD`, `ALL`)
2. **Milestone 3.2: Multi-Asset & Platform Allocation Visualizations (กราฟสัดส่วนสินทรัพย์)**
   - Donut Chart สัดส่วนตามประเภทสินทรัพย์: กองทุนหุ้นต่างประเทศ, กองทุนตราสารหนี้, หุ้นรายตัวสหรัฐฯ, กองทุนสำรองเลี้ยงชีพ (PVD)
   - Donut Chart สัดส่วนตาม Platform/โบรกเกอร์ (SCB, KBank, TTB, Dime, K-PVD)
3. **Milestone 3.3: Benchmark Performance Comparison**
   - พล็อตกราฟเปรียบเทียบผลตอบแทนสะสม (% Cumulative Return) ของพอร์ตเทียบกับดัชนีมาตรฐาน (S&P 500, NASDAQ 100, SET50)
4. **Milestone 3.4: Dividend & Realized P/L Analytics**
   - สรุปเงินปันผลสะสมแยกตามรายปี/รายเดือน
   - กราฟแท่งแสดง Realized P/L จากรายการที่ปิดการขายไปแล้ว

---

### 📅 Phase 4: Thai Tax Optimization & Regulatory Compliance (สถานะ: วางแผนไว้)
*เน้นฟีเจอร์สำหรับนักลงทุนชาวไทยโดยเฉพาะตามเกณฑ์ กลต. และกรมสรรพากร*

1. **Milestone 4.1: SSF / RMF / ThaiESG Deduction Tracker**
   - ตรวจจับกองทุนประเภทลดหย่อนภาษีอัตโนมัติจากชื่อย่อและ SEC Master (`-SSF`, `-RMF`, `-ThaiESG`)
   - คำนวณยอดเงินลงทุนสะสมของแต่ละปีภาษีเทียบกับเพดานสิทธิลดหย่อน (เช่น SSF ไม่เกิน 200,000 บาท, RMF ไม่เกิน 500,000 บาท)
2. **Milestone 4.2: Holding Period & Maturity Calculator**
   - คำนวณวันที่ครบกำหนดถือครองตามเงื่อนไขภาษี (เช่น SSF ถือครอง 10 ปีวันชนวัน, ThaiESG ตามเกณฑ์เงื่อนไขปีที่ซื้อ)
   - ระบบแจ้งเตือนเมื่อหน่วยลงทุนครบกำหนดขายคืนได้โดยไม่ผิดเงื่อนไขภาษี
3. **Milestone 4.3: Tax Report & Statement Export**
   - ปุ่ม Export สรุปการซื้อกองทุนลดหย่อนภาษีประจำปีในรูปแบบ PDF/Excel สำหรับแนบยื่นแบบ ภ.ง.ด.90/91

---

### 🛡️ Phase 5: Automation, Observability & Infrastructure Deployment (เสร็จสมบูรณ์ 100% — รัน 24/7 บน Homelab และ Cloudflare Tunnel)

> **Infrastructure Architecture Note:** ระบบได้ทำการ Deploy บน **Private Homelab Server** ของผู้ใช้ และให้บริการการเข้าถึงผ่าน **Cloudflare Tunnel (Zero Trust)** ร่วมกับ Custom Domain (`https://fund-portfolio.unique-gistics.co.th`) แบบ Zero Open Port อย่างสมบูรณ์ พร้อมเชื่อมโยงสิทธิประโยชน์ระดับองค์กรจาก **GitHub Student Developer Pack** (Sentry Team Plan 1 ปีเต็ม):

1. **[x] Milestone 5.1: Sentry Application Performance & Error Monitoring (จาก GitHub Student Pack)**
   - ผสาน **Sentry SDK** ทั้ง Rust Backend (`sentry = "0.49"`) และ React Frontend (`@sentry/react` + ErrorBoundary)
   - เปิดใช้งานแพ็กเกจ **Sponsored Team Plan** (50,000 Errors/เดือน นาน 1 ปีเต็ม ถึง 18 พ.ย. 2027)
   - ระบบ PII Scrubber กรองข้อมูลทางการเงิน, รหัสผ่าน, และเลขบัญชีธนาคารก่อนส่ง
   - แยก Environment ชัดเจน (`development` vs `production`) พร้อมทดสอบและยืนยันผลผ่านหน้าแดชบอร์ดจริง
2. **[x] Milestone 5.2: GitHub Advanced Security, Dependabot & Automated Code Audits**
   - เปิดใช้งาน Dependabot Security Updates ประจำสัปดาห์สำหรับ Cargo และ NPM (`.github/dependabot.yml`)
   - ผสาน Security Scanning ใน CI/CD (`cargo-audit`, `npm audit`) ป้องกันช่องโหว่ซัพพลายเชน
3. **[x] Milestone 5.3: Automated Daily NAV Daemon & Historical Backfill (Slice 30 & 33)**
   - แบ็กกราวด์ Worker ประจำวัน (`DailyNavScheduler`) รันเวลา 20:30 ICT อัตโนมัติ พร้อมบันทึกประวัติลง `scheduled_sync_logs`
   - ระบบดึงประวัติราคา NAV ย้อนหลัง 2,419 กองทุน (`BackfillService`) พร้อมคิวลำดับความสำคัญ (Priority Queue) และการจำกัดความเร็ว 2.5 วินาที/กองทุน เพื่อถนอมโควตา SEC Open API
4. **Milestone 5.4: Local Privacy Mode (Ollama / OpenThai Integration) — *(เลื่อนออกไปก่อน - ยังไม่จำเป็น)***
   - ปัจจุบันระบบใช้ Regular Expression แบบ Zero-Token และ Gemini API ร่วมกับการเข้ารหัสฐานข้อมูลใน Homelab ส่วนตัวอย่างปลอดภัย
5. **[x] Milestone 5.5: PWA & Mobile UX Polish (Slice 34)**
   - Progressive Web App (PWA) ติดตั้งได้บน iOS/Android ด้วย Manifest และ Service Worker (`vite-plugin-pwa`)
   - รองรับ Safe-area notch, gesture bars และขนาดปุ่มสัมผัสมาตรฐาน WCAG 44x44px
6. **[x] Milestone 5.6: Private Homelab Containerization & Cloudflare Zero Trust Deployment (Slice 35)**
   - Multi-stage `Dockerfile` (Rust binary + Nginx Alpine) คอมไพล์และพุชขึ้น GHCR อัตโนมัติด้วย GitHub Actions
   - รันบน Dockge Stack พร้อมผสาน Docker Volume Mount `./data:/app/data` รักษาสถานะฐานข้อมูล `portfolio.db`
   - เชื่อมต่อ Cloudflare Tunnel Ingress ปลอดภัยระดับ Zero Trust พร้อม Custom Domain สดใหม่ 24/7

---

### 🌐 Phase 6: General Availability (GA) & Open-Source Readiness (การขยายสู่ระบบทั่วไปสำหรับผู้ใช้ทุกคน)
*เป้าหมาย: ขยายระบบจาก Personal Tool สู่ Self-Hosted Open-Source Solution ที่ผู้ใช้ทุกคนสามารถนำไปรันบนเซิร์ฟเวอร์ส่วนตัวได้อย่างยืดหยุ่น*

1. **Milestone 6.1: Dynamic Statement Password & AMC Profile Management (UI-Driven Onboarding)**
   - ย้ายการกำหนดรูปแบบรหัสผ่าน PDF (วันเกิด, เลขบัตรประชาชน, Custom Passwords) จากไฟล์ config/JSON มาเป็นหน้าจอ Settings UI ที่ผู้ใช้แต่ละคนสามารถกดเพิ่ม/ลบ/แก้ไขได้เองอย่างอิสระ
2. **Milestone 6.2: Extensible Statement Parser Registry (Strategy Pattern)**
   - ปรับโครงสร้างระบบ Parser ให้เป็น Plugin/Strategy Architecture รองรับการแกะ Confirmation Note ของ บลจ. ชั้นนำของไทยเพิ่มเติมอย่างเป็นระบบ: บัวหลวง (BBLAM), กรุงศรี (KSAM), กรุงไทย (KTAM), ยูโอบี (UOBAM) และเกียรตินาคินภัทร (KKPAM)
3. **Milestone 6.3: Universal Multi-Asset & Multi-Broker Schema**
   - ขยาย Schema ให้รองรับหุ้นไทย (เช่น สเตตเมนต์จาก Settrade Streaming / InnovestX / Liberator) ควบคู่กับหุ้นสหรัฐฯ (Dime!)
   - รองรับรูปแบบกองทุนสำรองเลี้ยงชีพ (PVD) จากสถาบันอื่นๆ (TISCO, BBLAM, MFC)
4. **Milestone 6.4: One-Click Self-Hosted Containerization (Docker & Compose)**
   - จัดทำ Multi-stage `Dockerfile` (รวม Rust Binary ขนาดกะทัดรัด + Frontend Static Assets) และ `docker-compose.yml` ให้ผู้ใช้คนอื่นสามารถสั่ง `docker compose up -d` ใช้งานได้ทันทีโดยไม่ต้องติดตั้ง Rust/Node/Python บนเครื่อง
5. **Milestone 6.5: Generic CSV / Excel Ingestion Template**
   - จัดทำเทมเพลตมาตรฐานสำหรับผู้ใช้ที่มีพอร์ตจากโบรกเกอร์หรือสถาบันการเงินที่ไม่มีอีเมลสเตตเมนต์ ให้สามารถนำเข้าข้อมูลย้อนหลังผ่าน CSV ได้โดยตรง

---

## 4. สรุป Action Items ที่จะเริ่มทำในลำดับถัดไป (Immediate Next Steps)

### Slice 37: Thai Fund NAV Board & Market Intelligence (ผสานเทคนิค `thai-fund-nav`)
1. **[x] Milestone 37.1: Rolling 21-Day SEC NAV Sync Optimization (Done — Commit `4c81908`)**
   - ปรับ `SecClient`, `SyncService`, และ `maybe_refresh_nav_from_sec` ให้ดึงเฉพาะช่วง 21 วันล่าสุด (`start_nav_date`/`end_nav_date`) ลด API call จาก 50+ หน้าเหลือ ~1 หน้า
2. **[x] Milestone 37.2: Twice-Daily Sync + Fast Bulk Backfill & Rich Metadata (`thai-fund-nav` + SEC)**
   - เพิ่มรอบ Sync เช้า `10:15 ICT` คู่กับ `20:30 ICT` ใน `DailyNavScheduler`
   - เพิ่มตาราง `fund_metadata` (รวม `theme`, `region`, `master_fund_group_id`, `effective_fx_hedge`, `policy_text`, TER, Risk, Returns, Factsheet URLs) และ `fund_dividends`
   - เพิ่ม Fast Bulk Backfill (`1Y` / `3Y` / `ALL` ตั้งแต่ 2016) จาก `data/daily/YYYY-MM-DD.json` + Master Fund Grouping (`master_key`, `group_masters`) + Theme/Region Auto-Classifier + Fuzzy Class Matching (`norm`, `match_class`) + Incremental Factsheet Cache
3. **[x] Milestone 37.3: Market Explorer REST APIs (`/api/market/*`)**
   - `GET /api/market/funds` (filter ตาม category, theme, region, AMC, FX hedge, SSF/RMF/ThaiESG, dividend, held_only)
   - `GET /api/market/funds/:proj_id` (NAV chart + Total Return รวมปันผล, Share Classes, Master Fund Peers, Dividends)
   - `POST /api/market/sync` & `POST /api/market/backfill`
4. **[x] Milestone 37.4: Frontend "Fund Explorer / NAV Board" Page (`FundExplorerPage` & `FundDetailModal`)**
   - แท็บใหม่บน Navbar + ตารางเปรียบเทียบกองทุนทั้งตลาด, กราฟ Total Return, Peers, Concentration Warning, Factsheet PDF, และปุ่ม `+ Buy` เข้าพอร์ต
### Slice 38: Payroll Tax Ledger Integrity Fixes (จาก Code Review 2026-12-06 — รายละเอียดใน [tasks/todo.md](file:///d:/git/fund-portfolio/tasks/todo.md))
พบบั๊กเดิม 3 ข้อในตารางบัญชีเงินเดือน (`PayrollTaxPage.tsx`) ซึ่งกระทบความถูกต้องของตัวเลขภาษีที่ Phase 4 (Tax Optimization) จะต่อยอด จึงควรแก้ก่อนเริ่ม Phase 4
1. **[x] 38.1 (High): แก้เดือนแล้วได้แถวซ้ำ ภาษีทั้งปีถูกนับซ้ำ**
   - **Issue:** ปุ่ม Edit ส่ง draft ไม่มี `id` ส่วน backend upsert ด้วย `ON CONFLICT(user_id, pay_month)` เปลี่ยนเดือนจึงได้แถวใหม่โดยแถวเดิมยังอยู่
   - **Solution:** เพิ่ม endpoint อัปเดตตาม `id` (คืน 409 ถ้าเดือนชน) หรือลบแถวเดิมหลังบันทึกสำเร็จเมื่อเดือนเปลี่ยน
2. **[x] 38.2 (Medium): ปุ่มลบรายการไม่มีขั้นยืนยัน**
   - **Issue:** กดถังขยะครั้งเดียวลบถาวร และปุ่มอยู่ติดกับ Edit
   - **Solution:** ใช้ Confirm Modal ที่มีอยู่ก่อนเรียก `deletePayrollRecord` พร้อมข้อความ TH/EN
3. **[x] 38.3 (Low): แก้แถวจาก slip PDF แล้ว `source_type` เปลี่ยนเป็น `MANUAL`**
   - **Issue:** inline editor ส่ง `'MANUAL'` ตายตัว
   - **Solution:** เก็บ `source_type` เดิมไว้ใน draft แล้วส่งค่านั้นตอนบันทึก

### Slice 39: Security Hardening & Financial Calculation Correctness (จาก Full-Project Code Review 2026-12-06 — รายละเอียดใน [tasks/todo.md](file:///d:/git/fund-portfolio/tasks/todo.md))
**ต้องทำก่อนงานอื่นทั้งหมด** เพราะระบบเปิดบนอินเทอร์เน็ตผ่าน Cloudflare Tunnel และตัวเลขพอร์ตบางส่วนผิด ซึ่งขัดกับสมมติฐาน "Reconcile ตรง 100%" ที่ Phase 3 ใช้เป็นฐาน
1. **[x] 39.1 (Critical) Authentication bypass**
   - **Done:** จำกัดอัตราการดึง JWKS (cooldown 45 วินาที + single-flight lock), บังคับตรวจ `iss`/`azp` (fail-fast ตอนบูตเมื่อเปิดโหมด JWKS), รองรับ `CLERK_AUDIENCE`, และมีเทส RS256 + `exp` + `azp` + rate-limit ด้วยคู่กุญแจ RSA จริงแล้ว
2. **[x] 39.2 (Critical) หุ้นสหรัฐฯ ที่ ticker ขึ้นต้นด้วย M ถูกนับเป็นกองทุน** มูลค่าหาย ~97% → แยกด้วยรูปแบบ `proj_id` ของ SEC แทนตัวอักษรแรก
3. **[x] 39.3 (Critical) รายการ SELL คิดค่าธรรมเนียมผิดทิศ** *(แก้ครบทั้ง backend/harvester/CSV/Review queue + Golden Rule + `TransactionModal.tsx` single & batch `computeTotalAmount` + migration `sell_net_proceeds_v1`; หมายเหตุก่อน deploy: ตรวจแถว `SELL` กำกวม `stored_total == units*price` ที่มี `fee > 0` จาก warning log และสำรอง `portfolio.db` บน homelab ก่อน deploy)*
4. **[x] 39.4 (Critical) รายการซ้ำถูกทิ้งเงียบๆ แต่ขึ้นว่าบันทึกสำเร็จ** *(แก้ 409 + กล่องยืนยันรายการซ้ำเหลือกล่องเดียวเหนือปุ่มบันทึกแล้ว)*
5. **[x] 39.5–39.11 (High)** *(ครบทุกข้อแล้ว)*
   - `[x]` 39.5: ประเภทรายการที่ไม่รู้จักถูกนับเป็น BUY *(ใช้ `TransactionType::try_from_str` และ `transaction_types.json` ครบทุก path)*
   - `[x]` 39.6: ค่าลับของ harvester อยู่ใน argv *(ยืนยันครบทั้ง 3 จุดใน `handlers.rs` ใช้ `.env()` เท่านั้น พร้อมเทสตรวจ)*
   - `[x]` 39.7: Email Sync & Cache (`processed_emails`/`processed_attachments` composite PK `(user_id, key)` + backfill เฉพาะ single-user ใน Phase A)
   - `[x]` 39.8: วันที่ UTC ก่อน 07:00 น. (ใช้ `todayLocalISO()` แล้ว)
   - `[x]` 39.9: เพดาน Thai ESGX แยก
   - `[x]` 39.10: เพดาน PVD 15%
   - `[x]` 39.11: `update_transaction` ชน UNIQUE *(`resolve_project_id` + ตอบ 409 CONFLICT พร้อมเทสแล้ว)*
6. **[ ] 39.12 (Rule) การคำนวณภาษีใช้ `f64`** *(ย้ายตัวคำนวณขั้นภาษีแล้ว แต่ struct และ API ยังเป็น `f64` 192 จุด — Phase C)*

### Slice 40: UI/UX & Accessibility Overhaul (จาก Full-Project UI/UX Review 2026-12-06 — รายละเอียดใน [tasks/todo.md](file:///d:/git/fund-portfolio/tasks/todo.md))
ทำหลัง Slice 39 ควรทำก่อนหรือคู่กับ Phase 3 เพื่อให้กราฟและหน้าใหม่ใช้คอมโพเนนต์กลางชุดเดียวกัน
1. **[ ] A. ปัญหาร่วมทั้งแอป (40.1–40.8)** *(ยังไม่ครบ — Phase B/C)*
   - **Remaining:** `40.1` (`<Modal>` กลางใช้เฉพาะ `TransactionHistoryModal`, อีก 10 modal ยังเป็น `fixed inset-0` และมีบั๊ก Esc/Tab ซ้อนกล่องยืนยันใน `Modal.tsx`), `40.3` (ตัวอักษรเล็กเหลือ 65 จุด), `40.4` (`focus-visible` 8 จาก `outline-none` 34 จุด), `40.5` (ปุ่ม 44px), `40.6` (fallback EN 29 จุด), `40.8` (`animate-pulse` ใน `App.tsx`)
2. **[ ] B. Navigation (40.9–40.11)** *(40.9 hash route ครบแล้ว; 40.10–40.11 รอตรวจยืนยัน)*
3. **[x] C. แต่ละหน้า (40.12–40.14)**
   - **Done:** เลือกไว้เฉพาะ `EXACT`, ตัดตัวเลือกดึง 20,000 แถวใน Fund Explorer, แบ่งหน้าละ 100 รายการในหน้าประวัติ
4. **[ ] D. หน้าภาษีเงินเดือน (40.15–40.24)** *(รองรับ Drag & drop, `type="month"`, คำนวณปีภาษีปัจจุบัน, `scrollIntoView`, และแก้ stale closure `loadAll` ใน `PayrollTaxPage.tsx` แล้ว; ยังเหลือข้อ 40.16–40.24)*

### ต่อยอดหลัง Slice 37–40
1. **[ ] Slice 41 (Next Priority before Phase 3): Explicit `entry_origin` (`STATEMENT` / `MANUAL`) & `amount_basis` (`NET` / `GROSS` / `UNKNOWN`) Schema**
   - เพิ่มคอลัมน์ `entry_origin` และ `amount_basis` ให้ทั้ง `pending_transactions` และ `transactions` เพื่อบันทึกแหล่งที่มาและฐานยอดเงินตรงๆ จาก parser/ฟอร์ม แทนการเดาจากตัวเลขหรือ `source_file` (ปิดช่องโหว่ edge cases ใน stale pending dedup และ statement-vs-manual editing ทั้งหมด)
2. **ต่อยอดสู่ Phase 3 (Portfolio Analytics):**
   - **Milestone 3.1:** กราฟมูลค่าพอร์ตย้อนหลัง (`/api/portfolio/history`)
   - **Milestone 3.2:** Asset Allocation Donut Chart แยกตาม **Region / Theme / FX Hedge** โดยใช้ข้อมูลจาก `fund_metadata`

---

## 5. Completed Backlog & Recent Hardening (บันทึกความคืบหน้าล่าสุด)

- [x] **Slice 36: Dynamic SEC Master & Price-Assisted Share-Class Resolution** (ยกเลิก Static Alias Dicts ทั้งหมด)
- [x] **Full Frontend TH/EN i18n Sweep & Repo-Wide Thai Guard** (ครอบคลุม 13 ไฟล์ UI + `SettingsModal` + `EmailSyncModal` + `translateBackendMessage`)
- [x] **Email Harvester Reliability & Security Hardening** (`/proc/{pid}/stat`, ไม่ override `completed=true`, ICT `+7`, `cryptography` AES PDF, `try/except/finally`, Non-root Dockerfiles)
- [x] **Enterprise CI/CD Gates** (`cargo-audit`, `ruff`, `pip-audit`, `tsc -b`, `oxlint`, `vitest`, `Hadolint`, `Trivy`, `Semgrep`, `Gitleaks`, `CodeQL`, `Dependabot`)
