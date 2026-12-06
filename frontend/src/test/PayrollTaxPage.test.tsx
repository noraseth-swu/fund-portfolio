import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { I18nProvider } from '../lib/i18n';
import { ToastProvider } from '../lib/toast';
import { PayrollTaxPage, computeProgressiveThaiTax } from '../components/PayrollTaxPage';
import { computeLiveThaiPit } from '../lib/thaiPit';
import * as api from '../lib/api';

vi.mock('../lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/api')>();
  return {
    ...actual,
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
    const rmfInput = screen.getByLabelText(/Simulate Extra RMF|จำลองซื้อ RMF เพิ่ม/) as HTMLInputElement;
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
});
