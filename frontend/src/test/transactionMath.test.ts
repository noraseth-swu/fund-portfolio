import { describe, it, expect, vi, afterEach } from 'vitest';
import {
  computeTotalAmount,
  computeUnitsFromAmount,
  truncateUnits4,
} from '../lib/transactionMath';
import { todayLocalISO } from '../lib/date';

describe('transactionMath (Slice 39.3)', () => {
  it('computes BUY total as units*price + fee and units as (amount - fee)/price', () => {
    expect(computeTotalAmount('BUY', 100, 10, 50)).toBe(1050);
    expect(computeUnitsFromAmount('BUY', 1050, 10, 50)).toBe(100);
    expect(truncateUnits4(computeUnitsFromAmount('BUY', 1050, 10, 50))).toBe('100.0000');
  });

  it('computes SELL net proceeds as units*price - fee and units as (amount + fee)/price', () => {
    // Sell 100 units @ 10 with fee 50 -> net proceeds 950
    expect(computeTotalAmount('SELL', 100, 10, 50)).toBe(950);
    // Reverse: net proceeds 950 + fee 50 / 10 = 100 units
    expect(computeUnitsFromAmount('SELL', 950, 10, 50)).toBe(100);
    expect(truncateUnits4(computeUnitsFromAmount('SELL', 950, 10, 50))).toBe('100.0000');
  });
});

describe('todayLocalISO (Slice 39.8)', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('uses local calendar date rather than UTC date before 07:00 ICT', () => {
    // 2026-12-06 06:30:00+07:00 is 2026-12-05 23:30:00Z in UTC
    const localMorning = new Date(2026, 11, 6, 6, 30, 0);
    expect(todayLocalISO(localMorning)).toBe('2026-12-06');
  });
});
