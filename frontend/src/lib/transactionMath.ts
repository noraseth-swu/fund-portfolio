export type TxType = 'BUY' | 'SELL' | 'DIVIDEND' | string;

/**
 * Computes total_amount matching the Rust engine semantics:
 * - BUY / DIVIDEND: total cash paid = units * price + fee
 * - SELL: net proceeds received = max(0, units * price - fee)
 */
export function computeTotalAmount(
  transType: TxType,
  units: number,
  price: number,
  fee: number
): number {
  const safeFee = Number.isFinite(fee) ? fee : 0;
  if (transType.toUpperCase() === 'SELL') {
    return Math.max(0, units * price - safeFee);
  }
  return units * price + safeFee;
}

/**
 * Computes units from total_amount, price, and fee:
 * - BUY / DIVIDEND: units = max(0, totalAmount - fee) / price
 * - SELL: units = (totalAmount + fee) / price
 */
export function computeUnitsFromAmount(
  transType: TxType,
  totalAmount: number,
  price: number,
  fee: number
): number {
  if (!Number.isFinite(price) || price <= 0) return 0;
  const safeFee = Number.isFinite(fee) ? fee : 0;
  if (transType.toUpperCase() === 'SELL') {
    return Math.max(0, totalAmount + safeFee) / price;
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
