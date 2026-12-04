import { describe, it, expect } from 'vitest';
import { formatLiveLog, formatSyncStatusText } from '../lib/logFormatter';

describe('formatLiveLog', () => {
  it('formats pending fund transaction in Thai and English', () => {
    const raw = '2026-11-15 15:49:41 [INFO] [+] [PENDING] Inserted 2026-03-30 SCBS&P500E (1000.00 THB) from 1_686340000249.pdf';
    
    const th = formatLiveLog(raw, 'th');
    expect(th.type).toBe('success');
    expect(th.badgeText).toBe('นำเข้าสำเร็จ');
    expect(th.message).toContain('SCBS&P500E');
    expect(th.message).toContain('1,000.00');
    expect(th.message).toContain('2026-03-30');
    expect(th.timestamp).toBe('15:49:41');

    const en = formatLiveLog(raw, 'en');
    expect(en.type).toBe('success');
    expect(en.badgeText).toBe('Imported');
    expect(en.message).toContain('SCBS&P500E');
    expect(en.message).toContain('1,000.00');
  });

  it('formats stock transaction in Thai and English', () => {
    const raw = '2026-11-15 15:45:57 [INFO] [+] [STOCK] Inserted 2025-12-17 NVDA (0.1798 shares @ $176.12, 992.97 THB) into stock_transactions from Dime_offshore_confirmationNote_DIMEOS20251217024088.pdf';
    
    const th = formatLiveLog(raw, 'th');
    expect(th.type).toBe('stock');
    expect(th.badgeText).toBe('นำเข้าหุ้น');
    expect(th.message).toContain('NVDA');
    expect(th.message).toContain('0.1798');
    expect(th.message).toContain('992.97');

    const en = formatLiveLog(raw, 'en');
    expect(en.type).toBe('stock');
    expect(en.badgeText).toBe('Stock Imported');
    expect(en.message).toContain('NVDA');
  });

  it('formats PDF decryption success', () => {
    const raw = "2026-11-15 15:50:16 [INFO] [SCB] [✓] Decrypted '1_686340000249.pdf' using password '47802'";
    
    const th = formatLiveLog(raw, 'th');
    expect(th.type).toBe('file');
    expect(th.badgeText).toBe('ถอดรหัสสำเร็จ');
    expect(th.message).toContain('1_686340000249.pdf');
    expect(th.platform).toBe('SCB');

    const en = formatLiveLog(raw, 'en');
    expect(en.type).toBe('file');
    expect(en.badgeText).toBe('Decrypted');
  });

  it('formats email scan progress', () => {
    const raw = "2026-11-15 15:44:56 [INFO] [DIME] [41/135] Processing new email: '[Dime!] Confirmation Note'...";
    
    const th = formatLiveLog(raw, 'th');
    expect(th.type).toBe('info');
    expect(th.platform).toBe('DIME');
    expect(th.message).toContain('41/135');

    const en = formatLiveLog(raw, 'en');
    expect(en.type).toBe('info');
    expect(en.message).toContain('41/135');
  });

  it('formats PVD snapshot sync', () => {
    const raw = "2026-11-15 15:40:00 [INFO] [KBANK_PVD] [✓] Synced latest PVD positions (As of 2026-09-30): 3 policies, Total Value: 407250.92 THB (from pvd.pdf)";
    
    const th = formatLiveLog(raw, 'th');
    expect(th.type).toBe('pvd');
    expect(th.badgeText).toBe('ซิงค์ PVD สำเร็จ');
    expect(th.message).toContain('407,250.92');

    const en = formatLiveLog(raw, 'en');
    expect(en.type).toBe('pvd');
    expect(en.badgeText).toBe('PVD Synced');
  });

  it('formats rate limit warnings and errors', () => {
    const rawWarn = "2026-11-15 15:40:00 [WARNING] Rate limit reached. Waiting 15 seconds before retry...";
    const thWarn = formatLiveLog(rawWarn, 'th');
    expect(thWarn.type).toBe('warning');
    expect(thWarn.message).toContain('15');

    const rawErr = "2026-11-15 15:40:00 [ERROR] [✗] Failed to parse statement.pdf via AI";
    const thErr = formatLiveLog(rawErr, 'th');
    expect(thErr.type).toBe('error');
    expect(thErr.badgeText).toBe('ข้อผิดพลาด');
  });

  it('formats fund names with spaces and SEC NAV adjustment', () => {
    const rawFundSpace = '2026-11-15 17:16:48 [INFO] [+] [PENDING] Inserted 2024-01-29 ONE EUROPEAN EQUITY FUND (150.00 THB) from ttb confirmation note e-statement 31-Jan-2024.pdf';
    const thFund = formatLiveLog(rawFundSpace, 'th');
    expect(thFund.type).toBe('success');
    expect(thFund.badgeText).toBe('นำเข้าสำเร็จ');
    expect(thFund.message).toContain('ONE EUROPEAN EQUITY FUND');
    expect(thFund.message).toContain('150.00');

    const rawNav = '2026-11-15 17:16:48 [INFO] [PENDING] Using SEC NAV 10.8265 instead of raw price 15.6770 for TMBGET8 on 2023-12-28';
    const thNav = formatLiveLog(rawNav, 'th');
    expect(thNav.badgeText).toBe('SEC NAV');
    expect(thNav.message).toContain('10.8265');
    expect(thNav.message).toContain('TMBGET8');
  });

  it('formats No messages found, KBANK_PVD, and DIME_STOCK logs in TH and EN', () => {
    const noMsgRaw = '2026-11-15 15:40:00 [INFO] No messages found for KBANK.';
    const noMsgTh = formatLiveLog(noMsgRaw, 'th');
    const noMsgEn = formatLiveLog(noMsgRaw, 'en');
    expect(noMsgTh.type).toBe('skip');
    expect(noMsgTh.platform).toBe('KBANK');
    expect(noMsgTh.badgeText).toBe('ไม่พบอีเมล');
    expect(noMsgEn.badgeText).toBe('No Emails');
    expect(noMsgEn.message).toBe('No messages found for KBANK');

    const pvdProcRaw = '2026-11-15 15:40:00 [INFO] [KBANK_PVD] Processing Provident Fund (PVD) Member Statements via Latest Position Snapshot...';
    const pvdProcEn = formatLiveLog(pvdProcRaw, 'en');
    expect(pvdProcEn.type).toBe('pvd');
    expect(pvdProcEn.platform).toBe('KBANK_PVD');
    expect(pvdProcEn.badgeText).toBe('PVD Scan');

    const dimeSnapRaw = '2026-11-15 15:40:00 [INFO] [DIME_STOCK] Synced 4 positions';
    const dimeSnapTh = formatLiveLog(dimeSnapRaw, 'th');
    const dimeSnapEn = formatLiveLog(dimeSnapRaw, 'en');
    expect(dimeSnapTh.type).toBe('stock');
    expect(dimeSnapTh.platform).toBe('DIME_STOCK');
    expect(dimeSnapTh.message).toContain('4');
    expect(dimeSnapEn.badgeText).toBe('Dime! Stock');
    expect(dimeSnapEn.message).toContain('4 positions');
  });

  it('translates Python status_text strings cleanly via formatSyncStatusText in TH and EN', () => {
    const cases: [string, string, string][] = [
      ['กำลังเชื่อมต่อกับ Gmail และตรวจสอบบัญชี...', 'กำลังเชื่อมต่อกับ Gmail และตรวจสอบบัญชี...', 'Connecting to Gmail and verifying account...'],
      ['เริ่มการสแกนอีเมล...', 'เริ่มการสแกนอีเมล...', 'Starting email scan...'],
      ['กำลังค้นหาอีเมลของ KBANK...', 'กำลังค้นหาอีเมลของ KBANK...', 'Searching emails for KBANK...'],
      ['ไม่พบอีเมลของ TTB', 'ไม่พบอีเมลของ TTB', 'No emails found for TTB'],
      ['[DIME] พบ 12 อีเมล', '[DIME] พบ 12 อีเมล', '[DIME] Found 12 emails'],
      ['[KBANK] เกิดข้อผิดพลาดในการค้นหาอีเมล', '[KBANK] เกิดข้อผิดพลาดในการค้นหาอีเมล', '[KBANK] Error searching emails'],
      ['[KBANK_PVD] [1/3] กำลังตรวจสอบรายงาน PVD...', '[KBANK_PVD] [1/3] กำลังตรวจสอบรายงาน PVD...', '[KBANK_PVD] [1/3] Checking Provident Fund (PVD) statement...'],
      ['[SCB] [3/10] ข้ามอีเมลที่เคยสแกนแล้ว', '[SCB] [3/10] ข้ามอีเมลที่เคยสแกนแล้ว', '[SCB] [3/10] Skipped previously scanned email'],
      ['เกิดข้อผิดพลาด: IMAP timeout', 'เกิดข้อผิดพลาด: IMAP timeout', 'Error: IMAP timeout'],
      ['การสแกนและนำเข้าข้อมูลเสร็จสิ้นเรียบร้อยแล้ว', 'การสแกนและนำเข้าข้อมูลเสร็จสิ้นเรียบร้อยแล้ว', 'Email scan and import completed successfully'],
      ['การสแกนถูกยกเลิกโดยผู้ใช้งาน', 'การสแกนถูกยกเลิกโดยผู้ใช้งาน', 'Email scan was cancelled by user'],
    ];

    for (const [input, expectedTh, expectedEn] of cases) {
      expect(formatSyncStatusText(input, 'th')).toBe(expectedTh);
      expect(formatSyncStatusText(input, 'en')).toBe(expectedEn);
      expect(/[\u0E00-\u0E7F]/.test(formatSyncStatusText(input, 'en'))).toBe(false);
    }
  });
});
