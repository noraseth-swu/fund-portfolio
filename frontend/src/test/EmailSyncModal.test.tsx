import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, act, waitFor, fireEvent } from '@testing-library/react';
import { EmailSyncModal } from '../components/EmailSyncModal';
import { SyncCacheManagerModal } from '../components/SyncCacheManagerModal';
import { I18nProvider, useI18n, translations } from '../lib/i18n';
import * as api from '../lib/api';

vi.mock('../lib/api', () => ({
  getEmailSyncStatus: vi.fn(),
  cancelEmailSync: vi.fn().mockResolvedValue({ cancelled: true }),
  getPendingTransactions: vi.fn().mockResolvedValue([]),
  getSyncCacheStats: vi.fn().mockResolvedValue({
    total_emails: 12,
    by_broker: { SCB: 4, DIME: 3, TTB: 3, KBANK: 2 },
    total_attachments: 8,
    pending_count: 2,
  }),
  resetSyncCache: vi.fn().mockResolvedValue({
    success: true,
    deleted_emails: 12,
    deleted_attachments: 8,
    deleted_pending: 0,
  }),
  listCachedEmails: vi.fn().mockResolvedValue([
    {
      message_id: 'msg-1',
      broker: 'SCB',
      subject: 'SCBAM Confirmation Note',
      email_date: '2026-11-15',
      tx_count: 1,
    },
  ]),
  deleteCachedEmail: vi.fn().mockResolvedValue({ deleted: true }),
  startEmailSync: vi.fn().mockResolvedValue({ started: true }),
}));

const thaiCharRegex = /[\u0E00-\u0E7F]/;

describe('EmailSyncModal & SyncCacheManagerModal Regression Suite', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    Element.prototype.scrollIntoView = vi.fn();
  });

  afterEach(() => {
    localStorage.clear();
  });

  it('renders failed error state (NOT 100%, NOT Completed, NO green platform checkmarks) and shows error_message', async () => {
    (api.getEmailSyncStatus as any).mockResolvedValue({
      is_running: false,
      completed: false,
      cancelled: false,
      failed: true,
      broker: 'KBANK_PVD',
      broker_index: 4,
      total_brokers: 5,
      emails_scanned: 3,
      attachments_found: 1,
      new_tx_count: 2,
      skipped_tx_count: 5,
      status_text: 'กำลังค้นหาอีเมลของ KBANK_PVD...',
      error_message: 'DependencyError: cryptography>=3.1 is required for AES algorithm',
      recent_logs: [
        '2026-12-04 12:00:00 [ERROR] [KBANK_PVD] DependencyError: cryptography>=3.1 is required for AES algorithm',
      ],
    });

    const { container } = render(
      <I18nProvider>
        <EmailSyncModal isOpen={true} onClose={vi.fn()} />
      </I18nProvider>
    );

    // Wait for status to resolve
    expect(await screen.findByText(translations.th.syncStatusFailedBadge)).toBeInTheDocument();

    // Error alert displays error_message
    const alertBox = screen.getByRole('alert');
    expect(alertBox).toHaveTextContent('DependencyError: cryptography>=3.1 is required for AES algorithm');

    // Must NOT show 100% or Completed badge
    expect(screen.queryByText('100%')).not.toBeInTheDocument();
    expect(screen.queryByText(translations.th.syncStatusCompletedBadge)).not.toBeInTheDocument();
    expect(screen.queryByText(translations.en.syncStatusCompletedBadge)).not.toBeInTheDocument();

    // Must NOT render green emerald platform checkmarks or emerald progress bar
    expect(container.querySelector('.bg-emerald-500')).not.toBeInTheDocument();
    const stepper = screen.getByTestId('platform-stepper');
    expect(stepper.querySelector('.text-emerald-500')).not.toBeInTheDocument();

    // Verify new_tx_count / skipped_tx_count fallback counters are rendered
    expect(screen.getByText('+2')).toBeInTheDocument();
    expect(screen.getByText('5')).toBeInTheDocument();
  });

  it('switches cleanly between th and en in EmailSyncModal with ZERO Thai characters in EN mode', async () => {
    (api.getEmailSyncStatus as any).mockResolvedValue({
      is_running: false,
      completed: true,
      cancelled: false,
      failed: false,
      emails_scanned: 10,
      attachments_found: 4,
      transactions_inserted: 3,
      transactions_skipped: 1,
      status_text: 'การสแกนและนำเข้าข้อมูลเสร็จสิ้นเรียบร้อยแล้ว',
      recent_logs: [
        '2026-11-15 15:40:00 [INFO] No messages found for TTB.',
        '2026-11-15 15:40:05 [INFO] [KBANK_PVD] [✓] Synced latest PVD positions (As of 2026-09-30): 3 policies, Total Value: 407250.92 THB',
      ],
    });
    (api.getPendingTransactions as any).mockResolvedValue([
      {
        id: 'p1',
        sync_batch_id: 'b1',
        platform: 'SCB',
        raw_fund_name: 'SCBS&P500E',
        match_confidence: 'EXACT',
        trans_type: 'BUY',
        trans_date: '2026-11-15',
        units: '10',
        unit_price: '100',
        nav_source: 'PDF',
        total_amount: '1000',
        fee: '0',
        status: 'PENDING',
      },
    ]);

    const Harness = () => {
      const { setLocale } = useI18n();
      return (
        <div>
          <button data-testid="btn-en" onClick={() => setLocale('en')}>EN</button>
          <button data-testid="btn-th" onClick={() => setLocale('th')}>TH</button>
          <EmailSyncModal isOpen={true} onClose={vi.fn()} />
        </div>
      );
    };

    const { container } = render(
      <I18nProvider>
        <Harness />
      </I18nProvider>
    );

    // Default TH renders Thai title & completed badge
    expect(await screen.findByText(translations.th.emailSyncTitle)).toBeInTheDocument();
    expect(await screen.findByText(translations.th.syncStatusCompletedBadge)).toBeInTheDocument();
    expect(await screen.findByText(translations.th.selectBankToImportTitle)).toBeInTheDocument();

    // Switch to EN
    await act(async () => {
      fireEvent.click(screen.getByTestId('btn-en'));
    });

    await waitFor(() => {
      expect(screen.getByText(translations.en.emailSyncTitle)).toBeInTheDocument();
      expect(screen.getByText(translations.en.syncStatusCompletedBadge)).toBeInTheDocument();
      expect(screen.getByText('Email scan and import completed successfully')).toBeInTheDocument();
    });

    // Rendered DOM in EN mode must contain ZERO Thai characters
    const renderedText = container.textContent || '';
    expect(thaiCharRegex.test(renderedText), `Found Thai text in EN EmailSyncModal: ${renderedText}`).toBe(false);

    // Switch back to TH
    await act(async () => {
      fireEvent.click(screen.getByTestId('btn-th'));
    });
    expect(await screen.findByText(translations.th.emailSyncTitle)).toBeInTheDocument();
  });

  it('switches cleanly between th and en in SyncCacheManagerModal with ZERO Thai characters in EN mode', async () => {
    const Harness = () => {
      const { setLocale } = useI18n();
      return (
        <div>
          <button data-testid="cache-btn-en" onClick={() => setLocale('en')}>EN</button>
          <button data-testid="cache-btn-th" onClick={() => setLocale('th')}>TH</button>
          <SyncCacheManagerModal isOpen={true} onClose={vi.fn()} />
        </div>
      );
    };

    const { container } = render(
      <I18nProvider>
        <Harness />
      </I18nProvider>
    );

    // Default TH
    expect(await screen.findByText(translations.th.cacheManagerTitle)).toBeInTheDocument();
    await waitFor(() => {
      expect(api.getSyncCacheStats).toHaveBeenCalled();
    });

    // Switch to EN
    await act(async () => {
      fireEvent.click(screen.getByTestId('cache-btn-en'));
    });

    expect(await screen.findByText(translations.en.cacheManagerTitle)).toBeInTheDocument();

    // Switch to cached list tab in EN mode and verify zero Thai characters across both tabs
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: /Cached Emails/i }));
    });

    expect(await screen.findByText('SCBAM Confirmation Note')).toBeInTheDocument();
    const renderedText = container.textContent || '';
    expect(thaiCharRegex.test(renderedText), `Found Thai text in EN SyncCacheManagerModal: ${renderedText}`).toBe(false);
  });
});
