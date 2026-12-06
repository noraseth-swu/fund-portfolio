import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { TransactionReviewModal } from '../components/TransactionReviewModal';
import { I18nProvider } from '../lib/i18n';
import * as api from '../lib/api';

vi.mock('../lib/api', () => ({
  getPendingTransactions: vi.fn().mockResolvedValue([
    {
      id: 'pt_1',
      platform: 'TTB',
      raw_fund_name: 'TMB-ES-SET50',
      fund_abbr: 'ES-SET50',
      match_confidence: 'EXACT',
      trans_type: 'BUY',
      trans_date: '2026-03-01',
      units: '100.0000',
      unit_price: '15.5000',
      total_amount: '1550.00',
      source_file: 'ttb_statement.pdf',
    },
    {
      id: 'pt_2',
      platform: 'DIME',
      raw_fund_name: 'SCBS&P500FUND',
      fund_abbr: 'SCBS&P500FUND',
      match_confidence: 'EXACT',
      trans_type: 'BUY',
      trans_date: '2026-03-02',
      units: '50.0000',
      unit_price: '20.0000',
      total_amount: '1000.00',
      source_file: 'dime_report.pdf',
    },
    {
      id: 'pt_3',
      platform: 'SCB',
      raw_fund_name: 'SCBS&P500',
      proj_id: 'M0643_2555',
      fund_abbr: 'SCBS&P500E',
      match_confidence: 'EXACT',
      trans_type: 'BUY',
      trans_date: '2026-03-01',
      units: '223.6081',
      unit_price: '44.7211',
      total_amount: '10000.00',
      source_file: 'scb_statement.pdf',
      candidate_classes: ['SCBS&P500E', 'SCBS&P500(SSFA)'],
    },
    {
      id: 'pt_4_sell',
      platform: 'KBANK',
      raw_fund_name: 'K-USA-A(A)',
      fund_abbr: 'K-USA-A(A)',
      match_confidence: 'EXACT',
      trans_type: 'SELL',
      trans_date: '2026-03-05',
      units: '100.0000',
      unit_price: '10.0000',
      total_amount: '950.00',
      fee: '50.00',
      source_file: 'kbank_sell.pdf',
    },
  ]),
  updatePendingTransaction: vi.fn().mockResolvedValue({}),
  deletePendingTransaction: vi.fn().mockResolvedValue({}),
  batchDeletePending: vi.fn().mockResolvedValue({ count: 1 }),
  commitPendingTransactions: vi.fn().mockResolvedValue({ count: 1 }),
  createPendingTransaction: vi.fn().mockResolvedValue({}),
  getNavByDate: vi.fn().mockImplementation((_projId: string, _date: string, fundAbbr?: string) => {
    if (fundAbbr === 'SCBS&P500(SSFA)') {
      return Promise.resolve({ nav: '44.4444', nav_date: '2026-03-01', nav_source: 'SEC_HISTORY', is_exact_date: true });
    }
    if (fundAbbr === 'SCBS&P500E') {
      return Promise.resolve({ nav: '44.7211', nav_date: '2026-03-01', nav_source: 'SEC_HISTORY', is_exact_date: true });
    }
    return Promise.resolve({ nav: '15.5000', nav_date: '2026-03-01', nav_source: 'SEC_LATEST', is_exact_date: true });
  }),
  getNavDatesForMonth: vi.fn().mockResolvedValue({ nav_dates: {} }),
  searchFunds: vi.fn().mockResolvedValue([
    { proj_id: 'M0643_2555', proj_abbr_name: 'SCBS&P500E', last_nav: '44.7211' },
    { proj_id: 'M0643_2555', proj_abbr_name: 'SCBS&P500(SSFA)', last_nav: '44.4444' },
  ]),
}));

describe('TransactionReviewModal Bank Filtering', () => {
  it('renders bank filter chips with counts', async () => {
    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    // Should display bank filter bar
    expect(await screen.findByText('TMB-ES-SET50')).toBeInTheDocument();
    expect(screen.getByText('SCBS&P500FUND')).toBeInTheDocument();

    // Check bank pills
    expect(screen.getAllByText('ttb').length).toBeGreaterThan(0);
    expect(screen.getAllByText('Dime!').length).toBeGreaterThan(0);
  });

  it('filters by selected bank when clicking platform pill', async () => {
    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    await screen.findByText('TMB-ES-SET50');

    // Click Dime! bank filter
    const dimeBtn = screen.getByRole('button', { name: /Dime!/i });
    fireEvent.click(dimeBtn);

    // TTB item should not be shown, Dime should remain
    expect(screen.queryByText('TMB-ES-SET50')).toBeNull();
    expect(screen.getByText('SCBS&P500FUND')).toBeInTheDocument();
  });

  it('supports initialPlatform prop', async () => {
    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} initialPlatform="TTB" onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    await screen.findByText('TMB-ES-SET50');
    // Only TTB shown
    expect(screen.getByText('TMB-ES-SET50')).toBeInTheDocument();
    expect(screen.queryByText('SCBS&P500FUND')).toBeNull();
  });
});

describe('Task 36.5: Interactive Multi-Class Selector in Staged Review', () => {
  it('displays candidate share class pills with NAV on transaction date when multiple classes exist', async () => {
    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    // Wait for staged items to load
    await screen.findByText('TMB-ES-SET50');

    // pt_3 has candidate classes: SCBS&P500E and SCBS&P500(SSFA)
    const selector = await screen.findByTestId('share-class-selector-pt_3');
    expect(selector).toBeInTheDocument();

    // Verify candidate class pills are rendered
    const pillE = screen.getByTestId('share-class-pill-SCBS&P500E');
    const pillSSFA = screen.getByTestId('share-class-pill-SCBS&P500(SSFA)');

    expect(pillE).toBeInTheDocument();
    expect(pillSSFA).toBeInTheDocument();

    // Verify initial active state (SCBS&P500E is selected)
    expect(pillE.getAttribute('aria-pressed')).toBe('true');
    expect(pillSSFA.getAttribute('aria-pressed')).toBe('false');

    // Verify NAV on transaction date is displayed (wait for async classNavs state update)
    await waitFor(() => {
      expect(pillE.textContent).toContain('44.7211');
    });
    expect(await screen.findByText(/44.4444/)).toBeInTheDocument();
  });

  it('allows user to switch share class with one click and updates transaction state and persists', async () => {
    const updateSpy = vi.spyOn(api, 'updatePendingTransaction');

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    // Wait for selector to appear
    const pillSSFA = await screen.findByTestId('share-class-pill-SCBS&P500(SSFA)');
    const pillE = screen.getByTestId('share-class-pill-SCBS&P500E');

    expect(pillE.getAttribute('aria-pressed')).toBe('true');
    expect(pillSSFA.getAttribute('aria-pressed')).toBe('false');

    // One-click switch to SCBS&P500(SSFA)
    fireEvent.click(pillSSFA);

    // Verify local state immediately updated: pillSSFA is now active
    await waitFor(() => {
      expect(pillSSFA.getAttribute('aria-pressed')).toBe('true');
      expect(pillE.getAttribute('aria-pressed')).toBe('false');
    });

    // Statement row pt_3 already has both units ('223.6081') and total_amount ('10000.00'):
    // switching share class preserves BOTH values and warns when new NAV disagrees.
    expect(updateSpy).toHaveBeenCalledWith('pt_3', expect.objectContaining({
      fund_abbr: 'SCBS&P500(SSFA)',
      unit_price: '44.4444',
      units: '223.6081',
      total_amount: '10000.00',
    }));
    expect(await screen.findByTestId('amount-mismatch-pt_3')).toBeInTheDocument();
  });

  it('does not display share class selector for single-class funds', async () => {
    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    await screen.findByText('TMB-ES-SET50');

    // pt_1 (TMB-ES-SET50) has only 1 class, so no selector should be rendered
    expect(screen.queryByTestId('share-class-selector-pt_1')).toBeNull();
  });

  it('recalculates SELL total_amount subtracting fee when units change', async () => {
    const updateSpy = vi.spyOn(api, 'updatePendingTransaction').mockResolvedValue(undefined);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-USA-A(A)')).toBeInTheDocument();

    const sellAmountInput = screen.getByDisplayValue('950.00');
    const rowEl = sellAmountInput.closest('tr')!;
    const unitsInput = rowEl.querySelectorAll('input[type="number"]')[0] as HTMLInputElement;
    expect(unitsInput.value).toBe('100.0000');

    fireEvent.change(unitsInput, { target: { value: '200' } });

    await waitFor(() => {
      expect(updateSpy).toHaveBeenCalledWith('pt_4_sell', expect.objectContaining({
        units: '200',
        total_amount: '1950.00',
      }));
    });
  });

  it('preserves both units and total_amount on statement rows when unit_price changes and displays mismatch warning', async () => {
    const updateSpy = vi.spyOn(api, 'updatePendingTransaction').mockResolvedValue(undefined);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-USA-A(A)')).toBeInTheDocument();

    // pt_4_sell comes from kbank_sell.pdf with both units='100.0000' and total_amount='950.00'.
    // Editing unit_price to 20 must preserve BOTH units and total_amount and show mismatch badge.
    const rowEl = screen.getByDisplayValue('950.00').closest('tr')!;
    const unitsInput = rowEl.querySelectorAll('input[type="number"]')[0] as HTMLInputElement;
    const navInput = rowEl.querySelectorAll('input[type="number"]')[1] as HTMLInputElement;
    fireEvent.change(navInput, { target: { value: '20.0000' } });

    await waitFor(() => {
      expect(updateSpy).toHaveBeenCalledWith('pt_4_sell', { unit_price: '20.0000' });
    });
    expect(unitsInput.value).toBe('100.0000');
    expect(screen.getByDisplayValue('950.00')).toBeInTheDocument();
    expect(screen.getByTestId('amount-mismatch-pt_4_sell')).toBeInTheDocument();
  });

  it('recalculates total_amount on manual rows when unit_price changes, and fills missing units on partial statement rows', async () => {
    const updateSpy = vi.spyOn(api, 'updatePendingTransaction').mockResolvedValue(undefined);
    vi.spyOn(api, 'getPendingTransactions').mockResolvedValueOnce([
      {
        id: 'pt_manual',
        platform: 'KBANK',
        raw_fund_name: 'K-MANUAL-A',
        fund_abbr: 'K-MANUAL-A',
        match_confidence: 'EXACT',
        trans_type: 'BUY',
        trans_date: '2026-03-06',
        units: '100.0000',
        unit_price: '10.0000',
        total_amount: '1000.00',
        fee: '0.00',
        source_file: 'MANUAL_ENTRY',
      } as any,
      {
        id: 'pt_partial_stmt',
        platform: 'KBANK',
        raw_fund_name: 'K-ORDER-B',
        fund_abbr: 'K-ORDER-B',
        match_confidence: 'EXACT',
        trans_type: 'SELL',
        trans_date: '2026-03-07',
        units: '0.0000',
        unit_price: '10.0000',
        total_amount: '950.00',
        fee: '50.00',
        source_file: 'kplus_order.pdf',
      } as any,
    ]);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-MANUAL-A')).toBeInTheDocument();

    // 1) Manual row: editing unit_price 10 -> 11 keeps 100 units and recalculates total_amount = 1100.00
    const manualRow = screen.getByText('K-MANUAL-A').closest('tr')!;
    const manualNavInput = manualRow.querySelectorAll('input[type="number"]')[1] as HTMLInputElement;
    fireEvent.change(manualNavInput, { target: { value: '11' } });

    await waitFor(() => {
      expect(updateSpy).toHaveBeenCalledWith('pt_manual', {
        unit_price: '11',
        total_amount: '1100.00',
      });
    });

    // 2) Statement row missing units: editing unit_price 10 -> 20 keeps bank total 950.00 and computes units = 50.0000
    const partialRow = screen.getByText('K-ORDER-B').closest('tr')!;
    const partialNavInput = partialRow.querySelectorAll('input[type="number"]')[1] as HTMLInputElement;
    fireEvent.change(partialNavInput, { target: { value: '20' } });

    await waitFor(() => {
      expect(updateSpy).toHaveBeenCalledWith('pt_partial_stmt', {
        unit_price: '20',
        units: '50.0000',
      });
    });
  });

  it('treats MANUAL_BATCH_ENTRY as manual entry (updates total_amount without statement mismatch warning)', async () => {
    const updateSpy = vi.spyOn(api, 'updatePendingTransaction').mockResolvedValue(undefined);
    vi.spyOn(api, 'getPendingTransactions').mockResolvedValueOnce([
      {
        id: 'pt_batch_manual',
        platform: 'TTB',
        raw_fund_name: 'K-BATCH-A',
        fund_abbr: 'K-BATCH-A',
        match_confidence: 'EXACT',
        trans_type: 'BUY',
        trans_date: '2026-03-08',
        units: '100.0000',
        unit_price: '10.0000',
        total_amount: '1000.00',
        fee: '0.00',
        source_file: 'MANUAL_BATCH_ENTRY',
      } as any,
    ]);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-BATCH-A')).toBeInTheDocument();
    expect(screen.queryByTestId('amount-mismatch-pt_batch_manual')).toBeNull();

    const row = screen.getByText('K-BATCH-A').closest('tr')!;
    const navInput = row.querySelectorAll('input[type="number"]')[1] as HTMLInputElement;
    fireEvent.change(navInput, { target: { value: '11' } });

    await waitFor(() => {
      expect(updateSpy).toHaveBeenCalledWith('pt_batch_manual', {
        unit_price: '11',
        total_amount: '1100.00',
      });
    });
  });

  it('excludes UNKNOWN trans_type from auto-selection and blocks commit until user chooses valid type', async () => {
    const commitSpy = vi.spyOn(api, 'commitPendingTransactions').mockResolvedValue({ count: 1 } as any);
    vi.spyOn(api, 'getPendingTransactions').mockResolvedValueOnce([
      {
        id: 'pt_unknown',
        platform: 'KBANK',
        raw_fund_name: 'K-MYSTERY',
        fund_abbr: 'K-MYSTERY',
        match_confidence: 'EXACT',
        trans_type: 'FX_SWAP',
        trans_date: '2026-03-09',
        units: '100.0000',
        unit_price: '10.0000',
        total_amount: '1000.00',
        fee: '0.00',
        source_file: 'stmt.pdf',
      } as any,
    ]);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-MYSTERY')).toBeInTheDocument();

    // Even though match_confidence === 'EXACT', UNKNOWN trans_type must NOT be pre-selected
    const row = screen.getByText('K-MYSTERY').closest('tr')!;
    const checkbox = row.querySelector('input[type="checkbox"]') as HTMLInputElement;
    expect(checkbox.checked).toBe(false);

    // Selecting row and clicking Commit Selected must block and not call commit API
    fireEvent.click(checkbox);
    const commitBtn = screen.getByRole('button', { name: /ยืนยันที่เลือก \(1\)/i });
    fireEvent.click(commitBtn);

    expect(commitSpy).not.toHaveBeenCalled();
  });

  it('reloads and highlights invalid_ids when backend commit returns CommitPendingValidationError', async () => {
    const getSpy = vi.spyOn(api, 'getPendingTransactions');
    getSpy
      .mockResolvedValueOnce([
        {
          id: 'pt_ok_1',
          platform: 'KBANK',
          raw_fund_name: 'K-OK',
          fund_abbr: 'K-OK',
          match_confidence: 'EXACT',
          trans_type: 'BUY',
          trans_date: '2026-03-09',
          units: '100.0000',
          unit_price: '10.0000',
          total_amount: '1000.00',
          fee: '0.00',
          source_file: 'stmt.pdf',
        } as any,
      ])
      .mockResolvedValueOnce([
        {
          id: 'pt_ok_1',
          platform: 'KBANK',
          raw_fund_name: 'K-OK',
          fund_abbr: 'K-OK',
          match_confidence: 'EXACT',
          trans_type: 'UNKNOWN',
          trans_date: '2026-03-09',
          units: '100.0000',
          unit_price: '10.0000',
          total_amount: '1000.00',
          fee: '0.00',
          source_file: 'stmt.pdf',
        } as any,
      ]);

    const errWithIds = Object.assign(new Error('Invalid transaction type'), {
      invalidIds: ['pt_ok_1'],
    });
    vi.spyOn(api, 'commitPendingTransactions').mockRejectedValueOnce(errWithIds);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-OK')).toBeInTheDocument();
    const commitBtn = screen.getByRole('button', { name: /ยืนยันที่เลือก \(1\)/i });
    fireEvent.click(commitBtn);

    await waitFor(() => {
      const row = screen.getByText('K-OK').closest('tr');
      expect(row).toHaveAttribute('data-invalid-commit', 'true');
    });
  });

  it('recalculates total_amount with fee when changing UNKNOWN trans_type to BUY', async () => {
    const updateSpy = vi.spyOn(api, 'updatePendingTransaction').mockResolvedValue(undefined);
    vi.spyOn(api, 'getPendingTransactions').mockResolvedValueOnce([
      {
        id: 'pt_unk_fee',
        platform: 'KBANK',
        raw_fund_name: 'K-UNK-FEE',
        fund_abbr: 'K-UNK-FEE',
        match_confidence: 'EXACT',
        trans_type: 'UNKNOWN',
        trans_date: '2026-03-10',
        units: '100.0000',
        unit_price: '10.0000',
        total_amount: '1000.00',
        fee: '50.00',
        source_file: 'stmt.pdf',
      } as any,
    ]);

    render(
      <I18nProvider>
        <TransactionReviewModal isOpen={true} onClose={vi.fn()} onSuccess={vi.fn()} />
      </I18nProvider>
    );

    expect(await screen.findByText('K-UNK-FEE')).toBeInTheDocument();
    const row = screen.getByText('K-UNK-FEE').closest('tr')!;
    const select = row.querySelectorAll('select')[1] as HTMLSelectElement;
    fireEvent.change(select, { target: { value: 'BUY' } });

    await waitFor(() => {
      expect(updateSpy).toHaveBeenCalledWith('pt_unk_fee', {
        trans_type: 'BUY',
        total_amount: '1050.00',
      });
    });
  });
});
