# Fund Portfolio Management System

[![CI Quality Gate](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/ci.yml/badge.svg)](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/ci.yml)
[![CodeQL](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/codeql.yml/badge.svg)](https://github.com/noraseth-swu/fund-portfolio/actions/workflows/codeql.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Language: Rust](https://img.shields.io/badge/Language-Rust_Edition_2024-orange.svg)](https://www.rust-lang.org/)
[![Framework: React 19](https://img.shields.io/badge/Framework-React_19-cyan.svg)](https://react.dev/)

> **Language Versions:** [English](README.md) | [ภาษาไทย](README.th.md)

A self-hosted, precision multi-asset investment portfolio tracker designed for Thai mutual funds (SEC Thailand Open API v2), US equities (via Dime!), and Provident Fund (PVD) holdings.

Built with a high-performance **Rust (Axum 0.8)** core, an automated **Python IMAP statement harvester** (`pypdf` + `cryptography` + Gemini Flash AI fallback), a **React 19 / TypeScript** PWA dashboard with full **TH/EN** localization, and **non-root Docker containers** protected by enterprise-grade CI/CD security gates.

---

## Architecture Overview

```mermaid
flowchart TB
    subgraph ClientLayer["Frontend Client (PWA / Nginx Non-Root)"]
        UI["React 19 + TypeScript + Vite 8"]
        I18N["Full TH / EN Localization + Privacy Mode"]
        AuthFE["Clerk Auth + Sentry ErrorBoundary"]
        Vitest["Vitest Suite (17 Files / 75 Tests)"]
        UI --> I18N
        UI --> AuthFE
        UI -.-> Vitest
    end

    subgraph DataSources["External Data Feeds"]
        SEC["SEC Open API v2 & thai-fund-nav<br/>(Master Funds, 21-Day NAV & Bulk Backfill)"]
        YF["Yahoo Finance API<br/>(US Stock Quotes & USD/THB FX)"]
        BankMail["Bank IMAP Servers<br/>(TTB, Dime!, SCB, KBank, KBank PVD)"]
    end

    subgraph Ingestion["Automated Statement Ingestion (Python 3.11+)"]
        Harvester["IMAP Harvester (ICT +07:00)<br/>(Header-First Checkpoint Cache)"]
        Decryption["pypdf + cryptography<br/>(AES-256 / RC4 PDF Unlock via DOB / ID)"]
        Parser["Dual-Engine Parser<br/>• Zero-Token Regex Fast-Path<br/>• Gemini Flash AI Fallback"]
        Harvester --> Decryption --> Parser
    end

    subgraph Backend["Backend Core Service (Rust / Axum 0.8)"]
        API["Axum HTTP Server (:8088)<br/>(Clerk JWT + Binary Envelope Codec)"]
        Engine["Calculation Engine<br/>• AIMC 4-Dec Truncation & Cost Clamping<br/>• Dynamic Price-Assisted Class Resolution<br/>• US Stock FX Normalization"]
        Daemons["Background Daemons<br/>• Twice-Daily NAV Sync (10:15 & 20:30 ICT)<br/>• 4h Sync & Fast Bulk Backfill"]
        TestBE["Rust & Python Tests (85 Rust + 25 Python)"]
        API --> Engine
        API --> Daemons
        API -.-> TestBE
    end

    subgraph Storage["Persistence Layer (SQLite 3 WAL)"]
        DB[(portfolio.db<br/>busy_timeout = 30s)]
        Master[(SEC Master & fund_nav_history<br/>Multi-Class + 'main' Fallback)]
        Staging[(pending_transactions<br/>Staged Review & Class Switcher)]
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

## Core Capabilities

1. **AIMC-Standard Precision Accounting:**
   - Truncates unit allocations to 4 decimal places (`floor(amount / price * 10000) / 10000`) per AIMC standards and clamps sell-before-buy / oversell cost basis cleanly.
   - Multi-class holdings (`-A`, `-D`, `-E`, `-SSF`, `-RMF`) are tracked independently by `(proj_id, fund_abbr)`.

2. **Dynamic SEC Master & Price-Assisted Share-Class Resolution (No Static Dicts):**
   - Resolves messy broker fund names dynamically against SEC Master data and historical transaction-date NAVs (`fund_nav_history`) with tiered retail/dividend/tax fallback rules.
   - Interactive Staged Review modal displays candidate share classes with transaction-date NAVs for 1-click switching before committing.

3. **Rolling 21-Day SEC NAV Sync & On-Demand Refresh:**
   - Uses SEC `start_nav_date` / `end_nav_date` range queries to refresh held funds and on-demand `Fetch NAV` / `NavDatePicker` lookups in ~1 page instead of pulling full multi-year histories on every check, with a 60s per-fund cooldown.
   - Includes a rate-paced background `BackfillService` with pause/resume controls in Settings.

4. **Resilient Automated Statement Ingestion Pipeline:**
   - Connects via IMAP SSL, unlocks AES-256 / RC4 PDFs (`pypdf` + `cryptography`), runs zero-token regex fast-paths with Gemini Flash AI fallback, and writes Dual-Mode progress (`sync_progress.bin` + `sync_progress.json`) with ICT (`+07:00`) timestamps.
   - Process liveness uses native `/proc/{pid}/stat` inspection with background child reaping and explicit failure reporting (never falsely marking crashed runs as 100% complete).

5. **Full TH/EN Localized Reactive PWA:**
   - 100% localized Thai & English UI (enforced by an automated Repo-Wide Hardcoded Thai Guard test) including dynamic backend message and live sync log translation.
   - Single & Batch transaction entry, Privacy Mode, PWA mobile support, Clerk authentication, and Sentry observability.

---

## Tech Stack

| Component | Technology | Role |
|---|---|---|
| **Frontend** | React 19, TypeScript, Vite 8, Tailwind CSS, PWA | Responsive TH/EN localized web app & mobile PWA |
| **Frontend Quality** | Vitest (75 tests), `tsc -b`, `oxlint` | Unit/component tests & Repo-wide i18n Thai guard |
| **Backend API** | Rust (Edition 2024), Axum 0.8, Tokio, `rust_decimal` | REST API, Binary Envelope codec, valuation & SEC sync |
| **Backend Testing** | Cargo test (85 test runs), Python `unittest` (25 tests) | Accounting, share-class resolution, AES PDF & ICT tests |
| **Database** | SQLite 3 (WAL mode, 30s `busy_timeout`), SQLx 0.9 | ACID storage with parameterized queries |
| **Automation** | Python 3.11+, `pypdf`, `cryptography`, Gemini API | Email harvester, AES PDF decryption & AI fallback parser |
| **Deployment** | Non-root Docker (GHCR), Dockge, Cloudflare Tunnel | Hardened container images (`appuser` / `nginx`) |
| **Enterprise CI/CD** | GitHub Actions, CodeQL, Trivy, Semgrep, Gitleaks, Hadolint, Ruff, `cargo-audit`, `pip-audit`, Dependabot | Automated SAST, SCA, container, secret & quality gates |

---

## Quickstart

### Prerequisites
- [Rust](https://www.rust-lang.org/) (1.80+ / Edition 2024)
- [Node.js](https://nodejs.org/) (22+)
- [Python](https://www.python.org/) (3.11+)

### 1. Backend Setup
```bash
cd backend
cp .env.example .env   # Configure SEC_API_KEY, GEMINI_API_KEY, CLERK_SECRET_KEY, etc.
cargo build
cargo test             # Runs unit + integration tests (61 test runs)
cargo run              # Starts HTTP server on http://localhost:8088
```

### 2. Frontend Setup
```bash
cd frontend
npm ci
npx tsc -b --noEmit
npm test -- --run      # Runs 16 Vitest files / 70 tests
npm run build          # Production build
npm run dev            # Starts client on http://localhost:5173
```

### 3. Python Harvester Setup & Tests
```bash
cd backend
pip install -r requirements.txt
python -m unittest discover -s scripts -p "test_*.py" -v   # Runs 25 harvester tests
```

---

## Automated Testing & Enterprise Security Gates

- **Backend (Rust):** 61 test runs (`lib`, `main`, `archetypes_integration_test`, `price_assisted_resolution_test`) + `cargo-audit`.
- **Python Harvester:** 25 unit tests (including AES-256 PDF decryption, ICT `+07:00` timestamps, exception resilience) + `ruff` + `pip-audit`.
- **Frontend:** 16 test files / 70 Vitest tests (including Repo-Wide Hardcoded Thai Guard) + `tsc -b` + `oxlint` + `npm audit`.
- **Security & Containers:** **Trivy** (FS + Docker image CVE scan), **Semgrep** SAST, **CodeQL** (Rust, Python, JS/TS), **Gitleaks**, **Hadolint**, and **Dependabot**.

---

## License

This project is licensed under the MIT License: see the [LICENSE](LICENSE) file for details.
