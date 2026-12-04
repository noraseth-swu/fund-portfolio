import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';
import { FundExplorerPage } from '../components/FundExplorerPage';
import { TransactionModal } from '../components/TransactionModal';
import { I18nProvider, useI18n, translations } from '../lib/i18n';
import { ToastProvider } from '../lib/toast';
import * as api from '../lib/api';

vi.mock('../lib/api', () => ({
  getMarketFunds: vi.fn(),
  getMarketFundDetail: vi.fn(),
  triggerMarketSync: vi.fn().mockResolvedValue({
    funds_synced: 10,
    metadata_rows: 20,
    dividends_synced: 5,
    nav_rows_synced: 100,
    synced_at: '2026-12-04 10:15:00',
  }),
  startMarketBackfill: vi.fn().mockResolvedValue({
    is_running: true,
    completed: false,
    range: '1Y',
    total_days: 200,
    completed_days: 50,
    records_inserted: 1500,
    current_date: '2026-06-01',
    error: null,
  }),
  getMarketBackfillStatus: vi.fn().mockResolvedValue({
    is_running: false,
    completed: false,
    range: '',
    total_days: 0,
    completed_days: 0,
    records_inserted: 0,
    current_date: null,
    error: null,
  }),
  getBrokers: vi.fn().mockResolvedValue([
    { code: 'SCB', name_th: 'ไทยพาณิชย์', name_en: 'Siam Commercial Bank', category: 'RETAIL' },
  ]),
  searchFunds: vi.fn().mockResolvedValue([]),
  getNavByDate: vi.fn().mockResolvedValue({ nav: '15.2345' }),
  getNavDatesForMonth: vi.fn().mockResolvedValue({ nav_dates: {} }),
  createTransaction: vi.fn(),
  updateTransaction: vi.fn(),
  createTransactionsBatch: vi.fn(),
  createPendingTransactionsBatch: vi.fn(),
}));

const thaiCharRegex = /[\u0E00-\u0E7F]/;

const mockMarketResponse: api.MarketFundsResponse = {
  items: [
    {
      proj_id: 'M0643_2555',
      fund_class_name: 'SCBS&P500E',
      proj_abbr_name: 'SCBS&P500E',
      proj_name_th: 'กองทุนเปิดไทยพาณิชย์หุ้นยูเอส',
      proj_name_en: 'SCB US Equity Fund (E)',
      amc_short: 'SCBAM',
      category: 'US Equity',
      region: 'US',
      theme: 'S&P 500',
      master_fund_name: 'iShares Core S&P 500 ETF',
      effective_fx_hedge: 'Hedged',
      risk_level: 6,
      latest_nav: '44.7211',
      latest_nav_date: '2026-12-03',
      return_1d: 0.45,
      return_1m: 2.15,
      return_ytd: 18.4,
      return_1y: 22.8,
      net_asset: 12500000000,
      total_expense_ratio: 0.58,
      factsheet_url: 'https://example.com/scbsp500.pdf',
      is_held_by_user: true,
    },
    {
      proj_id: 'M0999_2560',
      fund_class_name: 'K-USXNDQ-A(D)',
      proj_abbr_name: 'K-USXNDQ-A(D)',
      proj_name_th: 'กองทุนเปิดเค หุ้นยูเอส ดัชนีแนสแด็ก',
      proj_name_en: 'K US Nasdaq 100 Index Fund',
      amc_short: 'KASSET',
      category: 'Tech Equity',
      region: 'US',
      theme: 'Nasdaq 100',
      master_fund_name: 'Invesco QQQ Trust',
      effective_fx_hedge: 'Unhedged',
      risk_level: 6,
      latest_nav: '28.1500',
      latest_nav_date: '2026-12-03',
      return_1d: -0.22,
      return_1m: 3.1,
      return_ytd: 24.5,
      return_1y: 29.1,
      net_asset: 8400000000,
      total_expense_ratio: 0.85,
      is_held_by_user: false,
    },
  ],
  total: 2,
  page: 1,
  page_size: 25,
  facets: {
    categories: ['US Equity', 'Tech Equity'],
    themes: ['S&P 500', 'Nasdaq 100'],
    regions: ['US'],
    amcs: ['SCBAM', 'KASSET'],
  },
  concentration_alerts: [
    {
      master_fund_group_id: 'grp_sp500',
      master_fund_name: 'iShares Core S&P 500 ETF',
      held_funds: ['SCBS&P500E', 'K-USA-A(A)'],
    },
  ],
  last_market_sync: '2026-12-04 10:15:00',
};

const mockDetailResponse: api.MarketFundDetailResponse = {
  fund: {
    ...mockMarketResponse.items[0],
    policy_text: 'Feeder fund investing at least 80% in iShares Core S&P 500 ETF.',
    inception_date: '2012-12-18',
    factsheet_as_of: '2026-11-30',
    front_end_fee: 0.0,
    back_end_fee: 0.0,
    mgmt_fee: 0.45,
    sd_1y: 13.2,
  },
  share_classes: [
    {
      fund_class_name: 'SCBS&P500E',
      latest_nav: '44.7211',
      latest_nav_date: '2026-12-03',
      ter: 0.58,
      return_1y: 22.8,
      effective_fx_hedge: 'Hedged',
      tax_type: null,
    },
    {
      fund_class_name: 'SCBS&P500(SSF)',
      latest_nav: '44.1111',
      latest_nav_date: '2026-12-03',
      ter: 0.58,
      return_1y: 22.4,
      effective_fx_hedge: 'Hedged',
      tax_type: 'SSF',
    },
  ],
  nav_history: [
    { nav_date: '2026-01-02', nav: '38.0000', total_return_nav: '38.0000' },
    { nav_date: '2026-06-01', nav: '41.5000', total_return_nav: '42.8000' },
    { nav_date: '2026-12-03', nav: '44.7211', total_return_nav: '46.5000' },
  ],
  dividends: [
    { book_close_date: '2026-05-15', payment_date: '2026-05-29', dividend_per_unit: '1.2500' },
  ],
  master_fund_peers: [
    {
      proj_id: 'M0888_2559',
      proj_abbr_name: 'K-US500X-A(A)',
      fund_class_name: 'K-US500X-A(A)',
      amc_short: 'KASSET',
      latest_nav: '19.4500',
      ter: 0.52,
      return_1y: 23.1,
      effective_fx_hedge: 'Hedged',
    },
  ],
  user_holding: {
    units: '100.0000',
    avg_cost: '40.0000',
    market_value_thb: '4472.11',
  },
};

describe('FundExplorerPage & FundDetailModal (Milestone 37.4)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    (api.getMarketFunds as any).mockResolvedValue(mockMarketResponse);
    (api.getMarketFundDetail as any).mockResolvedValue(mockDetailResponse);
  });

  afterEach(() => {
    localStorage.clear();
  });

  it('renders market funds, concentration alert, and applies filter pills & search', async () => {
    render(
      <I18nProvider>
        <ToastProvider>
          <FundExplorerPage onBuyFund={vi.fn()} />
        </ToastProvider>
      </I18nProvider>
    );

    expect(await screen.findByText('SCBS&P500E')).toBeInTheDocument();
    expect(screen.getByText('K-USXNDQ-A(D)')).toBeInTheDocument();

    // Concentration alert displays shared master fund and held funds
    expect(screen.getByText(/iShares Core S&P 500 ETF:/)).toBeInTheDocument();
    expect(screen.getByText('SCBS&P500E, K-USA-A(A)')).toBeInTheDocument();

    // Click SSF quick filter pill
    fireEvent.click(screen.getByRole('button', { name: 'SSF' }));
    await waitFor(() => {
      expect(api.getMarketFunds).toHaveBeenCalledWith(
        expect.objectContaining({ tax_type: 'SSF', page: 1 })
      );
    });

    // Click My Holdings quick filter pill
    fireEvent.click(screen.getByRole('button', { name: translations.th.pillMyHoldings }));
    await waitFor(() => {
      expect(api.getMarketFunds).toHaveBeenCalledWith(
        expect.objectContaining({ held_only: true })
      );
    });

    // Search input triggers debounced query
    const searchBox = screen.getByPlaceholderText(translations.th.marketSearchPlaceholder);
    fireEvent.change(searchBox, { target: { value: 'Nasdaq' } });
    await waitFor(() => {
      expect(api.getMarketFunds).toHaveBeenCalledWith(
        expect.objectContaining({ q: 'Nasdaq' })
      );
    });
  });

  it('invokes onBuyFund callback and prefills TransactionModal cleanly', async () => {
    const handleBuy = vi.fn();
    render(
      <I18nProvider>
        <ToastProvider>
          <FundExplorerPage onBuyFund={handleBuy} />
        </ToastProvider>
      </I18nProvider>
    );

    await screen.findByText('SCBS&P500E');

    const buyButtons = screen.getAllByRole('button', { name: /ซื้อ|Buy/i });
    fireEvent.click(buyButtons[0]);

    expect(handleBuy).toHaveBeenCalledWith(
      expect.objectContaining({
        proj_id: 'M0643_2555',
        fund_class_name: 'SCBS&P500E',
        latest_nav: '44.7211',
      })
    );

    // Verify TransactionModal accepts prefillFund and populates fund & NAV
    render(
      <I18nProvider>
        <ToastProvider>
          <TransactionModal
            isOpen={true}
            prefillFund={{
              proj_id: 'M0643_2555',
              fund_abbr: 'SCBS&P500E',
              unit_price: '44.7211',
            }}
            onClose={vi.fn()}
            onSuccess={vi.fn()}
          />
        </ToastProvider>
      </I18nProvider>
    );

    expect(screen.getByDisplayValue('SCBS&P500E')).toBeInTheDocument();
    expect(screen.getByDisplayValue('44.7211')).toBeInTheDocument();
  });

  it('opens FundDetailModal with SVG chart, Total Return toggle, and sub-tabs', async () => {
    render(
      <I18nProvider>
        <ToastProvider>
          <FundExplorerPage onBuyFund={vi.fn()} />
        </ToastProvider>
      </I18nProvider>
    );

    await screen.findByText('SCBS&P500E');

    // Open detail modal via row view button
    fireEvent.click(screen.getByRole('button', { name: /SCBS&P500E/i }));

    // Chart SVG should render
    const svg = await screen.findByTestId('nav-chart-svg');
    expect(svg).toBeInTheDocument();

    // User holding strip renders units, market value, and computed unrealized P/L from (market_value_thb - units * avg_cost)
    expect(screen.getByText('100.0000')).toBeInTheDocument();
    expect(screen.getByText('+472.11 (11.80%)')).toBeInTheDocument();

    // Initially shows raw period return: (44.7211 - 38) / 38 = +17.69%
    expect(screen.getByText('+17.69%')).toBeInTheDocument();

    // Toggle Total Return (incl. Dividends): (46.50 - 38) / 38 = +22.37%
    const trToggle = screen.getByRole('checkbox', { name: translations.th.totalReturnToggle });
    fireEvent.click(trToggle);
    expect(screen.getByText('+22.37%')).toBeInTheDocument();

    // Share Classes tab shows ter (0.58%) and clicking Share Class switches class
    expect(screen.getAllByText('0.58%').length).toBeGreaterThanOrEqual(2);
    fireEvent.click(screen.getByText('SCBS&P500(SSF)'));
    await waitFor(() => {
      expect(api.getMarketFundDetail).toHaveBeenCalledWith(
        'M0643_2555',
        expect.objectContaining({ class: 'SCBS&P500(SSF)' })
      );
    });

    // Switch to Master Fund Peers tab and verify peer.ter (0.52%)
    fireEvent.click(screen.getByRole('button', { name: /Master/i }));
    expect(await screen.findByText('K-US500X-A(A)')).toBeInTheDocument();
    expect(screen.getByText('0.52%')).toBeInTheDocument();

    // Switch to Dividends & Fees tab
    fireEvent.click(screen.getByRole('button', { name: translations.th.tabDividendsFees }));
    expect(await screen.findByText('2026-05-15')).toBeInTheDocument();
    expect(screen.getByText('1.2500')).toBeInTheDocument();
  });

  it('starts market backfill and displays top-level total_days/completed_days progress', async () => {
    render(
      <I18nProvider>
        <ToastProvider>
          <FundExplorerPage onBuyFund={vi.fn()} />
        </ToastProvider>
      </I18nProvider>
    );

    await screen.findByText('SCBS&P500E');
    fireEvent.click(screen.getByRole('button', { name: translations.th.startBackfillBtn }));

    expect(await screen.findByText(/50\/200.*25%/)).toBeInTheDocument();
  });

  it('switches cleanly between th and en with ZERO Thai characters in EN mode', async () => {
    const Harness = () => {
      const { setLocale } = useI18n();
      return (
        <div>
          <button data-testid="explorer-en" onClick={() => setLocale('en')}>EN</button>
          <button data-testid="explorer-th" onClick={() => setLocale('th')}>TH</button>
          <FundExplorerPage onBuyFund={vi.fn()} />
        </div>
      );
    };

    const { container } = render(
      <I18nProvider>
        <ToastProvider>
          <Harness />
        </ToastProvider>
      </I18nProvider>
    );

    expect(await screen.findByText(translations.th.fundExplorerTitle)).toBeInTheDocument();

    // Switch to EN
    await act(async () => {
      fireEvent.click(screen.getByTestId('explorer-en'));
    });

    expect(await screen.findByText(translations.en.fundExplorerTitle)).toBeInTheDocument();
    expect(screen.getByText('SCB US Equity Fund (E)')).toBeInTheDocument();

    // Verify ZERO Thai characters anywhere in rendered DOM in EN mode
    const textContent = container.textContent || '';
    expect(thaiCharRegex.test(textContent), `Found Thai text in EN FundExplorerPage: ${textContent}`).toBe(false);

    // Open FundDetailModal in EN mode and verify zero Thai characters there too
    fireEvent.click(screen.getByRole('button', { name: /View Detail SCBS&P500E/i }));
    expect(await screen.findByTestId('nav-chart-svg')).toBeInTheDocument();

    const modalText = document.body.textContent || '';
    expect(thaiCharRegex.test(modalText), `Found Thai text in EN FundDetailModal: ${modalText}`).toBe(false);
  });
});
