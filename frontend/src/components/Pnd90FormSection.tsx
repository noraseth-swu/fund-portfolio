import React, { useMemo } from 'react';
import { FileSpreadsheet, Save, Copy } from 'lucide-react';
import type { TaxProfile, TaxSummaryResponse } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { computeLiveThaiPit } from '../lib/thaiPit';
import { CommaNumberInput } from './CommaNumberInput';

interface Pnd90FormSectionProps {
  summary: TaxSummaryResponse;
  profileDraft: TaxProfile;
  onProfileChange: (next: TaxProfile) => void;
  onSaveProfile: () => void;
  savingProfile: boolean;
  onCopyPrevYear?: () => void;
  copyingPrevYear?: boolean;
  fmtMoney: (val: number) => string;
}

export const Pnd90FormSection: React.FC<Pnd90FormSectionProps> = ({
  summary,
  profileDraft,
  onProfileChange,
  onSaveProfile,
  savingProfile,
  onCopyPrevYear,
  copyingPrevYear = false,
  fmtMoney,
}) => {
  const { t } = useI18n();
  const rules = summary.rules;
  const calc = useMemo(
    () =>
      computeLiveThaiPit(
        summary.payroll_totals,
        profileDraft,
        summary.portfolio_purchases,
        summary.rules
      ),
    [summary.payroll_totals, profileDraft, summary.portfolio_purchases, summary.rules]
  );

  const updateField = (field: keyof TaxProfile, val: number) => {
    onProfileChange({ ...profileDraft, [field]: val });
  };

  const net40_1_and_2 = calc.assessable_income_after_pvd;

  return (
    <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-5 shadow-sm space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 dark:border-slate-800 pb-3">
        <h2 className="text-base font-bold text-slate-900 dark:text-white flex items-center gap-2">
          <FileSpreadsheet className="w-5 h-5 text-indigo-600 dark:text-indigo-400" />
          <span>{t('pnd90FormTitle')}</span>
        </h2>
        <div className="flex flex-wrap items-center gap-2">
          {onCopyPrevYear && (
            <button
              type="button"
              disabled={copyingPrevYear}
              onClick={onCopyPrevYear}
              className="px-3.5 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 hover:bg-slate-100 dark:hover:bg-slate-700 disabled:opacity-50 text-slate-700 dark:text-slate-200 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5" />
              <span>{t('pnd90CopyPrevYearBtn', { year: summary.tax_year - 1 })}</span>
            </button>
          )}
          <button
            type="button"
            disabled={savingProfile}
            onClick={onSaveProfile}
            className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-bold flex items-center gap-1.5 transition cursor-pointer shadow-sm"
          >
            <Save className="w-3.5 h-3.5" />
            <span>{t('payrollSaveProfileBtn')}</span>
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 xl:grid-cols-2 gap-6">
        {/* Left: Part 1 Income + Allowances Schedule (Items 1 - 24) */}
        <div className="space-y-5">
          {/* Part 1: Section 40(1) & 40(2) */}
          <div className="rounded-xl border border-sky-200 dark:border-sky-800/50 bg-sky-50/30 dark:bg-sky-950/10 p-4 space-y-2.5">
            <h3 className="text-xs font-bold text-sky-900 dark:text-sky-300">
              {t('pnd90SecIncomeTitle')}
            </h3>
            <div className="space-y-2 text-xs">
              <AutoLineRow
                label={`1. ${t('payrollGrossIncome401')}`}
                value={fmtMoney(calc.income_40_1_gross)}
                autoLabel={t('pnd90AutoBadge')}
              />
              <AutoLineRow
                label={`2. ${t('payrollPvdExemptOver10k')}`}
                value={`-${fmtMoney(calc.pvd_exempt_over_10k)}`}
                autoLabel={t('pnd90AutoBadge')}
              />
              <InputLineRow
                label={`3. ${t('payrollIncome402')}`}
                value={profileDraft.income_40_2}
                onChange={(v) => updateField('income_40_2', v)}
              />
              <SummaryLineRow label={t('pnd90Line4Net4012')} value={fmtMoney(net40_1_and_2)} />
              <AutoLineRow
                label={`5. ${t('payrollExpense50Pct')}`}
                value={`-${fmtMoney(calc.standard_expense_deduction)}`}
                autoLabel={t('pnd90AutoBadge')}
              />
              <SummaryLineRow
                label={t('pnd90Line6To11')}
                value={fmtMoney(calc.income_after_expense)}
                highlight
              />
            </div>
          </div>

          {/* Allowances Schedule: Items 1 - 24 */}
          <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/40 dark:bg-slate-950/40 p-4 space-y-2.5">
            <h3 className="text-xs font-bold text-slate-800 dark:text-slate-200">
              {t('pnd90SecAllowancesTitle')}
            </h3>
            <div className="space-y-1.5 text-xs">
              <InputLineRow
                label={`1. ${t('payrollPersonalAllowance')}`}
                value={profileDraft.personal_allowance}
                max={60000}
                onChange={(v) => updateField('personal_allowance', v)}
              />
              <InputLineRow
                label={`2. ${t('payrollSpouseAllowance')}`}
                value={profileDraft.spouse_allowance}
                max={60000}
                onChange={(v) => updateField('spouse_allowance', v)}
              />
              <InputLineRow
                label={`3. ${t('payrollChildAllowance')}`}
                value={profileDraft.child_allowance}
                onChange={(v) => updateField('child_allowance', v)}
              />
              <InputLineRow
                label={`4. ${t('payrollParentAllowance')}`}
                value={profileDraft.parent_allowance}
                max={120000}
                onChange={(v) => updateField('parent_allowance', v)}
              />
              <InputLineRow
                label={`5. ${t('payrollDisabledAllowance')}`}
                value={profileDraft.disabled_allowance}
                onChange={(v) => updateField('disabled_allowance', v)}
              />
              <InputLineRow
                label={`6. ${t('payrollParentHealthInsurance')}`}
                value={profileDraft.parent_health_insurance}
                max={15000}
                onChange={(v) => updateField('parent_health_insurance', v)}
              />
              <InputLineRow
                label={`7.1 ${t('payrollLifeInsurance')}`}
                value={profileDraft.life_insurance}
                max={100000}
                onChange={(v) => updateField('life_insurance', v)}
              />
              <InputLineRow
                label={`7.2 ${t('payrollHealthInsurance')}`}
                value={profileDraft.health_insurance}
                max={25000}
                onChange={(v) => updateField('health_insurance', v)}
              />
              <InputLineRow
                label={`7.3 ${t('payrollPensionInsurance')}`}
                value={profileDraft.pension_insurance}
                max={200000}
                onChange={(v) => updateField('pension_insurance', v)}
              />
              <AutoLineRow
                label={t('pnd90Item8PvdUnder10k')}
                value={fmtMoney(calc.pvd_allowance_up_to_10k)}
                autoLabel={t('pnd90AutoBadge')}
              />
              <InputLineRow
                label={t('payrollNsfContribution')}
                value={profileDraft.nsf_contribution}
                max={30000}
                onChange={(v) => updateField('nsf_contribution', v)}
              />
              <AutoLineRow
                label={`10. ${t('payrollPortfolioBoughtRmf')}`}
                value={fmtMoney(calc.rmf_used)}
                autoLabel={t('pnd90AutoBadge')}
              />
              <InputLineRow
                label={`11. ${t('payrollHomeLoanInterest')}`}
                value={profileDraft.home_loan_interest}
                max={100000}
                onChange={(v) => updateField('home_loan_interest', v)}
              />
              <AutoLineRow
                label={`12. ${t('payrollSsoCol')}`}
                value={fmtMoney(calc.sso_used ?? summary.payroll_totals.social_security)}
                autoLabel={t('pnd90AutoBadge')}
              />
              <InputLineRow
                label={t('payrollPregnancyChildbirth')}
                value={profileDraft.pregnancy_childbirth}
                max={60000}
                onChange={(v) => updateField('pregnancy_childbirth', v)}
              />
              <InputLineRow
                label={`15. ${t('payrollPoliticalParty')}`}
                value={profileDraft.political_party_donation}
                max={10000}
                onChange={(v) => updateField('political_party_donation', v)}
              />
              <InputLineRow
                label={t('payrollSocialEnterprise')}
                value={profileDraft.social_enterprise}
                max={100000}
                onChange={(v) => updateField('social_enterprise', v)}
              />
              {(!rules || rules.easy_e_receipt_enabled) && (
                <InputLineRow
                  label={`17. ${t('payrollEasyEReceipt')}`}
                  value={profileDraft.easy_e_receipt}
                  max={rules?.easy_e_receipt_max}
                  onChange={(v) => updateField('easy_e_receipt', v)}
                />
              )}
              <AutoLineRow
                label={`18. ${t('payrollPortfolioBoughtThaiEsg')}`}
                value={fmtMoney(summary.portfolio_purchases.thai_esg_amount)}
                autoLabel={t('pnd90AutoBadge')}
              />
              {(!rules || rules.thai_esgx_enabled) && (
                <InputLineRow
                  label={t('payrollThaiEsgx')}
                  value={profileDraft.thai_esgx}
                  onChange={(v) => updateField('thai_esgx', v)}
                />
              )}
              {(!rules || rules.home_construction_enabled) && (
                <InputLineRow
                  label={t('payrollHomeConstruction')}
                  value={profileDraft.home_construction}
                  max={rules?.home_construction_max ?? 100000}
                  onChange={(v) => updateField('home_construction', v)}
                />
              )}
              {(!rules || rules.art_purchase_enabled) && (
                <InputLineRow
                  label={t('payrollArtPurchase')}
                  value={profileDraft.art_purchase}
                  max={rules?.art_purchase_max ?? 100000}
                  onChange={(v) => updateField('art_purchase', v)}
                />
              )}
              {(!rules || rules.domestic_travel_enabled) && (
                <InputLineRow
                  label={`22. ${t('payrollDomesticTravel')}`}
                  value={profileDraft.domestic_travel_allowance}
                  max={rules?.domestic_travel_max}
                  onChange={(v) => updateField('domestic_travel_allowance', v)}
                />
              )}
              <InputLineRow
                label={t('payrollOtherDeduction')}
                value={profileDraft.other_deduction}
                onChange={(v) => updateField('other_deduction', v)}
              />
              <SummaryLineRow
                label={t('pnd90Item24To11', { label: t('payrollTotalAllowances') })}
                value={fmtMoney(calc.total_allowances)}
                highlight
              />
            </div>
          </div>
        </div>

        {/* Right: Part 11 Tax Waterfall + Progressive Bracket Table */}
        <div className="space-y-5">
          <div className="rounded-xl border border-indigo-200 dark:border-indigo-800/60 bg-indigo-50/30 dark:bg-indigo-950/15 p-4 space-y-2.5 text-xs">
            <h3 className="text-xs font-bold text-indigo-900 dark:text-indigo-300">
              {t('pnd90SecCalcTitle')}
            </h3>
            <SummaryLineRow label={t('pnd90Calc11_1')} value={fmtMoney(calc.income_after_expense)} />
            <SummaryLineRow label={t('pnd90Calc11_2')} value={`-${fmtMoney(calc.total_allowances)}`} />
            <SummaryLineRow
              label={t('pnd90Calc11_3')}
              value={fmtMoney(calc.income_before_donation ?? Math.max(0, calc.income_after_expense - calc.total_allowances))}
            />
            <InputLineRow
              label={t('pnd90Calc11_4')}
              value={profileDraft.donation_education_2x}
              onChange={(v) => updateField('donation_education_2x', v)}
            />
            <InputLineRow
              label={t('pnd90Calc11_6')}
              value={profileDraft.donation_general}
              onChange={(v) => updateField('donation_general', v)}
            />
            <SummaryLineRow
              label={`11.7 ${t('payrollNetTaxableIncome')}`}
              value={fmtMoney(calc.net_taxable_income)}
              highlight
            />
            <SummaryLineRow label={t('pnd90Calc11_8')} value={fmtMoney(calc.calculated_tax)} />
            {calc.min_tax_40_2 > 0 && (
              <SummaryLineRow label={t('pnd90Calc11_9')} value={fmtMoney(calc.min_tax_40_2)} />
            )}
            <SummaryLineRow label={`11.10 ${t('payrollTaxPayable')}`} value={fmtMoney(calc.tax_payable)} highlight />
            <AutoLineRow
              label={t('pnd90WithheldFromPayslips')}
              value={fmtMoney(summary.payroll_totals.tax_withheld)}
              autoLabel={t('pnd90AutoBadge')}
            />
            <InputLineRow
              label={t('pnd90WithheldOtherSources')}
              value={profileDraft.tax_withheld_40_2}
              onChange={(v) => updateField('tax_withheld_40_2', v)}
            />
            <SummaryLineRow
              label={t('pnd90Calc11_15', { label: t('payrollWithheldTotal') })}
              value={`-${fmtMoney(calc.total_tax_withheld)}`}
            />
            <div
              className={`p-3 rounded-xl border flex items-center justify-between font-bold mt-2 ${
                calc.net_tax_due_or_refund <= 0
                  ? 'bg-emerald-50 dark:bg-emerald-950/40 border-emerald-200 dark:border-emerald-800 text-emerald-700 dark:text-emerald-300'
                  : 'bg-rose-50 dark:bg-rose-950/40 border-rose-200 dark:border-rose-800 text-rose-700 dark:text-rose-300'
              }`}
            >
              <span>
                11.16{' '}
                {calc.net_tax_due_or_refund <= 0 ? t('payrollTaxRefundLabel') : t('payrollTaxDueLabel')}
              </span>
              <span className="font-mono text-base">
                {fmtMoney(Math.abs(calc.net_tax_due_or_refund))}
              </span>
            </div>
          </div>

          {/* Progressive Tax Bracket Table */}
          <div className="rounded-xl border border-slate-200 dark:border-slate-800 overflow-hidden">
            <div className="bg-slate-50 dark:bg-slate-950 px-3.5 py-2.5 text-xs font-bold text-slate-700 dark:text-slate-200 border-b border-slate-200 dark:border-slate-800">
              {t('pnd90BracketTableTitle')}
            </div>
            <table className="w-full text-[11px]">
              <thead className="bg-slate-50/60 dark:bg-slate-900/60 text-slate-500 border-b border-slate-200 dark:border-slate-800">
                <tr>
                  <th className="p-2 text-left">{t('pnd90BracketColIncome')}</th>
                  <th className="p-2 text-right">{t('pnd90BracketColRate')}</th>
                  <th className="p-2 text-right">{t('pnd90BracketColTaxable')}</th>
                  <th className="p-2 text-right">{t('pnd90BracketColTax')}</th>
                </tr>
              </thead>
              <tbody>
                {calc.brackets.map((b) => (
                  <tr
                    key={b.min_income}
                    className={`border-b border-slate-100 dark:border-slate-800/60 last:border-0 ${
                      b.taxable_in_bracket > 0
                        ? 'bg-indigo-50/70 dark:bg-indigo-950/30 text-slate-900 dark:text-slate-100 font-semibold'
                        : 'text-slate-500 dark:text-slate-400'
                    }`}
                  >
                    <td className="p-2 font-mono">
                      {b.min_income.toLocaleString()} – {b.max_income ? b.max_income.toLocaleString() : '∞'}
                    </td>
                    <td className="p-2 text-right font-mono">{b.rate_percent}%</td>
                    <td className="p-2 text-right font-mono">{fmtMoney(b.taxable_in_bracket)}</td>
                    <td className="p-2 text-right font-mono">{fmtMoney(b.tax_in_bracket)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </div>
  );
};

const AutoLineRow: React.FC<{ label: string; value: string; autoLabel: string }> = ({
  label,
  value,
  autoLabel,
}) => (
  <div className="flex items-center justify-between gap-2 py-1">
    <span className="text-slate-600 dark:text-slate-300 flex items-center gap-1.5">
      <span>{label}</span>
      <span className="px-1.5 py-0.5 rounded bg-indigo-100 dark:bg-indigo-950 text-indigo-700 dark:text-indigo-300 text-[9px] font-bold">
        {autoLabel}
      </span>
    </span>
    <span className="font-mono font-semibold text-slate-900 dark:text-white">{value}</span>
  </div>
);

const InputLineRow: React.FC<{
  label: string;
  value: number;
  max?: number;
  onChange: (val: number) => void;
}> = ({ label, value, max, onChange }) => (
  <div className="flex items-center justify-between gap-2 py-0.5">
    <span className="text-slate-700 dark:text-slate-300 truncate">{label}</span>
    <CommaNumberInput
      value={value}
      min={0}
      max={max}
      onChange={onChange}
      ariaLabel={label}
      className="w-32 shrink-0 px-2.5 py-1 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
    />
  </div>
);

const SummaryLineRow: React.FC<{ label: string; value: string; highlight?: boolean }> = ({
  label,
  value,
  highlight,
}) => (
  <div
    className={`flex items-center justify-between gap-2 py-1 ${
      highlight
        ? 'font-bold text-indigo-900 dark:text-indigo-200 border-t border-slate-200 dark:border-slate-700 pt-1.5 mt-1'
        : 'text-slate-700 dark:text-slate-300'
    }`}
  >
    <span>{label}</span>
    <span className="font-mono">{value}</span>
  </div>
);
