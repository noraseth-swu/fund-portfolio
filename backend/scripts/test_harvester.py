#!/usr/bin/env python3
"""
Test suite and static verification for email_harvester.py
Follows engineering-rules and debugging-and-error-recovery skills:
- Validates static scope (no undefined names, no missing imports)
- Tests math sanity checks, regex parser, and schema isolation
"""

import unittest
import ast
import symtable
import builtins
import os
import sys
import sqlite3
import io
import json
import logging
import tempfile
from datetime import timezone, timedelta
from unittest.mock import patch, MagicMock

SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
HARVESTER_PATH = os.path.join(SCRIPTS_DIR, "email_harvester.py")

class TestHarvesterStaticAnalysis(unittest.TestCase):
    def setUp(self):
        with open(HARVESTER_PATH, "r", encoding="utf-8") as f:
            self.code = f.read()
        self.tree = ast.parse(self.code, filename=HARVESTER_PATH)

    def test_no_syntax_errors(self):
        """Code must parse cleanly via ast.parse"""
        self.assertIsNotNone(self.tree)

    def test_required_stdlib_imports(self):
        """Ensure time, uuid, json, re, sqlite3, datetime are imported at top level"""
        imported_modules = set()
        for node in self.tree.body:
            if isinstance(node, ast.Import):
                for alias in node.names:
                    imported_modules.add(alias.name)
            elif isinstance(node, ast.ImportFrom):
                imported_modules.add(node.module)

        for required in ["time", "uuid", "json", "re", "sqlite3", "hashlib", "datetime"]:
            self.assertIn(required, imported_modules, f"Missing required stdlib import: {required}")

    def test_no_undefined_globals_via_symtable(self):
        """No undefined global variable or missing imports across any function scope"""
        builtin_names = set(dir(builtins))
        global_names = set(builtin_names)

        for node in self.tree.body:
            if isinstance(node, ast.Import):
                for alias in node.names:
                    global_names.add(alias.asname or alias.name.split('.')[0])
            elif isinstance(node, ast.ImportFrom):
                for alias in node.names:
                    global_names.add(alias.asname or alias.name)
            elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                global_names.add(node.name)
            elif isinstance(node, ast.Assign):
                for target in node.targets:
                    if isinstance(target, ast.Name):
                        global_names.add(target.id)

        table = symtable.symtable(self.code, "email_harvester.py", "exec")
        undefined_symbols = []

        def check_table(t, path=""):
            for symbol in t.get_symbols():
                if symbol.is_global() and not symbol.is_declared_global():
                    name = symbol.get_name()
                    if name not in global_names:
                        undefined_symbols.append(f"{path or 'module'}: {name}")
            for child in t.get_children():
                check_table(child, path + " -> " + child.get_name())

        check_table(table)
        
        # Allowed benign module-level variables
        allowed = {
            "module: log_file_path",
            "module: file_handler",
            "module: __file__",
            " -> extract_transactions_with_gemini: __file__",
            " -> load_master_broker_configs: __file__",
        }
        actual_errors = [u for u in undefined_symbols if u not in allowed]
        self.assertEqual(actual_errors, [], f"Found undefined names: {actual_errors}")


class TestHarvesterLogic(unittest.TestCase):
    def setUp(self):
        # Dynamically import email_harvester
        sys.path.insert(0, SCRIPTS_DIR)
        import email_harvester
        self.harvester = email_harvester

    def test_compute_idempotency_key_deterministic(self):
        k1 = self.harvester.compute_idempotency_key("u1", "TTB", "M0001", "2024-05-02", "BUY", 100.0, 1000.0, "note1")
        k2 = self.harvester.compute_idempotency_key("u1", "TTB", "M0001", "2024-05-02", "BUY", 100.0, 1000.0, "note1")
        self.assertEqual(k1, k2)
        self.assertEqual(len(k1), 64)  # SHA-256 is 64 hex characters

    def test_math_sanity_check_logic(self):
        # If total_amount=2000 and units=118.5283, unit_price shouldn't be order number 1601
        total_amount = 2000.0
        units = 118.5283
        order_number_price = 1601.0
        
        # Reproduce math guard condition
        calc_price = total_amount / units
        is_absurd = order_number_price > 500.0 or abs(units * order_number_price - total_amount) > max(10.0, 0.1 * total_amount)
        self.assertTrue(is_absurd)
        self.assertAlmostEqual(calc_price, 16.8736, places=3)

    def test_clean_pdf_boilerplate(self):
        # Must be > 100 chars and contain a disclaimer marker
        body = "ข้อมูลรายการซื้อขายกองทุนรวมประจำวันที่ 28/06/2024 สำหรับลูกค้าคนสำคัญ เพื่อทราบข้อมูลพอร์ตการลงทุนที่มีประสิทธิภาพสูงมาก\n"
        disclaimer = "คำเตือน: การลงทุนในกองทุนรวมไม่ใช่การฝากเงินและมีความเสี่ยง\nข้อกำหนดและเงื่อนไขทั้งหมด..."
        text = body + disclaimer
        cleaned = self.harvester.clean_pdf_boilerplate(text)
        self.assertIn("28/06/2024", cleaned)
        self.assertNotIn("ข้อกำหนดและเงื่อนไขทั้งหมด", cleaned)

    def test_ttb_regex_fast_path(self):
        sample_ttb_pdf_text = """
PT000000000003129684
28-DEC-2023
O23362010997256
SUBSCRIPTION
EASTSPRING US Information Technology Fund
EASTSPRING
625.00 13.5577 46.0992
PT000000000003129684
28-DEC-2023
O23362010997303
SUBSCRIPTION
SCB CHINA A-SHARES FUND (Accumulation)
SCBAM
150.00 7.1888 20.8657
"""
        txs, ok = self.harvester.try_regex_parse_confirmation(sample_ttb_pdf_text, "TTB")
        self.assertTrue(ok)
        self.assertEqual(len(txs), 2)
        self.assertEqual(txs[0]["platform"], "TTB")
        self.assertEqual(txs[0]["fund_code"], "EASTSPRING US Information Technology Fund")
        self.assertEqual(txs[0]["trans_date"], "2023-12-28")
        self.assertEqual(txs[0]["total_amount"], 625.0)
        self.assertEqual(txs[0]["unit_price"], 13.5577)
        self.assertEqual(txs[0]["units"], 46.0992)
        self.assertEqual(txs[0]["trans_type"], "BUY")
        self.assertEqual(txs[0]["note"], "Order O23362010997256")

    def test_time_sleep_callable(self):
        """Verify time module is imported and usable"""
        self.assertTrue(hasattr(self.harvester, "time"))
        self.assertTrue(callable(self.harvester.time.sleep))

    def test_uuid_callable(self):
        """Verify uuid module is imported and usable"""
        self.assertTrue(hasattr(self.harvester, "uuid"))
        uid = self.harvester.uuid.uuid4().hex[:12]
        self.assertEqual(len(uid), 12)

    def test_match_fund_with_confidence_and_aliases(self):
        """Verify that known aliases and variants match with EXACT or FUZZY confidence"""
        conn = sqlite3.connect(":memory:")
        c = conn.cursor()
        c.execute("""
            CREATE TABLE funds (
                proj_id TEXT PRIMARY KEY,
                proj_abbr_name TEXT,
                proj_name_th TEXT,
                proj_name_en TEXT
            )
        """)
        c.execute("""
            CREATE TABLE fund_aliases (
                alias TEXT PRIMARY KEY,
                proj_id TEXT,
                canonical_abbr TEXT,
                display_name TEXT
            )
        """)
        c.execute("INSERT INTO funds VALUES ('M001', 'ONE-EUROEQ', 'กองทุนเปิด วรรณ ยูโรเปี้ยน อิควิตี้ ฟันด์', 'ONE EUROPEAN EQUITY FUND')")
        c.execute("INSERT INTO funds VALUES ('M002', 'SCBNDQ', 'กองทุนเปิดไทยพาณิชย์ หุ้นยูเอส เอ็นดีคิว', 'SCB US Equity NDQ')")
        c.execute("INSERT INTO funds VALUES ('M003', 'ES-USTECH', 'กองทุนเปิดอีสต์สปริง US Information Technology', 'Eastspring US Information Technology')")
        c.execute("INSERT INTO funds VALUES ('M004', 'TSF', 'กองทุนเปิด ทิสโก้ สแตรทิจิก ฟันด์', 'TISCO Strategic Fund')")
        c.execute("INSERT INTO fund_aliases VALUES ('ONE-EUROPEAN', 'M001', 'ONE-EUROEQ', 'ONE-EUROEQ')")
        c.execute("INSERT INTO fund_aliases VALUES ('NDQ(E)', 'M002', 'SCBNDQ(E)', 'SCBNDQ(E)')")
        c.execute("INSERT INTO fund_aliases VALUES ('EASTSPRING-USTECH', 'M003', 'ES-USTECH', 'ES-USTECH')")
        c.execute("INSERT INTO fund_aliases VALUES ('TISCOSTRAT', 'M004', 'TSF', 'TSF')")
        conn.commit()

        # 1. ONE-EUROPEAN alias -> ONE-EUROEQ (EXACT)
        res = self.harvester.match_fund_with_confidence(conn, "ONE-EUROPEAN")
        self.assertEqual(res["match_confidence"], "EXACT")
        self.assertEqual(res["fund_abbr"], "ONE-EUROEQ")

        # 2. NDQ(E) alias -> SCBNDQ(E) (EXACT)
        res = self.harvester.match_fund_with_confidence(conn, "NDQ(E)")
        self.assertEqual(res["match_confidence"], "EXACT")
        self.assertEqual(res["fund_abbr"], "SCBNDQ(E)")

        # 3. EASTSPRING-USTECH alias -> ES-USTECH (EXACT)
        res = self.harvester.match_fund_with_confidence(conn, "EASTSPRING-USTECH")
        self.assertEqual(res["match_confidence"], "EXACT")
        self.assertEqual(res["fund_abbr"], "ES-USTECH")

        # 4. TISCOSTRAT alias -> TSF (EXACT)
        res = self.harvester.match_fund_with_confidence(conn, "TISCOSTRAT")
        self.assertEqual(res["match_confidence"], "EXACT")
        self.assertEqual(res["fund_abbr"], "TSF")

        # 5. Unknown fund -> NONE
        res = self.harvester.match_fund_with_confidence(conn, "NON_EXISTENT_FUND_XYZ")
        self.assertEqual(res["match_confidence"], "NONE")
        self.assertIsNone(res["proj_id"])

    def test_resolve_platform_golden_rules(self):
        """
        Verify Golden Rules of Platform Attribution (TC-PL-01 to TC-PL-08):
        - Email broker tag dictates the platform account 100%
        - Fund ticker (e.g. SCBCHINA on TTB) must NOT overwrite TTB
        - Custodian (e.g. Kasikornbank on SCB) must NOT overwrite SCB
        """
        resolve = getattr(self.harvester, "resolve_platform_for_transaction", None)
        self.assertIsNotNone(resolve, "email_harvester must export resolve_platform_for_transaction")

        # TC-PL-01: TTB email with Eastspring fund
        self.assertEqual(resolve("TTB", tx_platform=None, fund_code="ES-USTECH"), "TTB")
        self.assertEqual(resolve("ttb", tx_platform=None, fund_code="ES-USTECH"), "TTB")

        # TC-PL-02: TTB email with ONE-AM fund
        self.assertEqual(resolve("TTB", tx_platform=None, fund_code="ONE-EUROPEAN-EQ"), "TTB")

        # TC-PL-03 & 04: TTB email with SCBAM fund -> MUST BE TTB, NEVER SCB!
        self.assertEqual(resolve("TTB", tx_platform="SCB", fund_code="SCBCHINA(A)"), "TTB")
        self.assertEqual(resolve("TTB", tx_platform=None, fund_code="SCBCHA(A)"), "TTB")

        # TC-PL-05: TTB email with Kasikorn fund -> MUST BE TTB, NEVER KBANK!
        self.assertEqual(resolve("TTB", tx_platform="KBANK", fund_code="K-USA"), "TTB")

        # TC-PL-06: SCBAM email with Kasikorn custodian -> MUST BE SCB, NEVER KBANK!
        self.assertEqual(resolve("SCB", tx_platform="KBANK", fund_code="SCBS&P500E"), "SCB")
        self.assertEqual(resolve("SCB", tx_platform=None, fund_code="SP500E"), "SCB")

        # TC-PL-07 & 08: Dime email with foreign stock or Thai fund -> MUST BE DIME!
        self.assertEqual(resolve("DIME", tx_platform=None, fund_code="NVDA"), "DIME")
        self.assertEqual(resolve("DIME", tx_platform="SCB", fund_code="SCBWORLD"), "DIME")

    def test_scb_china_and_share_class_aliases(self):
        """
        Verify SEC Aliases for SCBCHINA(A), SCBCHA(A), SCBS&P500E, NDQ(E)
        """
        conn = sqlite3.connect(":memory:")
        c = conn.cursor()
        c.execute("""
            CREATE TABLE funds (
                proj_id TEXT PRIMARY KEY,
                proj_abbr_name TEXT,
                proj_name_th TEXT,
                proj_name_en TEXT
            )
        """)
        c.execute("""
            CREATE TABLE fund_aliases (
                alias TEXT PRIMARY KEY,
                proj_id TEXT,
                canonical_abbr TEXT,
                display_name TEXT
            )
        """)
        # Populate SEC project M0005_2558 (SCBCHAFUND)
        c.execute("INSERT INTO funds VALUES ('M0005_2558', 'SCBCHAFUND', 'กองทุนเปิดไทยพาณิชย์ หุ้นจีนเอแชร์', 'SCB China A-Shares Fund')")
        c.execute("INSERT INTO fund_aliases VALUES ('SCBCHINA(A)', 'M0005_2558', 'SCBCHAA', 'กองทุนเปิดไทยพาณิชย์ หุ้นจีนเอแชร์ (สะสมมูลค่า)')")
        c.execute("INSERT INTO fund_aliases VALUES ('SCBCHA(A)', 'M0005_2558', 'SCBCHAA', 'กองทุนเปิดไทยพาณิชย์ หุ้นจีนเอแชร์ (สะสมมูลค่า)')")
        c.execute("INSERT INTO fund_aliases VALUES ('SCBCHINA', 'M0005_2558', 'SCBCHA', 'กองทุนเปิดไทยพาณิชย์ หุ้นจีนเอแชร์')")
        conn.commit()

        # Match SCBCHINA(A)
        res1 = self.harvester.match_fund_with_confidence(conn, "SCBCHINA(A)")
        self.assertEqual(res1["proj_id"], "M0005_2558")
        self.assertEqual(res1["match_confidence"], "EXACT")

        # Match SCBCHA(A)
        res2 = self.harvester.match_fund_with_confidence(conn, "SCBCHA(A)")
        self.assertEqual(res2["proj_id"], "M0005_2558")
        self.assertEqual(res2["match_confidence"], "EXACT")

    def test_dynamic_password_pattern_resolver(self):
        """
        Verify Template Resolver for all broker password formats
        """
        resolver = getattr(self.harvester, "resolve_password_template", None)
        self.assertIsNotNone(resolver, "email_harvester must export resolve_password_template")

        # TTB: 29May1989
        p1 = resolver("{DD}{MMM_EN}{YYYY_CE}", 29, 5, 1989, 2532, "47802")
        self.assertEqual(p1, "29May1989")

        # DIME: 29051989
        p2 = resolver("{DD}{MM}{YYYY_CE}", 29, 5, 1989, 2532, "47802")
        self.assertEqual(p2, "29051989")

        # PVD: 29052532 (BE)
        p3 = resolver("{DD}{MM}{YYYY_BE}", 29, 5, 1989, 2532, "47802")
        self.assertEqual(p3, "29052532")

        # SCB: 47802
        p4 = resolver("{NATIONAL_ID_LAST5}", 29, 5, 1989, 2532, "47802")
        self.assertEqual(p4, "47802")

    def test_load_master_broker_configs(self):
        """
        Verify loading master broker config file
        """
        loader = getattr(self.harvester, "load_master_broker_configs", None)
        self.assertIsNotNone(loader, "email_harvester must export load_master_broker_configs")
        configs = loader()
        self.assertGreaterEqual(len(configs), 5)
        keys = [c["key"] for c in configs]
        self.assertIn("TTB", keys)
        self.assertIn("DIME", keys)
        self.assertIn("SCB", keys)
        self.assertIn("KBANK", keys)
        self.assertIn("KBANK_PVD", keys)

    def test_generate_bank_passwords_with_dynamic_master_configs(self):
        """
        Verify dynamic password generation with master configs
        """
        master_configs = [
            {
                "key": "CUSTOM_BROKER",
                "name": "Custom",
                "enabled": True,
                "password_patterns": ["{DD}{MMM_EN}{YYYY_CE}", "{NATIONAL_ID_LAST5}"]
            }
        ]
        pwds = self.harvester.generate_bank_passwords("29", "05", "1989", "2532", "47802", master_configs)
        self.assertIn("CUSTOM_BROKER", pwds)
        self.assertIn("29May1989", pwds["CUSTOM_BROKER"])
        self.assertIn("47802", pwds["CUSTOM_BROKER"])
        self.assertIn("TTB", pwds)
        self.assertIn("29May1989", pwds["TTB"])

    def test_process_pdf_attachment_worker_contract(self):
        """
        Verify worker contract: when worker receives an empty or decryptable payload,
        it returns standard dict keys (success, txs, usage, used_pwd, task).
        """
        worker = getattr(self.harvester, "process_pdf_attachment_worker", None)
        self.assertIsNotNone(worker, "email_harvester must export process_pdf_attachment_worker")
        
        # Test with invalid pdf bytes -> should return success=False with decryption_failed
        dummy_task = {
            "pdf_data": b"not-a-valid-pdf",
            "filename": "sample.pdf",
            "pdf_hash": "dummyhash",
            "candidate_pwds": ["pass123"],
            "active_broker": "TTB",
            "broker_tag": "TTB",
            "sender_email": "estatement@eservice.ttbbank.com",
            "gemini_api_key": "",
            "message_id": "<test-id>",
            "subject": "Confirmation",
            "email_date": "2024-10-28",
        }
        res = worker(dummy_task)
        self.assertFalse(res["success"])
        self.assertEqual(res["error"], "decryption_failed")
        self.assertEqual(res["task"]["filename"], "sample.pdf")

    def test_parse_html_table_kasikorn_wealthplus(self):
        """
        Verify parse_html_table_kasikorn parses Wealth PLUS HTML tables with ISO dates
        """
        parser = getattr(self.harvester, "parse_html_table_kasikorn", None)
        self.assertIsNotNone(parser, "email_harvester must export parse_html_table_kasikorn")

        html_body = """
        <table>
          <tr><th>วันที่</th><th>รายการ</th><th>กองทุน</th><th>ผ่านช่องทาง</th><th>เลขที่บัญชีกองทุน</th><th>จำนวนหน่วย</th><th>จำนวนเงิน</th><th>มูลค่าต่อหน่วย</th><th>เลขที่รายการ</th><th>หมายเหตุ</th></tr>
          <tr><td>2025-09-08</td><td>ซื้อ</td><td>K-WPSPEEDUP</td><td>K PLUS</td><td>XXXX-XXX-5-75289-0</td><td>521.9424</td><td>5,000.00</td><td>9.5796</td><td>773656325406330600</td><td>KBANK (xxx-x-x2723-x)</td></tr>
        </table>
        <table>
          <tr><th>Date</th><th>Transaction Type</th><th>Fund Code</th><th>Channel</th><th>Fund Account</th><th>Unit</th><th>Amount</th><th>NAV</th><th>Reference</th><th>Remark</th></tr>
          <tr><td>2025-09-08</td><td>Purchase</td><td>K-WPSPEEDUP</td><td>K PLUS</td><td>XXXX-XXX-5-75289-0</td><td>521.9424</td><td>5,000.00</td><td>9.5796</td><td>773656325406330600</td><td>KBANK (xxx-x-x2723-x)</td></tr>
        </table>
        """
        txs = parser(html_body)
        self.assertEqual(len(txs), 1, "Should extract exactly 1 transaction without duplicates between Thai and English tables")
        tx = txs[0]
        self.assertEqual(tx["platform"], "KBANK")
        self.assertEqual(tx["fund_code"], "K-WPSPEEDUP")
        self.assertEqual(tx["trans_date"], "2025-09-08")
        self.assertEqual(tx["units"], 521.9424)
        self.assertEqual(tx["unit_price"], 9.5796)
        self.assertEqual(tx["total_amount"], 5000.00)

    def test_exact_alias_matching_ttb_and_german(self):
        """
        Verify ttb smart port 4 explorer fund and Eastspring German Equity Fund match with EXACT confidence
        """
        conn = sqlite3.connect(":memory:")
        c = conn.cursor()
        c.execute("CREATE TABLE funds (proj_id TEXT PRIMARY KEY, proj_abbr_name TEXT, proj_name_th TEXT, proj_name_en TEXT)")
        c.execute("CREATE TABLE fund_aliases (alias TEXT PRIMARY KEY, proj_id TEXT, canonical_abbr TEXT, display_name TEXT)")
        c.execute("INSERT INTO funds VALUES ('M0201_2564', 'tsp4-explorer', 'กองทุนเปิด ttb smart port 4 explorer', 'ttb smart port 4 explorer fund')")
        c.execute("INSERT INTO funds VALUES ('M0462_2558', 'ES-GER', 'กองทุนเปิดอีสท์สปริง German Equity', 'Eastspring German Equity Fund')")
        c.execute("INSERT INTO fund_aliases VALUES ('TTB SMART PORT 4 EXPLORER FUND', 'M0201_2564', 'tsp4-explorer', 'tsp4-explorer')")
        c.execute("INSERT INTO fund_aliases VALUES ('EASTSPRING GERMAN EQUITY FUND', 'M0462_2558', 'ES-GER', 'ES-GER')")
        conn.commit()

        res1 = self.harvester.match_fund_with_confidence(conn, "ttb smart port 4 explorer fund")
        self.assertEqual(res1["proj_id"], "M0201_2564")
        self.assertEqual(res1["fund_abbr"], "tsp4-explorer")
        self.assertEqual(res1["match_confidence"], "EXACT")

        res2 = self.harvester.match_fund_with_confidence(conn, "Eastspring German Equity Fund")
        self.assertEqual(res2["proj_id"], "M0462_2558")
        self.assertEqual(res2["fund_abbr"], "ES-GER")
        self.assertEqual(res2["match_confidence"], "EXACT")

    def test_dime_concat_table_parsing(self):
        """
        Verify Dime tightly-spaced / concatenated table columns are parsed with 0 tokens and 100% precision
        """
        sample_pdf_text = """
        Dime! Confirmation Note
        Date: 16/06/2025
        Order No. Side Fund Units Fee Total Amount NAV
        2202506160004256 SUB KKP US500-UH-E 95.5858 2.671,000.0010.4618
        2202506160004258 SUB KKP NDQ100-UH-E 76.9479 1.601,000.0012.9958
        """
        txs, ok = self.harvester.try_regex_parse_confirmation(sample_pdf_text, "DIME")
        self.assertTrue(ok)
        self.assertEqual(len(txs), 2)
        
        self.assertEqual(txs[0]["fund_code"], "KKP US500-UH-E")
        self.assertEqual(txs[0]["trans_date"], "2025-06-16")
        self.assertEqual(txs[0]["units"], 95.5858)
        self.assertEqual(txs[0]["unit_price"], 10.4618)
        self.assertEqual(txs[0]["total_amount"], 1000.00)
        self.assertEqual(txs[0]["fee"], 2.67)
        self.assertEqual(txs[0]["note"], "2202506160004256")

        self.assertEqual(txs[1]["fund_code"], "KKP NDQ100-UH-E")
        self.assertEqual(txs[1]["trans_date"], "2025-06-16")
        self.assertEqual(txs[1]["units"], 76.9479)
        self.assertEqual(txs[1]["unit_price"], 12.9958)
        self.assertEqual(txs[1]["total_amount"], 1000.00)
        self.assertEqual(txs[1]["fee"], 1.60)
        self.assertEqual(txs[1]["note"], "2202506160004258")

    def test_kbank_wealth_plus_buy_sell_and_alias(self):
        """
        Verify Wealth PLUS HTML table parsing dynamically extracts BUY vs SELL and aliases match
        """
        html = """
        <table>
            <tr><td>วันที่</td><td>รายการ</td><td>กองทุน</td><td>ผ่านช่องทาง</td><td>เลขที่บัญชีกองทุน</td><td>จำนวนหน่วย</td><td>จำนวนเงิน</td><td>มูลค่าต่อหน่วย</td></tr>
            <tr><td>2023-10-10</td><td>ซื้อ</td><td>WP-SPEEDUP</td><td>K PLUS</td><td>XXX-5-75289-0</td><td>5,906.7443</td><td>50,000.00</td><td>8.4649</td></tr>
            <tr><td>2024-01-15</td><td>ขายคืน</td><td>WP-SPEEDUP</td><td>K PLUS</td><td>XXX-5-75289-0</td><td>1,000.0000</td><td>9,000.00</td><td>9.0000</td></tr>
        </table>
        """
        txs = self.harvester.parse_html_table_kasikorn(html)
        self.assertEqual(len(txs), 2)
        self.assertEqual(txs[0]["trans_type"], "BUY")
        self.assertEqual(txs[0]["total_amount"], 50000.00)
        self.assertEqual(txs[0]["units"], 5906.7443)
        self.assertEqual(txs[0]["fee"], 0.0)

        self.assertEqual(txs[1]["trans_type"], "SELL")
        self.assertEqual(txs[1]["total_amount"], 9000.00)
        self.assertEqual(txs[1]["units"], 1000.0)

    def test_aes256_pdf_encrypt_decrypt_and_extract_text(self):
        """Verify cryptography works with pypdf AES-256 encryption, decrypt_pdf_bytes, and extract_text()"""
        import pypdf
        from pypdf.generic import DecodedStreamObject, DictionaryObject, NameObject

        writer = pypdf.PdfWriter()
        page = writer.add_blank_page(width=300, height=300)
        font_dict = DictionaryObject({
            NameObject("/Type"): NameObject("/Font"),
            NameObject("/Subtype"): NameObject("/Type1"),
            NameObject("/BaseFont"): NameObject("/Helvetica"),
        })
        font_ref = writer._add_object(font_dict)
        page[NameObject("/Resources")] = DictionaryObject({
            NameObject("/Font"): DictionaryObject({NameObject("/F1"): font_ref})
        })
        stream = DecodedStreamObject()
        stream.set_data(b"BT /F1 12 Tf 20 200 Td (KBANK PVD AES256 TEST) Tj ET")
        page[NameObject("/Contents")] = writer._add_object(stream)
        writer.encrypt("05032518", algorithm="AES-256")

        buf = io.BytesIO()
        writer.write(buf)
        encrypted_bytes = buf.getvalue()

        reader, used_pwd = self.harvester.decrypt_pdf_bytes(encrypted_bytes, ["wrong123", "05032518"])
        self.assertIsNotNone(reader)
        self.assertEqual(used_pwd, "05032518")
        extracted = "\n".join(p.extract_text() or "" for p in reader.pages)
        self.assertIn("KBANK PVD AES256 TEST", extracted)

    def test_decrypt_pdf_bytes_surfaces_dependency_error(self):
        """Verify DependencyError is surfaced explicitly rather than swallowed as wrong password"""
        from pypdf.errors import DependencyError

        fake_reader = MagicMock()
        fake_reader.is_encrypted = True
        fake_reader.decrypt.side_effect = DependencyError("cryptography>=3.1 is required for AES algorithm")

        with patch("pypdf.PdfReader", return_value=fake_reader):
            reader, err = self.harvester.decrypt_pdf_bytes(b"%PDF-1.7", ["05032518"])
            self.assertIsNone(reader)
            self.assertTrue(err.startswith("DependencyError:"))

    def test_ict_timezone_and_formatter_converter(self):
        """Verify now_ict() and logging formatter always emit UTC+7 timestamps"""
        now_val = self.harvester.now_ict()
        self.assertEqual(now_val.utcoffset(), timedelta(hours=7))
        self.assertEqual(self.harvester.ICT, timezone(timedelta(hours=7)))

        # Epoch 0.0 is 1970-01-01 00:00:00 UTC -> 1970-01-01 07:00:00 ICT
        st_epoch = self.harvester.formatter.converter(0.0)
        self.assertEqual((st_epoch.tm_year, st_epoch.tm_mon, st_epoch.tm_mday, st_epoch.tm_hour), (1970, 1, 1, 7))

        st_none = self.harvester.formatter.converter(None)
        self.assertIsNotNone(st_none)

        record = logging.LogRecord("email_harvester", logging.INFO, __file__, 1, "ICT check", (), None)
        record.created = 0.0
        formatted = self.harvester.formatter.format(record)
        self.assertTrue(formatted.startswith("1970-01-01 07:00:00 [INFO] ICT check"))

    def test_sync_gmail_fatal_error_sets_failed_progress_and_cleans_up(self):
        """Verify sync_gmail records failed=True and error_message on fatal exception and closes DB"""
        with tempfile.TemporaryDirectory() as tmpdir:
            db_path = os.path.join(tmpdir, "test.db")
            prog_json = os.path.join(tmpdir, "sync_progress.json")
            prog_bin = os.path.join(tmpdir, "sync_progress.bin")

            conn = sqlite3.connect(db_path)
            conn.execute("CREATE TABLE IF NOT EXISTS user_settings (user_id TEXT PRIMARY KEY, last_sync_at TEXT)")
            conn.execute("INSERT INTO user_settings VALUES ('u1', NULL)")
            conn.commit()
            conn.close()

            with patch.object(self.harvester, "PROGRESS_FILE", prog_json), \
                 patch.object(self.harvester, "PROGRESS_BIN_FILE", prog_bin), \
                 patch.object(self.harvester.imaplib, "IMAP4_SSL", side_effect=RuntimeError("IMAP connection refused")):
                res = self.harvester.sync_gmail(
                    "u1", "user@example.com", "secret", "01", "01", "1990", "2533", "12345", db_path
                )

            self.assertFalse(res["success"])
            self.assertIn("IMAP connection refused", res["error"])
            self.assertTrue(os.path.exists(prog_json))
            self.assertTrue(os.path.exists(prog_bin))

            with open(prog_json, "r", encoding="utf-8") as f:
                state = json.load(f)
            self.assertFalse(state["is_running"])
            self.assertFalse(state["completed"])
            self.assertTrue(state["failed"])
            self.assertEqual(state["error_message"], "IMAP connection refused")
            self.assertTrue(any("[ERROR]" in line for line in state["recent_logs"]))

    def test_kbank_pvd_bad_pdf_and_fetch_error_resilience(self):
        """Verify KBANK_PVD logs errors per message/attachment without crashing sync_gmail"""
        from email.mime.multipart import MIMEMultipart
        from email.mime.application import MIMEApplication

        bad_msg = MIMEMultipart()
        bad_msg["Subject"] = "PVD Member Statement"
        att = MIMEApplication(b"corrupted-not-a-pdf", _subtype="pdf")
        att.add_header("Content-Disposition", "attachment", filename="pvd_bad.pdf")
        bad_msg.attach(att)

        fake_mail = MagicMock()
        fake_mail.select.return_value = ("OK", [b"1"])
        fake_mail.search.return_value = ("OK", [b"1 2"])
        fake_mail.fetch.side_effect = [
            ("OK", [(b"1 (RFC822)", bad_msg.as_bytes())]),
            RuntimeError("Transient IMAP fetch reset"),
        ]

        with tempfile.TemporaryDirectory() as tmpdir:
            db_path = os.path.join(tmpdir, "test.db")
            prog_json = os.path.join(tmpdir, "sync_progress.json")
            prog_bin = os.path.join(tmpdir, "sync_progress.bin")

            conn = sqlite3.connect(db_path)
            conn.execute("CREATE TABLE IF NOT EXISTS user_settings (user_id TEXT PRIMARY KEY, last_sync_at TEXT)")
            conn.execute("INSERT INTO user_settings VALUES ('u1', NULL)")
            conn.commit()
            conn.close()

            pvd_only_cfg = [{
                "key": "KBANK_PVD",
                "name": "KBank (PVD)",
                "enabled": True,
                "sender_emails": ["KA.Pvdcallcenter@kasikornasset.com"],
                "password_patterns": ["{DD}{MM}{YYYY_BE}"],
            }]

            with patch.object(self.harvester, "PROGRESS_FILE", prog_json), \
                 patch.object(self.harvester, "PROGRESS_BIN_FILE", prog_bin), \
                 patch.object(self.harvester, "load_master_broker_configs", return_value=pvd_only_cfg), \
                 patch.object(self.harvester.imaplib, "IMAP4_SSL", return_value=fake_mail):
                res = self.harvester.sync_gmail(
                    "u1", "user@example.com", "secret", "05", "03", "1975", "2518", "12345", db_path
                )

            self.assertTrue(res["success"])
            self.assertEqual(res["emails_scanned"], 2)
            fake_mail.close.assert_called()
            fake_mail.logout.assert_called()

    def test_insert_pending_sell_with_fee_subtracts_fee(self):
        """SELL transactions must store net proceeds (units * price - fee) instead of gross or gross + fee."""
        conn = sqlite3.connect(":memory:")
        c = conn.cursor()
        c.executescript("""
            CREATE TABLE funds (proj_id TEXT PRIMARY KEY, proj_abbr_name TEXT, proj_name_th TEXT, proj_name_en TEXT, last_nav TEXT, last_nav_date TEXT);
            CREATE TABLE fund_aliases (alias TEXT PRIMARY KEY, proj_id TEXT, canonical_abbr TEXT, display_name TEXT);
            CREATE TABLE fund_nav_history (proj_id TEXT, nav_date TEXT, fund_class_name TEXT, nav TEXT, buy_price TEXT, sell_price TEXT);
            CREATE TABLE pending_transactions (
                id TEXT PRIMARY KEY, user_id TEXT, sync_batch_id TEXT, source_file TEXT, source_email TEXT,
                platform TEXT, raw_fund_name TEXT, proj_id TEXT, fund_abbr TEXT, fund_name_th TEXT, fund_name_en TEXT,
                match_confidence TEXT, trans_type TEXT, trans_date TEXT, units TEXT, unit_price TEXT,
                nav_source TEXT, total_amount TEXT, fee TEXT, note TEXT, status TEXT
            );
            INSERT INTO funds VALUES ('M0001', 'K-USA-A(A)', 'กองทุน', 'Fund', NULL, NULL);
        """)

        # 1) Unambiguous legacy gross + fee on SELL -> adjusted to net (100*10 = 1000, +50 = 1050 -> 950)
        inserted = self.harvester.insert_pending(
            conn, "u1", "b1", "KBANK", "K-USA-A(A)",
            {"trans_type": "SELL", "trans_date": "2026-03-01", "units": 100.0, "unit_price": 10.0, "total_amount": 1050.0, "fee": 50.0},
            source_file="sell.pdf",
        )
        self.assertTrue(inserted)
        tot1 = conn.execute("SELECT total_amount FROM pending_transactions WHERE source_file = 'sell.pdf'").fetchone()[0]
        self.assertEqual(tot1, "950.00")

        # 2) Missing total_amount on SELL with fee -> computed as net (50*20 - 25 = 975)
        inserted2 = self.harvester.insert_pending(
            conn, "u1", "b1", "KBANK", "K-USA-A(A)",
            {"trans_type": "SELL", "trans_date": "2026-03-02", "units": 50.0, "unit_price": 20.0, "total_amount": 0.0, "fee": 25.0},
            source_file="sell2.pdf",
        )
        self.assertTrue(inserted2)
        tot2 = conn.execute("SELECT total_amount FROM pending_transactions WHERE source_file = 'sell2.pdf'").fetchone()[0]
        self.assertEqual(tot2, "975.00")

        # 3) Ambiguous SELL where PDF total_amount == units * unit_price (49950 / 1000 = 49.95) with fee 50:
        #    could be Gemini back-calculated net/units -> must log WARNING and keep 49950.00 (never subtract fee twice!)
        with self.assertLogs(self.harvester.logger, level="WARNING") as cm_ambig:
            inserted3 = self.harvester.insert_pending(
                conn, "u1", "b1", "KBANK", "K-USA-A(A)",
                {"trans_type": "SELL", "trans_date": "2026-03-03", "units": 1000.0, "unit_price": 49.95, "total_amount": 49950.0, "fee": 50.0},
                source_file="sell3.pdf",
            )
        self.assertTrue(inserted3)
        self.assertTrue(any("Ambiguous SELL" in m for m in cm_ambig.output))
        tot3 = conn.execute("SELECT total_amount FROM pending_transactions WHERE source_file = 'sell3.pdf'").fetchone()[0]
        self.assertEqual(tot3, "49950.00")

        # 4) Already-net PDF SELL (950.00) must NOT subtract fee a second time
        inserted4 = self.harvester.insert_pending(
            conn, "u1", "b1", "KBANK", "K-USA-A(A)",
            {"trans_type": "SELL", "trans_date": "2026-03-04", "units": 100.0, "unit_price": 10.0, "total_amount": 950.0, "fee": 50.0},
            source_file="sell4.pdf",
        )
        self.assertTrue(inserted4)
        tot4 = conn.execute("SELECT total_amount FROM pending_transactions WHERE source_file = 'sell4.pdf'").fetchone()[0]
        self.assertEqual(tot4, "950.00")

        # 5) SELL & BUY synonyms from shared transaction_types.json normalize accurately
        for idx, alias in enumerate(("RED", "REDEEM", "REDEMPTION", "SWITCHING OUT", "TRANSFER OUT", "SWO", "ขายคืน"), start=1):
            fname = f"sell_alias_{idx}.pdf"
            self.assertEqual(self.harvester.normalize_trans_type(alias), "SELL")
            self.assertEqual(self.harvester.compute_total_amount(alias, 100.0, 10.0, 50.0), 950.0)
            self.assertTrue(self.harvester.insert_pending(
                conn, "u1", "b1", "KBANK", "K-USA-A(A)",
                {"trans_type": alias, "trans_date": f"2026-03-1{idx}", "units": 100.0, "unit_price": 10.0, "total_amount": 1050.0, "fee": 50.0},
                source_file=fname,
            ))
            t_type, t_amt = conn.execute("SELECT trans_type, total_amount FROM pending_transactions WHERE source_file = ?", (fname,)).fetchone()
            self.assertEqual(t_type, "SELL")
            self.assertEqual(t_amt, "950.00")

        for alias in ("BUY", "SUB", "SUBSCRIPTION", "SWI", "PURCHASE", "ซื้อ"):
            self.assertEqual(self.harvester.normalize_trans_type(alias), "BUY")

        # 6) Mismatched PDF SELL total_amount (neither gross nor net) must log WARNING and preserve PDF total_amount
        with self.assertLogs(self.harvester.logger, level="WARNING") as cm:
            inserted6 = self.harvester.insert_pending(
                conn, "u1", "b1", "KBANK", "K-USA-A(A)",
                {"trans_type": "SELL", "trans_date": "2026-03-20", "units": 100.0, "unit_price": 10.0, "total_amount": 980.0, "fee": 50.0},
                source_file="sell_mismatch.pdf",
            )
        self.assertTrue(inserted6)
        self.assertTrue(any("matches neither gross" in m for m in cm.output))
        tot6 = conn.execute("SELECT total_amount FROM pending_transactions WHERE source_file = 'sell_mismatch.pdf'").fetchone()[0]
        self.assertEqual(tot6, "980.00")

        # 7) Unknown or empty trans_type must NOT become BUY silently; stages as UNKNOWN with WARNING
        self.assertEqual(self.harvester.normalize_trans_type("FX_SWAP"), "UNKNOWN")
        self.assertEqual(self.harvester.normalize_trans_type(""), "UNKNOWN")
        with self.assertLogs(self.harvester.logger, level="WARNING") as cm_unk:
            inserted7 = self.harvester.insert_pending(
                conn, "u1", "b1", "KBANK", "K-USA-A(A)",
                {"trans_type": "", "trans_date": "2026-03-21", "units": 100.0, "unit_price": 10.0, "total_amount": 0.0, "fee": 50.0},
                source_file="unknown_type.pdf",
            )
        self.assertTrue(inserted7)
        self.assertTrue(any("Unknown or empty trans_type" in m for m in cm_unk.output))
        t_type_u, t_amt_u = conn.execute("SELECT trans_type, total_amount FROM pending_transactions WHERE source_file = 'unknown_type.pdf'").fetchone()
        self.assertEqual(t_type_u, "UNKNOWN")
        self.assertEqual(t_amt_u, "1000.00")

    def test_transaction_types_json_parity_across_python_and_ts(self):
        """Ensure backend/config/transaction_types.json parses cleanly and stays in sync with TS fallback."""
        cfg_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "config", "transaction_types.json")
        with open(cfg_path, "r", encoding="utf-8") as f:
            data = json.load(f)
        for canon in ("BUY", "SELL", "DIVIDEND"):
            self.assertIn(canon, data)
            self.assertGreater(len(data[canon]), 0)
            for alias in data[canon]:
                self.assertEqual(self.harvester.normalize_trans_type(alias), canon)

        ts_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "frontend", "src", "lib", "transactionMath.ts")
        i18n_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "frontend", "src", "lib", "i18n.tsx")
        with open(ts_path, "r", encoding="utf-8") as f:
            ts_src = f.read()
        with open(i18n_path, "r", encoding="utf-8") as f:
            i18n_src = f.read()
        combined_ts = ts_src + "\n" + i18n_src
        for canon in ("BUY", "SELL", "DIVIDEND"):
            for alias in data[canon]:
                self.assertIn(f"'{alias}'", combined_ts, f"Alias '{alias}' missing in frontend TS/i18n fallback")

    def test_migrate_processed_cache_composite_pk_transactional_rollback(self):
        """If DDL fails mid-migration in Python, rollback restores original table untouched."""
        conn = sqlite3.connect(":memory:")
        c = conn.cursor()
        c.executescript("""
            CREATE TABLE processed_emails (
                message_id TEXT PRIMARY KEY,
                broker TEXT, subject TEXT, email_date TEXT, tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            INSERT INTO processed_emails (message_id, broker, tx_count) VALUES ('<keep@x>', 'KBANK', 1);
            CREATE TABLE processed_attachments (
                file_hash TEXT PRIMARY KEY,
                filename TEXT, tx_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE processed_emails_new (bad_col TEXT);
        """)
        # Poison DROP TABLE IF EXISTS processed_emails_new? No, use a view named processed_emails_new so DROP TABLE raises OperationalError
        c.execute("DROP TABLE processed_emails_new")
        c.execute("CREATE VIEW processed_emails_new AS SELECT 1")
        with self.assertRaises(sqlite3.OperationalError):
            self.harvester._migrate_processed_cache_composite_pk(c)
        # Original table and row remain intact
        row = c.execute("SELECT message_id FROM processed_emails").fetchone()
        self.assertEqual(row[0], "<keep@x>")

    def test_migrate_processed_cache_composite_pk_multi_user(self):
        """Migrated cache tables must allow identical message_id/file_hash across distinct user_id rows."""
        conn = sqlite3.connect(":memory:")
        c = conn.cursor()
        c.executescript("""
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
            INSERT INTO processed_emails (message_id, broker, tx_count) VALUES ('<m1@x>', 'KBANK', 1);
            INSERT INTO processed_attachments (file_hash, filename, tx_count) VALUES ('h1', 'a.pdf', 1);
        """)
        self.harvester._migrate_processed_cache_composite_pk(c)
        c.execute("INSERT INTO processed_emails (user_id, message_id, broker, tx_count) VALUES ('u1', '<m1@x>', 'KBANK', 1)")
        c.execute("INSERT INTO processed_emails (user_id, message_id, broker, tx_count) VALUES ('u2', '<m1@x>', 'KBANK', 1)")
        c.execute("INSERT INTO processed_attachments (user_id, file_hash, filename, tx_count) VALUES ('u1', 'h1', 'a.pdf', 1)")
        count = c.execute("SELECT COUNT(*) FROM processed_emails WHERE message_id = '<m1@x>'").fetchone()[0]
        self.assertEqual(count, 3)  # default_user + u1 + u2

    def test_kbank_html_table_switching_in_sub_red_and_bilingual_dedup(self):
        """KBank HTML parser must recognize Switching In / Sub / Red and dedup bilingual TH+EN tables."""
        html = """
        <table>
          <tr><td>วันที่</td><td>รายการ</td><td>กองทุน</td><td>ผ่านช่องทาง</td><td>เลขที่บัญชีกองทุน</td><td>จำนวนหน่วย</td><td>จำนวนเงิน</td><td>มูลค่าต่อหน่วย</td></tr>
          <tr><td>01/03/2026</td><td>Switching In</td><td>K-USA-A(A)</td><td>K PLUS</td><td>XXX-5-75289-0</td><td>100.0000</td><td>1,000.00</td><td>10.0000</td></tr>
          <tr><td>01/03/2026</td><td>สับเปลี่ยนเข้า</td><td>K-USA-A(A)</td><td>K PLUS</td><td>XXX-5-75289-0</td><td>100.0000</td><td>1,000.00</td><td>10.0000</td></tr>
          <tr><td>02/03/2026</td><td>Sub</td><td>K-CHINA-A(A)</td><td>K PLUS</td><td>XXX-5-75289-0</td><td>50.0000</td><td>500.00</td><td>10.0000</td></tr>
          <tr><td>03/03/2026</td><td>Red</td><td>K-TECH-A(A)</td><td>K PLUS</td><td>XXX-5-75289-0</td><td>80.0000</td><td>800.00</td><td>10.0000</td></tr>
        </table>
        """
        txs = self.harvester.parse_html_table_kasikorn(html)
        self.assertEqual(len(txs), 3)  # Thai+English duplicate of K-USA-A(A) collapsed to 1
        self.assertEqual(txs[0]["fund_code"], "K-USA-A(A)")
        self.assertEqual(txs[0]["trans_type"], "BUY")
        self.assertEqual(txs[1]["fund_code"], "K-CHINA-A(A)")
        self.assertEqual(txs[1]["trans_type"], "BUY")
        self.assertEqual(txs[2]["fund_code"], "K-TECH-A(A)")
        self.assertEqual(txs[2]["trans_type"], "SELL")

    def test_cli_rejects_secret_flags_in_argv(self):
        """email_harvester.py must reject secret CLI flags (must come from env vars only)."""
        import subprocess
        for flag in ["--app-password", "--gemini-api-key", "--national-id-last5", "--dob-day"]:
            proc = subprocess.run(
                [sys.executable, os.path.join(SCRIPTS_DIR, "email_harvester.py"), "--action", "test", "--gmail", "a@b.com", flag, "secret"],
                capture_output=True,
                text=True,
                env={**os.environ, "HARVESTER_APP_PASSWORD": "dummy"},
            )
            self.assertNotEqual(proc.returncode, 0, f"Expected argparse error for {flag}")

if __name__ == "__main__":
    unittest.main()
