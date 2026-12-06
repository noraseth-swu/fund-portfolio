import {
  THAI_BUY_TYPE_ALIASES,
  THAI_DIVIDEND_TYPE_ALIASES,
  THAI_SELL_TYPE_ALIASES,
} from './i18n';

export type TxType = 'BUY' | 'SELL' | 'DIVIDEND' | 'UNKNOWN' | string;
export type NormalizedTxType = 'BUY' | 'SELL' | 'DIVIDEND' | 'UNKNOWN';

// Default synonym tables synchronized with backend/config/transaction_types.json
const BUY_TYPES = new Set<string>([
  'BUY',
  'SUB',
  'SUBSCRIPTION',
  'SWITCH IN',
  'SWITCH_IN',
  'SWITCHING IN',
  'SWI',
  'PURCHASE',
  ...THAI_BUY_TYPE_ALIASES,
]);

const SELL_TYPES = new Set<string>([
  'SELL',
  'RED',
  'REDEMPTION',
  'REDEEM',
  'SWITCH OUT',
  'SWITCH_OUT',
  'SWITCHING OUT',
  'SWO',
  'TRANSFER OUT',
  'TRANSFER_OUT',
  ...THAI_SELL_TYPE_ALIASES,
]);

const DIVIDEND_TYPES = new Set<string>(['DIVIDEND', 'DIV', ...THAI_DIVIDEND_TYPE_ALIASES]);

/**
 * Registers authoritative transaction type synonyms returned by GET /api/transaction-types.
 */
export function registerTransactionTypeAliases(config: {
  BUY?: string[];
  SELL?: string[];
  DIVIDEND?: string[];
}): void {
  if (Array.isArray(config.BUY) && config.BUY.length > 0) {
    BUY_TYPES.clear();
    BUY_TYPES.add('BUY');
    config.BUY.forEach((a) => BUY_TYPES.add(String(a).trim().toUpperCase()));
  }
  if (Array.isArray(config.SELL) && config.SELL.length > 0) {
    SELL_TYPES.clear();
    SELL_TYPES.add('SELL');
    config.SELL.forEach((a) => SELL_TYPES.add(String(a).trim().toUpperCase()));
  }
  if (Array.isArray(config.DIVIDEND) && config.DIVIDEND.length > 0) {
    DIVIDEND_TYPES.clear();
    DIVIDEND_TYPES.add('DIVIDEND');
    config.DIVIDEND.forEach((a) => DIVIDEND_TYPES.add(String(a).trim().toUpperCase()));
  }
}

/**
 * Normalizes transaction type aliases strictly; unknown inputs return 'UNKNOWN' (never coerced to BUY).
 */
export function normalizeTxType(transType: TxType): NormalizedTxType {
  const key = String(transType || '').trim().toUpperCase();
  if (BUY_TYPES.has(key)) return 'BUY';
  if (SELL_TYPES.has(key)) return 'SELL';
  if (DIVIDEND_TYPES.has(key)) return 'DIVIDEND';
  return 'UNKNOWN';
}

/**
 * Computes total_amount matching the Rust engine semantics:
 * - BUY / DIVIDEND: total cash paid = units * price + fee
 * - SELL: net proceeds received = max(0, units * price - fee)
 * - UNKNOWN: raw gross units * price without guessing fee direction
 */
export function computeTotalAmount(
  transType: TxType,
  units: number,
  price: number,
  fee: number
): number {
  const safeFee = Number.isFinite(fee) ? Math.max(0, fee) : 0;
  const kind = normalizeTxType(transType);
  if (kind === 'SELL') {
    return Math.max(0, units * price - safeFee);
  }
  if (kind === 'UNKNOWN') {
    return Math.max(0, units * price);
  }
  return units * price + safeFee;
}

/**
 * Computes units from total_amount, price, and fee:
 * - BUY / DIVIDEND: units = max(0, totalAmount - fee) / price
 * - SELL: units = (totalAmount + fee) / price
 * - UNKNOWN: units = max(0, totalAmount) / price
 */
export function computeUnitsFromAmount(
  transType: TxType,
  totalAmount: number,
  price: number,
  fee: number
): number {
  if (!Number.isFinite(price) || price <= 0) return 0;
  const safeFee = Number.isFinite(fee) ? Math.max(0, fee) : 0;
  const kind = normalizeTxType(transType);
  if (kind === 'SELL') {
    return Math.max(0, totalAmount + safeFee) / price;
  }
  if (kind === 'UNKNOWN') {
    return Math.max(0, totalAmount) / price;
  }
  return Math.max(0, totalAmount - safeFee) / price;
}

/**
 * AIMC Standard: truncate units to 4 decimal places.
 */
export function truncateUnits4(num: number): string {
  if (isNaN(num) || !isFinite(num)) return '';
  return (Math.floor(num * 10000) / 10000).toFixed(4);
}
