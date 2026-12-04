export type LogType = 'success' | 'stock' | 'file' | 'info' | 'skip' | 'pvd' | 'warning' | 'error' | 'complete';

export interface FormattedLog {
  raw: string;
  timestamp?: string;
  type: LogType;
  platform?: string;
  badgeText: string;
  badgeClass: string;
  message: string;
}

function formatAmount(val: string | number): string {
  const n = typeof val === 'number' ? val : parseFloat(val.replace(/,/g, ''));
  if (isNaN(n)) return String(val);
  return n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

export function formatLiveLog(rawLog: string, locale: 'th' | 'en' = 'th'): FormattedLog {
  const isTh = locale === 'th';
  
  // 1. Extract optional timestamp (e.g. "2026-11-15 15:49:41" or "[15:49:41]")
  let timestamp: string | undefined;
  const tsMatch = rawLog.match(/^(?:(\d{4}-\d{2}-\d{2}\s+)?(\d{2}:\d{2}:\d{2})|\[(\d{2}:\d{2}:\d{2})\])/);
  if (tsMatch) {
    timestamp = tsMatch[2] || tsMatch[3];
  }

  // 2. Extract platform tag if present e.g. "[TTB]", "[SCB]", "[DIME]", "[KBANK]"
  let platform: string | undefined;
  const platMatch = rawLog.match(/\[(TTB|SCB|DIME|KBANK|KBANK_PVD|DIME_STOCK)\]/i);
  if (platMatch) {
    platform = platMatch[1].toUpperCase();
  } else {
    const wordPlat = rawLog.match(/\b(TTB|SCB|DIME|KBANK|KBank|K-Asset)\b/i);
    if (wordPlat) {
      platform = wordPlat[1].toUpperCase();
    }
  }

  // A. Pending Mutual Fund Transaction Inserted
  // e.g. "[+] [PENDING] Inserted 2026-03-30 SCBS&P500E (1000.00 THB) from 1_686340000249.pdf"
  // or "[+] [PENDING] Inserted 2024-01-29 ONE EUROPEAN EQUITY FUND (150.00 THB) from ttb confirmation note e-statement 31-Jan-2024.pdf"
  const pendingMatch = rawLog.match(/\[\+\]\s+\[PENDING\]\s+Inserted\s+(\d{4}-\d{2}-\d{2})\s+(.+?)\s+\(([\d,.]+)\s+THB\)/i);
  if (pendingMatch) {
    const [, date, fund, amount] = pendingMatch;
    const formattedAmt = formatAmount(amount);
    return {
      raw: rawLog,
      timestamp,
      type: 'success',
      platform,
      badgeText: isTh ? 'นำเข้าสำเร็จ' : 'Imported',
      badgeClass: 'bg-emerald-100 text-emerald-800 border border-emerald-300 dark:bg-emerald-950 dark:text-emerald-300 dark:border-emerald-500/80 font-bold',
      message: isTh
        ? `บันทึกรายการกองทุน ${fund} ยอด ฿${formattedAmt} (วันที่ ${date})`
        : `Imported fund ${fund} amount THB ${formattedAmt} (Date: ${date})`,
    };
  }

  // A2. SEC NAV Price Adjustment
  // e.g. "[INFO] [PENDING] Using SEC NAV 10.8265 instead of raw price 15.6770 for TMBGET8 on 2023-12-28"
  const navAdjMatch = rawLog.match(/Using SEC NAV\s+([\d.]+)\s+instead of raw price\s+([\d.]+)\s+for\s+([^\s]+)(?:\s+on\s+(\d{4}-\d{2}-\d{2}))?/i);
  if (navAdjMatch) {
    const [, secNav, rawPrice, fund, date] = navAdjMatch;
    return {
      raw: rawLog,
      timestamp,
      type: 'info',
      platform,
      badgeText: isTh ? 'SEC NAV' : 'SEC NAV',
      badgeClass: 'bg-blue-100 text-blue-800 border border-blue-300 dark:bg-blue-950 dark:text-blue-300 dark:border-blue-500/80 font-bold',
      message: isTh
        ? `ปรับราคา NAV เป็น ${secNav} (เดิม ${rawPrice}) สำหรับกองทุน ${fund}${date ? ` (วันที่ ${date})` : ''}`
        : `Using SEC NAV ${secNav} (raw ${rawPrice}) for ${fund}${date ? ` (${date})` : ''}`,
    };
  }

  // A3. Harvest Initialization & Batch Staging
  if (rawLog.includes('Generated Staging Batch ID:') || rawLog.includes('Starting Gmail harvest')) {
    const isStart = rawLog.includes('Starting Gmail harvest');
    return {
      raw: rawLog,
      timestamp,
      type: 'info',
      platform: platform || 'SYNC',
      badgeText: isStart ? (isTh ? 'เริ่มสแกน' : 'Start Sync') : (isTh ? 'สร้างแบทช์' : 'Batch Created'),
      badgeClass: 'bg-indigo-100 text-indigo-800 border border-indigo-300 dark:bg-indigo-950 dark:text-indigo-300 dark:border-indigo-500/80 font-bold',
      message: isStart
        ? (isTh ? 'เริ่มต้นการดึงข้อมูลจากกล่องจดหมาย Gmail...' : 'Starting Gmail statement harvest...')
        : (isTh ? `สร้างชุดข้อมูลนำเข้า (Batch: ${rawLog.replace(/.*Generated Staging Batch ID:\s*/i, '').trim()})` : rawLog.replace(/.*\[INFO\]\s*/i, '')),
    };
  }

  // A4. Gmail Login Success
  const loginMatch = rawLog.match(/เข้าสู่ระบบ Gmail\s*\(([^)]+)\)\s*สำเร็จ/i);
  if (loginMatch) {
    const [, emailAddr] = loginMatch;
    return {
      raw: rawLog,
      timestamp,
      type: 'info',
      platform: platform || 'SYNC',
      badgeText: isTh ? 'เชื่อมต่อแล้ว' : 'Connected',
      badgeClass: 'bg-emerald-100 text-emerald-800 border border-emerald-300 dark:bg-emerald-950 dark:text-emerald-300 dark:border-emerald-500/80 font-bold',
      message: isTh
        ? `เข้าสู่ระบบ Gmail (${emailAddr}) สำเร็จ`
        : `Signed in to Gmail (${emailAddr}) successfully`,
    };
  }

  // B. Stock Transaction Inserted
  // e.g. "[+] [STOCK] Inserted 2025-12-17 NVDA (0.1798 shares @ $176.12, 992.97 THB) into stock_transactions from Dime_offshore_...pdf"
  const stockMatch = rawLog.match(/\[\+\]\s+\[STOCK\]\s+Inserted\s+(\d{4}-\d{2}-\d{2})\s+([A-Z0-9]+)\s+\(([\d.]+)\s+shares\s+@\s+\$([\d.]+),\s+([\d.]+)\s+THB\)/i);
  if (stockMatch) {
    const [, date, ticker, shares, priceUsd, amountThb] = stockMatch;
    const formattedThb = formatAmount(amountThb);
    return {
      raw: rawLog,
      timestamp,
      type: 'stock',
      platform: platform || 'DIME',
      badgeText: isTh ? 'นำเข้าหุ้น' : 'Stock Imported',
      badgeClass: 'bg-cyan-100 text-cyan-800 border border-cyan-300 dark:bg-cyan-950 dark:text-cyan-300 dark:border-cyan-500/80 font-bold',
      message: isTh
        ? `บันทึกหุ้น ${ticker} จำนวน ${shares} หุ้น @ $${priceUsd} (ยอด ฿${formattedThb}, วันที่ ${date})`
        : `Imported stock ${ticker} (${shares} shares @ $${priceUsd}, THB ${formattedThb}, Date: ${date})`,
    };
  }

  // C. PVD Positions Synced & KBANK_PVD Snapshots
  // e.g. "[KBANK_PVD] [✓] Synced latest PVD positions (As of 2026-09-30): 3 policies, Total Value: 407250.92 THB"
  const pvdMatch = rawLog.match(/Synced latest PVD positions.*?As of (\d{4}-\d{2}-\d{2})\)?:\s+(\d+)\s+policies.*?Total Value:\s+([\d.]+)\s+THB/i);
  if (pvdMatch) {
    const [, asOfDate, count, totalVal] = pvdMatch;
    const formattedVal = formatAmount(totalVal);
    return {
      raw: rawLog,
      timestamp,
      type: 'pvd',
      platform: 'KBANK_PVD',
      badgeText: isTh ? 'ซิงค์ PVD สำเร็จ' : 'PVD Synced',
      badgeClass: 'bg-teal-100 text-teal-800 border border-teal-300 dark:bg-teal-950 dark:text-teal-300 dark:border-teal-500/80 font-bold',
      message: isTh
        ? `ซิงค์ข้อมูลกองทุนสำรองเลี้ยงชีพ PVD (${count} นโยบาย, มูลค่ารวม ฿${formattedVal}, ณ วันที่ ${asOfDate})`
        : `Synced Provident Fund snapshot (${count} policies, total THB ${formattedVal}, as of ${asOfDate})`,
    };
  }

  // C2. [KBANK_PVD] Processing / No active policies (non-error)
  if (platform === 'KBANK_PVD' && !rawLog.includes('[ERROR]') && !rawLog.includes('[✗]') && !rawLog.includes('Failed to')) {
    if (rawLog.includes('No active PVD policies')) {
      return {
        raw: rawLog,
        timestamp,
        type: 'pvd',
        platform: 'KBANK_PVD',
        badgeText: 'PVD',
        badgeClass: 'bg-teal-100 text-teal-800 border border-teal-300 dark:bg-teal-950 dark:text-teal-300 dark:border-teal-500/80 font-bold',
        message: isTh
          ? 'ไม่พบข้อมูลนโยบายกองทุนสำรองเลี้ยงชีพ (PVD) ในเอกสารรอบนี้'
          : 'No active Provident Fund (PVD) policies extracted',
      };
    }
    if (rawLog.includes('Processing Provident Fund') || rawLog.includes('Latest Position Snapshot')) {
      return {
        raw: rawLog,
        timestamp,
        type: 'pvd',
        platform: 'KBANK_PVD',
        badgeText: isTh ? 'สแกน PVD' : 'PVD Scan',
        badgeClass: 'bg-teal-100 text-teal-800 border border-teal-300 dark:bg-teal-950 dark:text-teal-300 dark:border-teal-500/80 font-bold',
        message: isTh
          ? 'กำลังประมวลผลใบแจ้งยอดกองทุนสำรองเลี้ยงชีพ (PVD)...'
          : 'Processing Provident Fund (PVD) statements...',
      };
    }
  }

  // C3. [DIME_STOCK] Snapshots (non-error)
  if (platform === 'DIME_STOCK' && !rawLog.includes('[ERROR]') && !rawLog.includes('[✗]') && !rawLog.includes('Failed to')) {
    const dimeSnapshotMatch = rawLog.match(/(?:Synced|Snapshot).*?(\d+)\s+(?:positions?|stocks?|holdings?)/i);
    if (dimeSnapshotMatch) {
      const count = dimeSnapshotMatch[1];
      return {
        raw: rawLog,
        timestamp,
        type: 'stock',
        platform: 'DIME_STOCK',
        badgeText: isTh ? 'ซิงค์หุ้น Dime!' : 'Dime! Stock',
        badgeClass: 'bg-cyan-100 text-cyan-800 border border-cyan-300 dark:bg-cyan-950 dark:text-cyan-300 dark:border-cyan-500/80 font-bold',
        message: isTh
          ? `ซิงค์ข้อมูลพอร์ตหุ้นต่างประเทศ Dime! (${count} รายการ)`
          : `Synced Dime! offshore stock snapshot (${count} positions)`,
      };
    }
  }

  // D. Regex Fast-Path parsed
  const regexFastMatch = rawLog.match(/Regex Fast-Path parsed\s+(\d+)\s+transactions from\s+'([^']+)'/i);
  if (regexFastMatch) {
    const [, count, filename] = regexFastMatch;
    return {
      raw: rawLog,
      timestamp,
      type: 'success',
      platform,
      badgeText: isTh ? 'อ่านสำเร็จ (0 Token)' : 'Fast-Path Parsed',
      badgeClass: 'bg-emerald-100 text-emerald-800 border border-emerald-300 dark:bg-emerald-950 dark:text-emerald-300 dark:border-emerald-500/80 font-bold',
      message: isTh
        ? `อ่านข้อมูลสำเร็จ ${count} รายการจากไฟล์ ${filename} (Fast-Path 0 Tokens)`
        : `Parsed ${count} transactions from ${filename} via Fast-Path (0 Tokens)`,
    };
  }

  // E. Decrypted PDF File
  // e.g. "[✓] Decrypted '1_686340000249.pdf' using password '47802'"
  const decryptMatch = rawLog.match(/\[[✓\u2713]\]\s+Decrypted\s+'([^']+)'(?:\s+using password\s+'([^']+)')?/i);
  if (decryptMatch) {
    const [, filename, pwd] = decryptMatch;
    return {
      raw: rawLog,
      timestamp,
      type: 'file',
      platform,
      badgeText: isTh ? 'ถอดรหัสสำเร็จ' : 'Decrypted',
      badgeClass: 'bg-amber-100 text-amber-800 border border-amber-300 dark:bg-amber-950 dark:text-amber-300 dark:border-amber-500/80 font-bold',
      message: isTh
        ? `ถอดรหัสและเปิดไฟล์ PDF สำเร็จ: ${filename}${pwd ? ` (รหัสผ่าน: ${pwd})` : ''}`
        : `Successfully decrypted PDF statement: ${filename}${pwd ? ` (pwd: ${pwd})` : ''}`,
    };
  }

  // F. Queuing or Found New Attachment
  const queueMatch = rawLog.match(/(?:Queuing attachment|Found attachment)\s+'([^']+)'/i);
  if (queueMatch) {
    const [, filename] = queueMatch;
    return {
      raw: rawLog,
      timestamp,
      type: 'file',
      platform,
      badgeText: isTh ? 'ส่งเข้าคิวถอดรหัส' : 'Queued PDF',
      badgeClass: 'bg-amber-100 text-amber-800 border border-amber-300 dark:bg-amber-950 dark:text-amber-300 dark:border-amber-500/80 font-bold',
      message: isTh
        ? `ส่งไฟล์ ${filename} เข้าคิวถอดรหัสและอ่านข้อมูล (ระบบคู่ขนาน)`
        : `Queued ${filename} for parallel decryption and parsing`,
    };
  }

  // G. Scanning or Processing email
  // e.g. "[DIME] [41/135] Processing new email: '[Dime!] Confirmation Note'..."
  const scanMatch = rawLog.match(/\[(\d+)\/(\d+)\]\s+(?:Processing new email:\s+'([^']+)'|([^.\n]+))/i);
  if (scanMatch) {
    const [, current, total, subject1, subject2] = scanMatch;
    let subj = subject1 || subject2 || '';
    if (!isTh && subj.includes('กำลังตรวจสอบรายงานกองทุนสำรองเลี้ยงชีพ')) {
      subj = 'Checking Provident Fund (PVD) statement';
    }
    return {
      raw: rawLog,
      timestamp,
      type: 'info',
      platform,
      badgeText: isTh ? 'กำลังสแกน' : 'Scanning',
      badgeClass: 'bg-indigo-100 text-indigo-800 border border-indigo-300 dark:bg-indigo-950 dark:text-indigo-300 dark:border-indigo-500/80 font-bold',
      message: isTh
        ? `กำลังตรวจสอบอีเมลฉบับที่ ${current}/${total}${subj ? `: ${subj}` : ''}`
        : `Scanning email ${current}/${total}${subj ? `: ${subj}` : ''}`,
    };
  }

  // H. Searching for emails
  const searchMatch = rawLog.match(/(?:Searching for\s+(\w+)\s+emails from\s+([^\s.]+)|กำลังค้นหาอีเมลจาก\s+([^\s.]+))/i);
  if (searchMatch) {
    const broker = searchMatch[1] || platform || '';
    const emailAddr = searchMatch[2] || searchMatch[3] || '';
    return {
      raw: rawLog,
      timestamp,
      type: 'info',
      platform: broker || platform,
      badgeText: isTh ? 'ค้นหาอีเมล' : 'Searching',
      badgeClass: 'bg-indigo-100 text-indigo-800 border border-indigo-300 dark:bg-indigo-950 dark:text-indigo-300 dark:border-indigo-500/80 font-bold',
      message: isTh
        ? `กำลังค้นหาอีเมลของ ${broker || 'สถาบัน'} จาก ${emailAddr}...`
        : `Searching for ${broker || ''} emails from ${emailAddr}...`,
    };
  }

  // I. Found N emails for broker
  const foundMatch = rawLog.match(/(?:Found\s+(\d+)\s+emails for\s+([A-Z0-9_]+)|พบ\s+(\d+)\s+อีเมล)/i);
  if (foundMatch) {
    const count = foundMatch[1] || foundMatch[3];
    const broker = foundMatch[2] || platform || '';
    return {
      raw: rawLog,
      timestamp,
      type: 'info',
      platform: broker || platform,
      badgeText: isTh ? 'พบอีเมล' : 'Found Emails',
      badgeClass: 'bg-sky-100 text-sky-800 border border-sky-300 dark:bg-sky-950 dark:text-sky-300 dark:border-sky-500/80 font-bold',
      message: isTh
        ? `พบ ${count} อีเมลของ ${broker || 'สถาบัน'} กำลังเริ่มตรวจสอบรายการ...`
        : `Found ${count} emails for ${broker || ''}. Scanning transactions...`,
    };
  }

  // I2. No messages found for broker
  const noMsgMatch = rawLog.match(/(?:No messages found for\s+([A-Z0-9_]+)\.?|ไม่พบอีเมลใหม่ในกล่องข้อความ|ไม่พบอีเมลของ\s+([A-Z0-9_]+))/i);
  if (noMsgMatch) {
    const broker = (noMsgMatch[1] || noMsgMatch[2] || platform || '').toUpperCase();
    return {
      raw: rawLog,
      timestamp,
      type: 'skip',
      platform: broker || platform,
      badgeText: isTh ? 'ไม่พบอีเมล' : 'No Emails',
      badgeClass: 'bg-slate-200 text-slate-800 border border-slate-300 dark:bg-slate-900 dark:text-slate-300 dark:border-slate-700 font-medium',
      message: isTh
        ? `ไม่พบอีเมลใหม่สำหรับ ${broker || 'สถาบันนี้'}`
        : `No messages found for ${broker || 'this broker'}`,
    };
  }

  // J. Skipping already-processed email
  if (rawLog.includes('Skipping already-processed email') || rawLog.includes('ข้ามอีเมลที่เคยสแกนแล้ว')) {
    return {
      raw: rawLog,
      timestamp,
      type: 'skip',
      platform,
      badgeText: isTh ? 'ข้ามรายการซ้ำ' : 'Skipped',
      badgeClass: 'bg-slate-200 text-slate-800 border border-slate-300 dark:bg-slate-900 dark:text-slate-300 dark:border-slate-700 font-medium',
      message: isTh
        ? 'ข้ามอีเมลที่เคยประมวลผลแล้ว (Fast-Check 0 Tokens)'
        : 'Skipping previously processed email (Fast-Check 0 Tokens)',
    };
  }

  // K. Rate limit or 429 warning
  if (rawLog.includes('Rate limit') || rawLog.includes('429') || rawLog.includes('[WARNING]')) {
    const waitSec = rawLog.match(/(\d+)\s+seconds/i);
    return {
      raw: rawLog,
      timestamp,
      type: 'warning',
      platform,
      badgeText: isTh ? 'รอโควตา API' : 'Rate Limit',
      badgeClass: 'bg-amber-100 text-amber-800 border border-amber-300 dark:bg-amber-900/90 dark:text-amber-200 dark:border-amber-400 font-bold',
      message: isTh
        ? `ถึงขีดจำกัดความเร็ว API ชั่วคราว กำลังรอ ${waitSec ? waitSec[1] : '15'} วินาทีเพื่อลองใหม่...`
        : `Rate limit reached. Backing off for ${waitSec ? waitSec[1] : '15'}s before retry...`,
    };
  }

  // L. Error or Failure
  if (rawLog.includes('[ERROR]') || rawLog.includes('[✗]') || rawLog.includes('Failed to')) {
    let errMsg = rawLog.replace(/.*?\[ERROR\]\s*/i, '').replace(/.*?\[✗\]\s*/i, '');
    if (!isTh) {
      errMsg = errMsg.replace(/ค้นหาอีเมลไม่สำเร็จ:/g, 'Failed to search emails:');
    }
    return {
      raw: rawLog,
      timestamp,
      type: 'error',
      platform,
      badgeText: isTh ? 'ข้อผิดพลาด' : 'Error',
      badgeClass: 'bg-rose-100 text-rose-800 border border-rose-300 dark:bg-rose-950 dark:text-rose-300 dark:border-rose-500/80 font-bold',
      message: errMsg,
    };
  }

  // L2. Cancelled by user
  if (rawLog.includes('ถูกยกเลิกโดยผู้ใช้') || rawLog.includes('cancelled by user')) {
    return {
      raw: rawLog,
      timestamp,
      type: 'warning',
      platform: platform || 'SYNC',
      badgeText: isTh ? 'ถูกยกเลิก' : 'Cancelled',
      badgeClass: 'bg-amber-100 text-amber-800 border border-amber-300 dark:bg-amber-900/90 dark:text-amber-200 dark:border-amber-400 font-bold',
      message: isTh
        ? 'การสแกนอีเมลถูกยกเลิกโดยผู้ใช้งาน'
        : 'Email scan was cancelled by user',
    };
  }

  // M. Completion Notice
  if (rawLog.includes('COMPLETED') || rawLog.includes('เสร็จสิ้น') || rawLog.includes('สำเร็จ!') || rawLog.includes('🎉')) {
    return {
      raw: rawLog,
      timestamp,
      type: 'complete',
      platform,
      badgeText: isTh ? 'เสร็จสมบูรณ์' : 'Completed',
      badgeClass: 'bg-emerald-100 text-emerald-800 border border-emerald-300 dark:bg-emerald-900 dark:text-emerald-100 dark:border-emerald-400 font-bold',
      message: isTh
        ? 'การสแกนกล่องจดหมายและประมวลผลเอกสารเสร็จสมบูรณ์เรียบร้อยแล้ว'
        : 'Email harvest and document analysis completed successfully',
    };
  }

  // Fallback: Clean Technical Line with High Contrast
  const cleanMessage = rawLog.replace(/^\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\s+\[\w+\]\s*/, '').replace(/^\[\d{2}:\d{2}:\d{2}\]\s*/, '');
  return {
    raw: rawLog,
    timestamp,
    type: 'info',
    platform,
    badgeText: isTh ? 'บันทึก' : 'Log',
    badgeClass: 'bg-slate-200 text-slate-800 border border-slate-300 dark:bg-slate-900 dark:text-slate-200 dark:border-slate-700 font-semibold',
    message: cleanMessage,
  };
}

/**
 * Translates backend status_text strings (from Python email_harvester.py or Rust handlers)
 * cleanly into Thai or English.
 */
export function formatSyncStatusText(statusText: string | undefined, locale: 'th' | 'en' = 'th'): string {
  const isTh = locale === 'th';
  if (!statusText || !statusText.trim()) {
    return isTh ? 'กำลังเตรียมข้อมูล...' : 'Preparing sync...';
  }

  const trimmed = statusText.trim();

  if (trimmed === 'ยังไม่มีการสแกน') {
    return isTh ? 'ยังไม่มีการสแกน' : 'No scan started yet';
  }

  if (
    trimmed.includes('กำลังเชื่อมต่อกับ Gmail') ||
    trimmed.includes('กำลังเริ่มต้นระบบและเชื่อมต่อ Gmail')
  ) {
    return isTh
      ? 'กำลังเชื่อมต่อกับ Gmail และตรวจสอบบัญชี...'
      : 'Connecting to Gmail and verifying account...';
  }

  if (trimmed === 'เริ่มการสแกนอีเมล...') {
    return isTh ? 'เริ่มการสแกนอีเมล...' : 'Starting email scan...';
  }

  const searchingMatch = trimmed.match(/^กำลังค้นหาอีเมลของ\s+(.+?)\.\.\.$/);
  if (searchingMatch) {
    const broker = searchingMatch[1].trim();
    return isTh ? `กำลังค้นหาอีเมลของ ${broker}...` : `Searching emails for ${broker}...`;
  }

  const notFoundMatch = trimmed.match(/^ไม่พบอีเมลของ\s+(.+)$/);
  if (notFoundMatch) {
    const broker = notFoundMatch[1].trim();
    return isTh ? `ไม่พบอีเมลของ ${broker}` : `No emails found for ${broker}`;
  }

  const foundCountMatch = trimmed.match(/^\[([^\]]+)\]\s+พบ\s+(\d+)\s+อีเมล$/);
  if (foundCountMatch) {
    const [, broker, count] = foundCountMatch;
    return isTh ? `[${broker}] พบ ${count} อีเมล` : `[${broker}] Found ${count} emails`;
  }

  const searchErrMatch = trimmed.match(/^\[([^\]]+)\]\s+เกิดข้อผิดพลาดในการค้นหาอีเมล$/);
  if (searchErrMatch) {
    const [, broker] = searchErrMatch;
    return isTh
      ? `[${broker}] เกิดข้อผิดพลาดในการค้นหาอีเมล`
      : `[${broker}] Error searching emails`;
  }

  const pvdCheckingMatch = trimmed.match(/^\[([^\]]+)\]\s+\[(\d+)\/(\d+)\]\s+กำลังตรวจสอบรายงาน PVD\.\.\.$/);
  if (pvdCheckingMatch) {
    const [, broker, current, total] = pvdCheckingMatch;
    return isTh
      ? `[${broker}] [${current}/${total}] กำลังตรวจสอบรายงาน PVD...`
      : `[${broker}] [${current}/${total}] Checking Provident Fund (PVD) statement...`;
  }

  const skipEmailMatch = trimmed.match(/^\[([^\]]+)\]\s+\[(\d+)\/(\d+)\]\s+ข้ามอีเมลที่เคยสแกนแล้ว$/);
  if (skipEmailMatch) {
    const [, broker, current, total] = skipEmailMatch;
    return isTh
      ? `[${broker}] [${current}/${total}] ข้ามอีเมลที่เคยสแกนแล้ว`
      : `[${broker}] [${current}/${total}] Skipped previously scanned email`;
  }

  const processingSubjectMatch = trimmed.match(/^\[([^\]]+)\]\s+\[(\d+)\/(\d+)\]\s+(.+)$/);
  if (processingSubjectMatch) {
    const [, broker, current, total, subject] = processingSubjectMatch;
    return `[${broker}] [${current}/${total}] ${subject}`;
  }

  const genericErrMatch = trimmed.match(/^เกิดข้อผิดพลาด:\s*(.+)$/);
  if (genericErrMatch) {
    const [, errDetail] = genericErrMatch;
    return isTh ? `เกิดข้อผิดพลาด: ${errDetail}` : `Error: ${errDetail}`;
  }

  if (trimmed.includes('การสแกนและนำเข้าข้อมูลเสร็จสิ้นเรียบร้อยแล้ว')) {
    return isTh
      ? 'การสแกนและนำเข้าข้อมูลเสร็จสิ้นเรียบร้อยแล้ว'
      : 'Email scan and import completed successfully';
  }

  if (trimmed.includes('การสแกนถูกยกเลิกโดยผู้ใช้งาน')) {
    return isTh
      ? 'การสแกนถูกยกเลิกโดยผู้ใช้งาน'
      : 'Email scan was cancelled by user';
  }

  return trimmed;
}

const BACKEND_MESSAGE_MAP_EN: Record<string, string> = {
  'เชื่อมต่อ Gmail IMAP สำเร็จ': 'Connected to Gmail IMAP successfully',
  'กรุณากรอก Gmail Account': 'Please enter your Gmail Account',
  'กรุณากรอก Gmail App Password': 'Please enter your Gmail App Password',
  'การสแกนกำลังทำงานอยู่แล้ว': 'Email scan is already running',
  'ยังไม่ได้ตั้งค่า Gmail Account ใน Settings': 'Gmail Account is not configured in Settings',
  'ยังไม่ได้ตั้งค่า Gmail App Password ใน Settings': 'Gmail App Password is not configured in Settings',
  'เริ่มการสแกนอีเมลเรียบร้อยแล้ว': 'Email scan started successfully',
  'ยกเลิกการสแกนอีเมลเรียบร้อยแล้ว': 'Email scan cancelled successfully',
};

export function translateBackendMessage(msg: string | undefined, locale: 'th' | 'en' = 'th'): string | undefined {
  if (!msg) return msg;
  if (locale === 'th') return msg;
  const trimmed = msg.trim();
  if (BACKEND_MESSAGE_MAP_EN[trimmed]) {
    return BACKEND_MESSAGE_MAP_EN[trimmed];
  }
  for (const [th, en] of Object.entries(BACKEND_MESSAGE_MAP_EN)) {
    if (trimmed.includes(th)) {
      return trimmed.replace(th, en);
    }
  }
  return trimmed;
}
