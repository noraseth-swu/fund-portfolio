import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { I18nProvider } from '../lib/i18n';
import { ToastProvider } from '../lib/toast';
import { PayrollTaxPage, computeProgressiveThaiTax } from '../components/PayrollTaxPage';
import { computeLiveThaiPit } from '../lib/thaiPit';
import * as api from '../lib/api';
import * as pdfParser from '../lib/pdfParser';

vi.mock('../lib/pdfParser', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/pdfParser')>();
  return {
    ...actual,
    extractTextFromPdf: vi.fn(),
  };
});

vi.mock('../lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/api')>();
  return {
    ...actual,
    parsePayrollSlip: vi.fn(),
    updatePayrollRecord: vi.fn().mockResolvedValue({ success: true, id: 'pr-1', pay_month: '2026-12' }),
    deletePayrollRecord: vi.fn().mockResolvedValue({ success: true }),
    getPayrollRecords: vi.fn().mockResolvedValue({
      tax_year: 2026,
      records: [
        {
          id: 'pr-1',
          user_id: 'u1',
          tax_year: 2026,
          pay_month: '2026-11',
          employer_name: 'Acme Tech Co., Ltd.',
          gross_salary: 70000,
          bonus: 0,
          other_income: 2000,
          tax_withheld: 3500,
          social_security: 875,
          pvd_employee: 4900,
          pvd_employer: 4900,
          other_deductions: 0,
          net_pay: 62725,
          source_type: 'PDF',
        },
      ],
      totals: {
        gross_salary: 70000,
        bonus: 0,
        other_income: 2000,
        total_income_40_1: 72000,
        tax_withheld: 3500,
        social_security: 875,
        pvd_employee: 4900,
        pvd_employer: 4900,
        other_deductions: 0,
        net_pay: 62725,
      },
    }),
    getTaxSummary: vi.fn().mockResolvedValue({
      tax_year: 2026,
      months_recorded: 1,
      is_projected: false,
      payroll_totals: {
        gross_salary: 70000,
        bonus: 0,
        other_income: 2000,
        total_income_40_1: 72000,
        tax_withheld: 3500,
        social_security: 875,
        pvd_employee: 4900,
        pvd_employer: 4900,
        other_deductions: 0,
        net_pay: 62725,
      },
      profile: {
        user_id: 'u1',
        tax_year: 2026,
        income_40_2: 0,
        tax_withheld_40_2: 0,
        personal_allowance: 60000,
        spouse_allowance: 0,
        child_allowance: 0,
        parent_allowance: 0,
        disabled_allowance: 0,
        parent_health_insurance: 0,
        life_insurance: 0,
        health_insurance: 0,
        pension_insurance: 0,
        home_loan_interest: 0,
        political_party_donation: 0,
        easy_e_receipt: 0,
        domestic_travel_allowance: 0,
        donation_general: 0,
        donation_education_2x: 0,
        other_deduction: 0,
        annualize_projection: false,
      },
      portfolio_purchases: { rmf_amount: 50000, thai_esg_amount: 30000, ssf_amount: 0 },
      income_tax_baseline: {
        income_40_1_gross: 1000000,
        pvd_exempt_over_10k: 40000,
        income_40_2: 0,
        assessable_income_after_pvd: 960000,
        standard_expense_deduction: 100000,
        income_after_expense: 860000,
        pvd_allowance_up_to_10k: 10000,
        personal_and_other_allowances: 60000,
        portfolio_tax_fund_deduction: 0,
        total_allowances: 70000,
        donation_deduction: 0,
        net_taxable_income: 790000,
        marginal_rate_percent: 20,
        calculated_tax: 73000,
        min_tax_40_2: 0,
        tax_payable: 73000,
        total_tax_withheld: 50000,
        net_tax_due_or_refund: 23000,
        brackets: [],
      },
      with_portfolio: {
        income_40_1_gross: 1000000,
        pvd_exempt_over_10k: 40000,
        income_40_2: 0,
        assessable_income_after_pvd: 960000,
        standard_expense_deduction: 100000,
        income_after_expense: 860000,
        pvd_allowance_up_to_10k: 10000,
        personal_and_other_allowances: 60000,
        portfolio_tax_fund_deduction: 80000,
        total_allowances: 150000,
        donation_deduction: 0,
        net_taxable_income: 710000,
        marginal_rate_percent: 15,
        calculated_tax: 59000,
        min_tax_40_2: 0,
        tax_payable: 59000,
        total_tax_withheld: 50000,
        net_tax_due_or_refund: 9000,
        brackets: [],
      },
      quotas: {
        rmf_max_quota: 300000,
        rmf_used: 50000,
        rmf_remaining: 250000,
        thai_esg_max_quota: 300000,
        thai_esg_used: 30000,
        thai_esg_remaining: 270000,
        retirement_bucket_cap: 500000,
        retirement_bucket_used: 100000,
        retirement_bucket_remaining: 400000,
      },
    }),
    upsertPayrollRecord: vi.fn().mockResolvedValue({ success: true, pay_month: '2026-12' }),
  };
});

describe('PayrollTaxPage & Thai PIT Engine', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('computes progressive Thai tax brackets accurately', () => {
    expect(computeProgressiveThaiTax(150000)).toEqual({ tax: 0, marginalRate: 0 });
    expect(computeProgressiveThaiTax(436166.06).tax).toBeCloseTo(21116.61, 2);
    expect(computeProgressiveThaiTax(436166.06).marginalRate).toBe(10);

    const live = computeLiveThaiPit(
      {
        gross_salary: 875438,
        bonus: 0,
        other_income: 0,
        total_income_40_1: 875438,
        tax_withheld: 51563,
        social_security: 9000,
        pvd_employee: 46020,
        pvd_employer: 0,
        other_deductions: 0,
        net_pay: 0,
      },
      {
        user_id: 'u1',
        tax_year: 2025,
        income_40_2: 60000,
        tax_withheld_40_2: 1800,
        personal_allowance: 60000,
        spouse_allowance: 0,
        child_allowance: 0,
        parent_allowance: 60000,
        disabled_allowance: 60000,
        parent_health_insurance: 0,
        life_insurance: 38496,
        health_insurance: 25000,
        pension_insurance: 0,
        home_loan_interest: 78499.28,
        political_party_donation: 0,
        easy_e_receipt: 20857.66,
        domestic_travel_allowance: 1399,
        donation_general: 0,
        donation_education_2x: 0,
        other_deduction: 0,
        nsf_contribution: 0,
        pregnancy_childbirth: 0,
        social_enterprise: 0,
        thai_esgx: 0,
        home_construction: 0,
        art_purchase: 0,
        annualize_projection: false,
      },
      { rmf_amount: 0, thai_esg_amount: 0, ssf_amount: 0 }
    );
    expect(live.tax_payable).toBeCloseTo(21116.61, 2);
    expect(live.net_tax_due_or_refund).toBeCloseTo(-32246.39, 2);
  });

  it('renders monthly ledger, tax summary, portfolio optimizer, and supports privacy masking', async () => {
    const { rerender } = render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    expect(await screen.findByText('Acme Tech Co., Ltd.')).toBeInTheDocument();
    expect(screen.getByText('2026-11')).toBeInTheDocument();
    expect(screen.getByText('70,000.00')).toBeInTheDocument();

    // What-If Simulator input accepts comma-formatted numbers and formats on blur
    const rmfInput = (await screen.findByLabelText(/Simulate Extra RMF|จำลองซื้อ RMF เพิ่ม/)) as HTMLInputElement;
    fireEvent.focus(rmfInput);
    fireEvent.change(rmfInput, { target: { value: '100,000' } });
    fireEvent.blur(rmfInput);
    expect(rmfInput.value).toBe('100,000');
    await waitFor(() => {
      expect(api.getPayrollRecords).toHaveBeenCalled();
    });

    // Privacy mode masks figures
    rerender(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={true} />
        </I18nProvider>
      </ToastProvider>
    );
    expect(screen.queryByText('70,000.00')).not.toBeInTheDocument();
    expect(screen.getAllByText('••••••').length).toBeGreaterThan(3);
  });

  it('preserves remaining files in queue when a PDF requires password and reuses unlocked password', async () => {
    const extractSpy = vi.mocked(pdfParser.extractTextFromPdf).mockImplementation(async (buf, pwd) => {
      const marker = new TextDecoder().decode(new Uint8Array(buf));
      if (marker.includes('locked')) {
        if (pwd === 'secret123') {
          return { text: `Salary Slip ${marker} Net Pay 50000 Gross 60000 Tax 2000`, pageCount: 1, needsPassword: false };
        }
        return { text: '', pageCount: 0, needsPassword: true };
      }
      return { text: `Salary Slip ${marker} Net Pay 50000 Gross 60000 Tax 2000`, pageCount: 1, needsPassword: false };
    });

    const parseSpy = vi.mocked(api.parsePayrollSlip).mockImplementation(async (payload) => {
      const month = payload.text?.includes('slip-1')
        ? '2026-01'
        : payload.text?.includes('slip-2')
          ? '2026-02'
          : '2026-03';
      return {
        success: true,
        draft: {
          tax_year: 2026,
          pay_month: month,
          employer_name: 'Acme Tech Co., Ltd.',
          gross_salary: 60000,
          bonus: 0,
          other_income: 0,
          tax_withheld: 2000,
          social_security: 750,
          pvd_employee: 3000,
          pvd_employer: 3000,
          other_deductions: 0,
          net_pay: 54250,
          confidence: 0.99,
        },
      };
    });

    const { container } = render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    await screen.findByText('Acme Tech Co., Ltd.');

    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;
    const makePdf = (name: string, content: string) => {
      const f = new File([content], name, { type: 'application/pdf' });
      Object.defineProperty(f, 'arrayBuffer', {
        value: async () => new TextEncoder().encode(content).buffer,
      });
      return f;
    };

    const files = [
      makePdf('slip-1.pdf', 'open slip-1'),
      makePdf('slip-2.pdf', 'locked slip-2'),
      makePdf('slip-3.pdf', 'locked slip-3'),
    ];

    Object.defineProperty(fileInput, 'files', { value: files, configurable: true });
    fireEvent.change(fileInput);

    await waitFor(() => {
      expect(extractSpy).toHaveBeenCalledTimes(2);
    });
    // Should pause on slip-2.pdf and show password prompt with remaining count = 1
    expect(await screen.findByText('slip-2.pdf')).toBeInTheDocument();

    const pwdInput = screen.getByPlaceholderText(/Enter password|กรอกรหัสผ่าน/i);
    fireEvent.change(pwdInput, { target: { value: 'secret123' } });
    fireEvent.submit(pwdInput.closest('form')!);

    // All 3 slips (slip-1, slip-2, slip-3) should be parsed into pending drafts
    await waitFor(() => {
      expect(parseSpy).toHaveBeenCalledTimes(3);
    });
    expect(screen.queryByText('slip-2.pdf')).not.toBeInTheDocument();

    extractSpy.mockRestore();
    parseSpy.mockRestore();
  });

  it('copies previous year allowances into Pnd90FormSection inputs and preserves them across forecast toggle', async () => {
    const getSummaryMock = vi.mocked(api.getTaxSummary);
    const baseSummary = await getSummaryMock(2026);
    getSummaryMock.mockImplementation(async (year) => {
      if (year === 2025) {
        return {
          ...baseSummary,
          tax_year: 2025,
          profile: {
            ...baseSummary.profile,
            tax_year: 2025,
            parent_allowance: 60000,
            life_insurance: 15460,
            health_insurance: 25000,
            home_loan_interest: 78499.28,
            political_party_donation: 1500,
            easy_e_receipt: 20857.66,
          },
        };
      }
      return {
        ...baseSummary,
        rules: {
          tax_year: 2026,
          easy_e_receipt_enabled: false,
          easy_e_receipt_max: 0,
          domestic_travel_enabled: false,
          domestic_travel_max: 0,
          thai_esgx_enabled: false,
          home_construction_enabled: false,
          home_construction_max: 0,
          art_purchase_enabled: true,
          art_purchase_max: 100000,
          sso_max: 10500,
          ssf_enabled: false,
          ssf_max: 0,
          thai_esg_max: 300000,
        },
      };
    });

    render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    const copyBtn = await screen.findByRole('button', { name: /2025/ });
    fireEvent.click(copyBtn);

    const lifeInput = await screen.findByLabelText(/^7\.1 /) as HTMLInputElement;
    await waitFor(() => {
      expect(lifeInput.value).toBe('15,460');
    });
    const homeInput = screen.getByLabelText(/^11\. /) as HTMLInputElement;
    expect(homeInput.value).toBe('78,499.28');
    const politicalInput = screen.getByLabelText(/^15\. /) as HTMLInputElement;
    expect(politicalInput.value).toBe('1,500');

    // Toggling forecast should NOT wipe copied unsaved allowances
    const callsBefore = getSummaryMock.mock.calls.length;
    const forecastCheckbox = screen.getAllByLabelText(/ประมาณการครบ 12 เดือน|Project full 12 months/i)[0];
    fireEvent.click(forecastCheckbox);
    await waitFor(() => {
      expect(getSummaryMock.mock.calls.length).toBeGreaterThan(callsBefore);
    });
    expect((screen.getByLabelText(/^7\.1 /) as HTMLInputElement).value).toBe('15,460');
  });

  it('updates existing PDF row by id preserving source_type and confirms before deleting', async () => {
    const updateMock = vi.mocked(api.updatePayrollRecord);
    const deleteMock = vi.mocked(api.deletePayrollRecord);
    updateMock.mockClear();
    deleteMock.mockClear();

    render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    const editBtn = await screen.findByLabelText(/Edit 2026-11|แก้ไขเดือน 2026-11/i);
    fireEvent.click(editBtn);

    const monthInput = screen.getByDisplayValue('2026-11') as HTMLInputElement;
    fireEvent.change(monthInput, { target: { value: '2026-12' } });

    const saveBtn = screen.getByRole('button', { name: /Save to Ledger|ยืนยันบันทึกลงประวัติรายเดือน/i });
    fireEvent.click(saveBtn);

    await waitFor(() => {
      expect(updateMock).toHaveBeenCalledWith(
        'pr-1',
        expect.objectContaining({
          pay_month: '2026-12',
          source_type: 'PDF',
        })
      );
    });

    // Delete must open confirmation dialog first and NOT delete immediately
    const deleteBtn = screen.getByLabelText(/Delete 2026-11|ลบเดือน 2026-11/i);
    fireEvent.click(deleteBtn);
    expect(deleteMock).not.toHaveBeenCalled();

    const dialog = await screen.findByRole('dialog');
    const confirmDeleteBtn = dialog.querySelector('button.bg-rose-600') as HTMLButtonElement;
    fireEvent.click(confirmDeleteBtn);

    await waitFor(() => {
      expect(deleteMock).toHaveBeenCalledWith('pr-1');
    });
  });

  it('preserves forecast=false after saving a record without stale loadAll closure', async () => {
    const getSummaryMock = vi.mocked(api.getTaxSummary);
    const updateMock = vi.mocked(api.updatePayrollRecord);
    getSummaryMock.mockClear();
    updateMock.mockClear();

    render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    await screen.findByText('Acme Tech Co., Ltd.');

    // Uncheck forecast
    const forecastCheckbox = screen.getAllByLabelText(/ประมาณการครบ 12 เดือน|Project full 12 months/i)[0] as HTMLInputElement;
    expect(forecastCheckbox.checked).toBe(true);
    fireEvent.click(forecastCheckbox);

    await waitFor(() => {
      expect(getSummaryMock).toHaveBeenLastCalledWith(
        expect.any(Number),
        expect.objectContaining({ project: false })
      );
    });

    getSummaryMock.mockClear();

    // Edit & save record -> loadAll must NOT call getTaxSummary with stale project=true
    const editBtn = screen.getByLabelText(/Edit 2026-11|แก้ไขเดือน 2026-11/i);
    fireEvent.click(editBtn);
    const saveBtn = screen.getByRole('button', { name: /Save to Ledger|ยืนยันบันทึกลงประวัติรายเดือน/i });
    fireEvent.click(saveBtn);

    await waitFor(() => {
      expect(updateMock).toHaveBeenCalled();
      expect(getSummaryMock).toHaveBeenCalled();
    });

    for (const call of getSummaryMock.mock.calls) {
      expect(call[1]).toEqual(expect.objectContaining({ project: false }));
    }
  });

  it('calls getTaxSummary once on mount and shows error toast when summary fails', async () => {
    const getSummaryMock = vi.mocked(api.getTaxSummary);
    getSummaryMock.mockClear();

    const { unmount } = render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    await screen.findByText('Acme Tech Co., Ltd.');
    await waitFor(() => {
      expect(getSummaryMock).toHaveBeenCalledTimes(1);
    });
    unmount();

    // Now simulate summary failure -> error toast must appear
    getSummaryMock.mockRejectedValueOnce(new Error('Summary service unavailable'));
    render(
      <ToastProvider>
        <I18nProvider>
          <PayrollTaxPage isPrivacyMode={false} />
        </I18nProvider>
      </ToastProvider>
    );

    expect(await screen.findByText('Summary service unavailable')).toBeInTheDocument();
  });
});
