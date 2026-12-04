import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { I18nProvider } from '../lib/i18n';
import { ReconcileReportView } from '../components/import/ReconcileReportView';
import type { ReconcileStatementResponse } from '../lib/api';

const mockReport: ReconcileStatementResponse = {
  success: true,
  parser_mode: 'deterministic_kbank',
  summary: {
    total_in_statement: 2,
    matched_count: 1,
    missing_count: 1,
    dividend_count: 0,
    cancelled_skipped_count: 1,
    ending_balance_checks_count: 1,
    ending_balance_mismatches_count: 1,
  },
  rows: [
    {
      trans_date: '2023-10-10',
      platform: 'KBANK',
      fund_abbr: 'K-WPSPEEDUP',
      resolved_proj_id: 'M0647_2564',
      resolved_fund_abbr: 'K-WPSPEEDUP',
      trans_type: 'BUY',
      units: 5906.7443,
      unit_price: 8.4649,
      total_amount: 50000,
      fee: 0,
      note: 'KBank RB000001',
      status: 'MATCHED',
      matched_transaction_id: 'tx-1',
    },
    {
      trans_date: '2026-11-10',
      platform: 'KBANK',
      fund_abbr: 'K-WPSPEEDUP',
      resolved_proj_id: 'M0647_2564',
      resolved_fund_abbr: 'K-WPSPEEDUP',
      trans_type: 'BUY',
      units: 493.6272,
      unit_price: 10.1291,
      total_amount: 5000,
      fee: 0,
      note: 'KBank FP000001',
      status: 'MISSING',
      matched_transaction_id: null,
    },
  ],
  ending_balances: [
    {
      platform: 'KBANK',
      fund_abbr: 'K-WPSPEEDUP',
      resolved_proj_id: 'M0647_2564',
      as_of_date: '2026-11-19',
      statement_units: 23843.7048,
      system_units: 23350.0776,
      diff_units: 493.6272,
      is_matched: false,
    },
  ],
};

describe('ReconcileReportView', () => {
  it('renders summary, ending balance diff, filters missing rows, and triggers direct import', () => {
    const onImportDirect = vi.fn();
    const onStageMissing = vi.fn();
    const onReupload = vi.fn();

    render(
      <I18nProvider>
        <ReconcileReportView
          report={mockReport}
          fileNames={['SR-47772745-1.pdf']}
          loading={false}
          onReupload={onReupload}
          onImportDirect={onImportDirect}
          onStageMissing={onStageMissing}
        />
      </I18nProvider>
    );

    expect(screen.getByText('SR-47772745-1.pdf')).toBeInTheDocument();
    expect(screen.getByText('+493.6272')).toBeInTheDocument();

    // Default filter is Missing Only -> 2026-11-10 visible, 2023-10-10 hidden
    expect(screen.getByText('2026-11-10')).toBeInTheDocument();
    expect(screen.queryByText('2023-10-10')).not.toBeInTheDocument();

    // Switch to All -> both visible
    fireEvent.click(screen.getByText(/All \(2\)|ทั้งหมด \(2\)/));
    expect(screen.getByText('2023-10-10')).toBeInTheDocument();

    // Click direct import -> passes only the 1 MISSING row
    fireEvent.click(screen.getByText(/Save 1 Missing|บันทึก 1 รายการ/));
    expect(onImportDirect).toHaveBeenCalledTimes(1);
    expect(onImportDirect.mock.calls[0][0]).toHaveLength(1);
    expect(onImportDirect.mock.calls[0][0][0].trans_date).toBe('2026-11-10');
  });
});
