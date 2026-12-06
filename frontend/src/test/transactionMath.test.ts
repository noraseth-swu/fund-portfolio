import { describe, it, expect, vi, afterEach } from 'vitest';
import {
  computeTotalAmount,
  computeUnitsFromAmount,
  normalizeTxType,
  registerTransactionTypeAliases,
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

  it('clamps negative fee to 0 consistently across BUY and SELL', () => {
    expect(computeTotalAmount('SELL', 100, 10, -50)).toBe(1000);
    expect(computeTotalAmount('BUY', 100, 10, -50)).toBe(1000);
    expect(computeUnitsFromAmount('SELL', 1000, 10, -50)).toBe(100);
    expect(computeUnitsFromAmount('BUY', 1000, 10, -50)).toBe(100);
  });

  it('recognizes all BUY, SELL, and DIVIDEND synonyms matching backend transaction_types.json', () => {
    for (const alias of [
      'SELL', 'RED', 'redemption', 'REDEEM', 'SWO',
      'SWITCH OUT', 'SWITCH_OUT', 'SWITCHING OUT',
      'TRANSFER OUT', 'TRANSFER_OUT', 'ขาย', 'ขายคืน',
    ]) {
      expect(normalizeTxType(alias)).toBe('SELL');
      expect(computeTotalAmount(alias, 100, 10, 50)).toBe(950);
      expect(computeUnitsFromAmount(alias, 950, 10, 50)).toBe(100);
    }

    for (const alias of [
      'BUY', 'SUB', 'SUBSCRIPTION', 'SWITCH IN', 'SWITCH_IN',
      'SWITCHING IN', 'SWI', 'PURCHASE', 'ซื้อ',
    ]) {
      expect(normalizeTxType(alias)).toBe('BUY');
      expect(computeTotalAmount(alias, 100, 10, 50)).toBe(1050);
    }

    for (const alias of ['DIVIDEND', 'DIV', 'ปันผล']) {
      expect(normalizeTxType(alias)).toBe('DIVIDEND');
    }
  });

  it('returns UNKNOWN for unrecognized transaction types instead of coercing to BUY', () => {
    expect(normalizeTxType('FX_SWAP')).toBe('UNKNOWN');
    expect(normalizeTxType('UNKNOWN')).toBe('UNKNOWN');
    expect(normalizeTxType('')).toBe('UNKNOWN');
    // UNKNOWN does not apply BUY +fee or SELL -fee blindly
    expect(computeTotalAmount('FX_SWAP', 100, 10, 50)).toBe(1000);
    expect(computeUnitsFromAmount('FX_SWAP', 1000, 10, 50)).toBe(100);
  });

  it('supports runtime registration from /api/transaction-types', () => {
    registerTransactionTypeAliases({
      SELL: ['SELL', 'CUSTOM_EXIT'],
    });
    expect(normalizeTxType('custom_exit')).toBe('SELL');
    expect(computeTotalAmount('custom_exit', 100, 10, 50)).toBe(950);
    // Restore canonical SELL aliases
    registerTransactionTypeAliases({
      SELL: [
        'SELL', 'RED', 'REDEMPTION', 'REDEEM', 'SWITCH OUT',
        'SWITCH_OUT', 'SWITCHING OUT', 'SWO', 'TRANSFER OUT',
        'TRANSFER_OUT', 'ขาย', 'ขายคืน',
      ],
    });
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
