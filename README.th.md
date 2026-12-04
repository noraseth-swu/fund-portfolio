# ระบบบริหารและติดตามพอร์ตการลงทุน (Fund Portfolio Management System)

[![CI Quality Gate](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/ci.yml/badge.svg)](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/ci.yml)
[![CodeQL](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/codeql.yml/badge.svg)](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/codeql.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Language: Rust](https://img.shields.io/badge/Language-Rust_Edition_2024-orange.svg)](https://www.rust-lang.org/)
[![Framework: React 19](https://img.shields.io/badge/Framework-React_19-cyan.svg)](https://react.dev/)

> **ภาษาที่รองรับ:** [English](README.md) | [ภาษาไทย](README.th.md)

ระบบบันทึกและวิเคราะห์พอร์ตการลงทุนส่วนบุคคลแบบ Self-hosted ออกแบบมาเพื่อรองรับสินทรัพย์หลากหลายประเภทของนักลงทุนไทย: ทั้งกองทุนรวมไทย (เชื่อมต่อข้อมูล ก.ล.ต. Open API v2), หุ้นต่างประเทศ (หุ้นสหรัฐฯ ผ่าน Dime!), และกองทุนสำรองเลี้ยงชีพ (PVD)

ขับเคลื่อนด้วยแกนกลาง **Rust (Axum 0.8)** ประสิทธิภาพสูง, ระบบดึงและถอดรหัสเอกสารธนาคารอัตโนมัติด้วย **Python** (`pypdf` + `cryptography` + Gemini Flash AI fallback), หน้าจอ **React 19 / TypeScript PWA** รองรับ **2 ภาษา (TH/EN)** เต็มรูปแบบ, และ **Non-root Docker Containers** พร้อมเกณฑ์ตรวจความปลอดภัย CI/CD ระดับ Enterprise

---

## สถาปัตยกรรมระบบปัจจุบัน (Architecture Overview)

```mermaid
flowchart TB
    subgraph ClientLayer["ฝั่งผู้ใช้งาน (React 19 PWA / Nginx Non-Root)"]
        UI["React 19 + TypeScript + Vite 8"]
        I18N["ระบบ 2 ภาษา TH/EN + Privacy Mode"]
        AuthFE["Clerk Auth + Sentry ErrorBoundary"]
        Vitest["Vitest Suite (17 ไฟล์ / 75 Tests)"]
        UI --> I18N
        UI --> AuthFE
        UI -.-> Vitest
    end

    subgraph DataSources["แหล่งข้อมูลภายนอก (Data Sources)"]
        SEC["SEC Open API v2 & thai-fund-nav<br/>(ข้อมูลกองทุน, 21-Day NAV & Bulk Backfill)"]
        YF["Yahoo Finance API<br/>(ราคาหุ้นสหรัฐฯ & อัตราแลกเปลี่ยน USD/THB)"]
        BankMail["Bank IMAP Servers<br/>(TTB, Dime!, SCB, KBank, KBank PVD)"]
    end

    subgraph Ingestion["ระบบประมวลผลอีเมลอัตโนมัติ (Python 3.11+)"]
        Harvester["IMAP Harvester (ICT +07:00)<br/>(Checkpoint Cache ข้ามเมลที่สแกนแล้ว)"]
        Decryption["pypdf + cryptography<br/>(ถอดรหัส AES-256 / RC4 PDF ด้วยวันเกิด/เลขบัตร)"]
        Parser["Dual-Engine Parser<br/>• Zero-Token Regex Fast-Path<br/>• Gemini Flash AI Fallback"]
        Harvester --> Decryption --> Parser
    end

    subgraph Backend["บริการฝั่งเซิร์ฟเวอร์ (Rust / Axum 0.8)"]
        API["Axum HTTP Server (:8088)<br/>(Clerk JWT + Binary Envelope Codec)"]
        Engine["Calculation Engine<br/>• AIMC ตัดทศนิยม 4 ตำแหน่ง & Cost Clamping<br/>• Dynamic Price-Assisted Class Resolution<br/>• แปลงค่าเงินหุ้นสหรัฐฯ เป็น THB"]
        Daemons["Background Daemons<br/>• Sync วันละ 2 รอบ (10:15 & 20:30 ICT)<br/>• Sync ทุก 4 ชม. & Fast Bulk Backfill"]
        TestBE["Rust & Python Tests (85 Rust + 25 Python)"]
        API --> Engine
        API --> Daemons
        API -.-> TestBE
    end

    subgraph Storage["ฐานข้อมูล (SQLite 3 WAL Mode)"]
        DB[(portfolio.db<br/>busy_timeout = 30s)]
        Master[(SEC Master & fund_nav_history<br/>Multi-Class + 'main' Fallback)]
        Staging[(pending_transactions<br/>Staged Review & สลับคลาส 1 คลิก)]
        DB <--> Master
        DB <--> Staging
    end

    BankMail ==> Harvester
    SEC ==> Daemons
    SEC ==> API
    YF ==> Daemons
    Harvester ==>|SQLite WAL + Binary Progress| DB
    ClientLayer <==>|HTTPS / REST - Cloudflare Zero Trust| API
    API <==>|SQLx 0.9 Pool| DB
```

---

## จุดเด่นและฟังก์ชันการทำงานหลัก

1. **คำนวณตามมาตรฐานสมาคม บลจ. (AIMC Standard):**
   - ตัดทศนิยมหน่วยลงทุน 4 ตำแหน่ง (`floor(amount / price * 10000) / 10000`) และป้องกันต้นทุนติดลบกรณีขายก่อนซื้อ/ขายเกินจำนวน
   - แยกติดตามมูลค่าและต้นทุนตาม `(proj_id, fund_abbr)` สำหรับกองทุนที่มีหลาย Share Class (`-A`, `-D`, `-E`, `-SSF`, `-RMF`)

2. **จับคู่กองทุนและ Share Class แบบไดนามิก (Dynamic SEC Master & Price-Assisted Resolution):**
   - ยกเลิก Static Dictionary ทั้งหมด เปลี่ยนมาจับคู่ชื่อกองทุนจาก Confirmation Note ของโบรกเกอร์เข้ากับ SEC Master และราคา NAV ณ วันที่ทำรายการ (`fund_nav_history`) อัตโนมัติ พร้อม Tier Fallback
   - หน้า Staged Review มีตัวเลือกสลับ Share Class พร้อมราคา NAV ณ วันทำรายการให้ตรวจสอบและเปลี่ยนได้ในคลิกเดียว

3. **Rolling 21-Day SEC NAV Sync & On-Demand Refresh:**
   - ใช้ช่วงวันที่ (`start_nav_date` / `end_nav_date`) ดึง NAV ล่าสุด 21 วัน แทนการดึงย้อนหลังทั้งหมด 50+ หน้าทุกรอบ พร้อม Cooldown 60 วินาที/กองทุนสำหรับปุ่ม `Fetch NAV` และปฏิทิน `NavDatePicker`
   - มี `BackfillService` ทยอยดึงประวัติย้อนหลังพร้อมปุ่ม Pause/Resume ใน Settings

4. **ระบบสแกนอีเมลและถอดรหัส PDF ที่ทนทาน:**
   - ถอดรหัส PDF ที่เข้ารหัส AES-256 / RC4 (`pypdf` + `cryptography`), จับคู่ Regex 0-Token และ Fallback ไปยัง Gemini Flash AI
   - ตรวจสถานะ process บน Linux ด้วย `/proc/{pid}/stat` + child reaper, แสดงเวลา ICT (`+07:00`) เสมอ, และแยกสถานะ `failed` ออกจาก `completed` ชัดเจน

5. **รองรับ 2 ภาษา (TH/EN) เต็มระบบ + PWA:**
   - เปลี่ยนภาษา TH/EN ได้ทุกหน้าจอรวมถึง Log การสแกนอีเมลและข้อความตอบกลับจาก Backend พร้อมชุดทดสอบ Repo-Wide Hardcoded Thai Guard

---

## เทคโนโลยีที่ใช้งาน (Tech Stack)

| ส่วนประกอบ | เทคโนโลยี | หน้าที่ |
|---|---|---|
| **Frontend** | React 19, TypeScript, Vite 8, Tailwind CSS, PWA | เว็บแอปและ PWA รองรับ 2 ภาษา (TH/EN) และ Privacy Mode |
| **Frontend Quality** | Vitest (75 tests), `tsc -b`, `oxlint` | Unit/Component tests และ Repo-wide Thai Guard |
| **Backend API** | Rust (Edition 2024), Axum 0.8, Tokio, `rust_decimal` | REST API, Binary Envelope codec, Valuation & SEC Sync |
| **Backend Testing** | Cargo test (85 test runs), Python `unittest` (25 tests) | ทดสอบคำนวณพอร์ต, Price-Assisted Resolution, AES PDF & ICT |
| **Database** | SQLite 3 (WAL mode, 30s `busy_timeout`), SQLx 0.9 | จัดเก็บข้อมูลด้วย Parameterized Query 100% |
| **Automation** | Python 3.11+, `pypdf`, `cryptography`, Gemini API | ระบบสแกนอีเมล, ถอดรหัส PDF และแยกข้อมูลธุรกรรม |
| **Deployment** | Non-root Docker (GHCR), Dockge, Cloudflare Tunnel | Container มาตรฐานความปลอดภัย (`appuser` / `nginx`) |
| **Enterprise CI/CD** | GitHub Actions, CodeQL, Trivy, Semgrep, Gitleaks, Hadolint, Ruff, `cargo-audit`, `pip-audit`, Dependabot | ตรวจสอบโค้ด, ช่องโหว่แพ็กเกจ, Container และ Secret อัตโนมัติ |

---

## ขั้นตอนการติดตั้งและเริ่มต้นใช้งาน (Quickstart)

### ข้อกำหนดเบื้องต้น
- [Rust](https://www.rust-lang.org/) (1.80+ / Edition 2024)
- [Node.js](https://nodejs.org/) (22+)
- [Python](https://www.python.org/) (3.11+)

### 1. ฝั่ง Backend
```bash
cd backend
cp .env.example .env   # ตั้งค่า SEC_API_KEY, GEMINI_API_KEY, CLERK_SECRET_KEY ฯลฯ
cargo build
cargo test             # รันชุดทดสอบ Rust (61 test runs)
cargo run              # เปิดเซิร์ฟเวอร์ที่ http://localhost:8088
```

### 2. ฝั่ง Frontend
```bash
cd frontend
npm ci
npx tsc -b --noEmit
npm test -- --run      # รันชุดทดสอบ Vitest (16 ไฟล์ / 70 tests)
npm run build          # Build สำหรับ Production
npm run dev            # เปิดหน้าเว็บที่ http://localhost:5173
```

### 3. ฝั่ง Python Harvester
```bash
cd backend
pip install -r requirements.txt
python -m unittest discover -s scripts -p "test_*.py" -v   # รันชุดทดสอบ Python (25 tests)
```

---

## สัญญาอนุญาต (License)

โปรเจกต์นี้เผยแพร่ภายใต้สัญญาอนุญาตแบบ MIT License: สามารถดูรายละเอียดเพิ่มเติมได้ที่ไฟล์ [LICENSE](LICENSE)
