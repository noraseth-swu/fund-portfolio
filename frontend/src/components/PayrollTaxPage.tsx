import React, { useState, useEffect, useCallback, useMemo, useRef } from 'react';
import {
  ArrowLeft,
  Receipt,
  Upload,
  Plus,
  Trash2,
  Edit3,
  Check,
  Calculator,
  Sparkles,
  RefreshCw,
  ShieldCheck,
  SlidersHorizontal,
  X,
} from 'lucide-react';
import {
  getPayrollRecords,
  upsertPayrollRecord,
  deletePayrollRecord,
  parsePayrollSlip,
  getTaxSummary,
  updateTaxProfile,
  type PayrollRecord,
  type ParsedPayrollDraft,
  type TaxSummaryResponse,
  type TaxProfile,
} from '../lib/api';
import { extractTextFromPdf, arrayBufferToBase64 } from '../lib/pdfParser';
import { useI18n } from '../lib/i18n';
import { useToast } from '../lib/toast';
import * as Sentry from '@sentry/react';
import { PasswordPromptCard } from './import/PasswordPromptCard';

interface Props {
  isPrivacyMode?: boolean;
  onBack?: () => void;
}

const BRACKETS: Array<{ min: number; max: number | null; rate: number }> = [
  { min: 0, max: 150_000, rate: 0 },
  { min: 150_000, max: 300_000, rate: 0.05 },
  { min: 300_000, max: 500_000, rate: 0.1 },
  { min: 500_000, max: 750_000, rate: 0.15 },
  { min: 750_000, max: 1_000_000, rate: 0.2 },
  { min: 1_000_000, max: 2_000_000, rate: 0.25 },
  { min: 2_000_000, max: 5_000_000, rate: 0.3 },
  { min: 5_000_000, max: null, rate: 0.35 },
];

export function computeProgressiveThaiTax(netTaxableIncome: number): { tax: number; marginalRate: number } {
  let tax = 0;
  let marginalRate = 0;
  for (const b of BRACKETS) {
    if (netTaxableIncome <= b.min) continue;
    const upper = b.max === null ? netTaxableIncome : Math.min(netTaxableIncome, b.max);
    const slice = Math.max(0, upper - b.min);
    if (slice > 0) marginalRate = b.rate * 100;
    tax += slice * b.rate;
  }
  return { tax: Math.round(tax * 100) / 100, marginalRate };
}

const emptyDraft = (year: number): ParsedPayrollDraft => ({
  pay_month: `${year}-${String(new Date().getMonth() + 1).padStart(2, '0')}`,
  employer_name: '',
  gross_salary: 0,
  bonus: 0,
  other_income: 0,
  tax_withheld: 0,
  social_security: 0,
  pvd_employee: 0,
  pvd_employer: 0,
  other_deductions: 0,
  net_pay: 0,
  line_items: [],
});

export const PayrollTaxPage: React.FC<Props> = ({ isPrivacyMode = false, onBack }) => {
  const { t } = useI18n();
  const toast = useToast();

  const [taxYear, setTaxYear] = useState<number>(2026);
  const [records, setRecords] = useState<PayrollRecord[]>([]);
  const [summary, setSummary] = useState<TaxSummaryResponse | null>(null);
  const [profileDraft, setProfileDraft] = useState<TaxProfile | null>(null);
  const [loading, setLoading] = useState(false);

  // Slip scanning & password queue
  const [parsing, setParsing] = useState(false);
  const [pendingDrafts, setPendingDrafts] = useState<Array<{ draft: ParsedPayrollDraft; sourceType: string }>>([]);
  const [manualDraft, setManualDraft] = useState<ParsedPayrollDraft | null>(null);
  const [pendingPdfBuffer, setPendingPdfBuffer] = useState<ArrayBuffer | null>(null);
  const [pdfPassword, setPdfPassword] = useState('');
  const [isPasswordRequired, setIsPasswordRequired] = useState(false);

  // Allowances editor toggle
  const [showAllowancesEditor, setShowAllowancesEditor] = useState(false);
  const [savingProfile, setSavingProfile] = useState(false);

  // What-If Simulator & Full-Year Forecast
  const [extraRmf, setExtraRmf] = useState<number>(0);
  const [extraThaiEsg, setExtraThaiEsg] = useState<number>(0);
  const [forecastEnabled, setForecastEnabled] = useState<boolean>(true);
  const [expectedBonus, setExpectedBonus] = useState<number>(0);

  const fileInputRef = useRef<HTMLInputElement>(null);

  const fmtMoney = useCallback(
    (val: number) => {
      if (isPrivacyMode) return '••••••';
      return val.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    },
    [isPrivacyMode]
  );

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const [recRes, sumRes] = await Promise.all([
        getPayrollRecords(taxYear),
        getTaxSummary(taxYear, {
          project: forecastEnabled,
          expectedBonus,
        }),
      ]);
      setRecords(recRes.records || []);
      setSummary(sumRes);
      setProfileDraft(sumRes.profile);
    } catch (err: any) {
      toast.error(err.message || 'Failed to load payroll & tax data');
    } finally {
      setLoading(false);
    }
  }, [taxYear, forecastEnabled, expectedBonus, toast]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  const processSinglePdf = async (buffer: ArrayBuffer, password?: string) => {
    const parsed = await extractTextFromPdf(buffer, password);
    if (parsed.needsPassword) {
      setPendingPdfBuffer(buffer.slice(0));
      setIsPasswordRequired(true);
      return false;
    }
    setIsPasswordRequired(false);
    setPendingPdfBuffer(null);
    setPdfPassword('');

    const res =
      parsed.text && parsed.text.length > 50
        ? await parsePayrollSlip({ text: parsed.text })
        : await parsePayrollSlip({ pdf_base64: arrayBufferToBase64(buffer.slice(0)) });

    setPendingDrafts((prev) => [...prev, { draft: res.draft, sourceType: 'PDF' }]);
    return true;
  };

  const handleFilesSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files || []);
    if (files.length === 0) return;

    setParsing(true);
    try {
      for (const file of files) {
        const buffer = await file.arrayBuffer();
        const isPdf = file.type === 'application/pdf' || file.name.toLowerCase().endsWith('.pdf');
        if (isPdf) {
          const ok = await processSinglePdf(buffer);
          if (!ok) break;
        } else {
          const b64 = arrayBufferToBase64(buffer);
          const mime = file.type || 'image/png';
          const res = await parsePayrollSlip({ image_base64: b64, mime_type: mime });
          setPendingDrafts((prev) => [...prev, { draft: res.draft, sourceType: 'IMAGE' }]);
        }
      }
    } catch (err: any) {
      Sentry.captureException(err);
      toast.error(err.message || 'Failed to parse payroll slip');
    } finally {
      setParsing(false);
      if (fileInputRef.current) fileInputRef.current.value = '';
    }
  };

  const handlePasswordUnlock = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pendingPdfBuffer || !pdfPassword) return;
    setParsing(true);
    try {
      await processSinglePdf(pendingPdfBuffer, pdfPassword);
    } catch (err: any) {
      toast.error(err.message || t('pdfPasswordWrong'));
    } finally {
      setParsing(false);
    }
  };

  const handleSaveDraft = async (draft: ParsedPayrollDraft, sourceType: string, idx?: number) => {
    try {
      await upsertPayrollRecord({
        ...draft,
        source_type: sourceType,
      });
      toast.success(t('payrollSavedToast', { month: draft.pay_month }));
      if (typeof idx === 'number') {
        setPendingDrafts((prev) => prev.filter((_, i) => i !== idx));
      } else {
        setManualDraft(null);
      }
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || 'Failed to save payroll record');
    }
  };

  const handleDeleteRecord = async (id: string) => {
    try {
      await deletePayrollRecord(id);
      toast.success(t('payrollDeletedToast'));
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || 'Failed to delete record');
    }
  };

  const handleSaveProfile = async (overrideAnnualize?: boolean) => {
    if (!profileDraft) return;
    setSavingProfile(true);
    try {
      const payload = {
        ...profileDraft,
        annualize_projection: overrideAnnualize ?? profileDraft.annualize_projection,
      };
      await updateTaxProfile(taxYear, payload);
      toast.success(t('payrollProfileSavedToast'));
      setShowAllowancesEditor(false);
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || 'Failed to save tax profile');
    } finally {
      setSavingProfile(false);
    }
  };

  // Live What-If Optimizer Calculation
  const whatIf = useMemo(() => {
    if (!summary) return null;
    const clampedRmf = Math.min(Math.max(0, extraRmf), summary.quotas.rmf_remaining);
    const clampedEsg = Math.min(Math.max(0, extraThaiEsg), summary.quotas.thai_esg_remaining);
    const extraTotal = clampedRmf + clampedEsg;

    const newNetTaxable = Math.max(0, summary.with_portfolio.net_taxable_income - extraTotal);
    const { tax, marginalRate } = computeProgressiveThaiTax(newNetTaxable);
    const finalTaxPayable = Math.max(tax, summary.with_portfolio.min_tax_40_2);
    const taxSavedVsBaseline = Math.max(0, summary.income_tax_baseline.tax_payable - finalTaxPayable);
    const netDueOrRefund = finalTaxPayable - summary.with_portfolio.total_tax_withheld;

    return {
      clampedRmf,
      clampedEsg,
      newNetTaxable,
      marginalRate,
      finalTaxPayable,
      taxSavedVsBaseline,
      netDueOrRefund,
    };
  }, [summary, extraRmf, extraThaiEsg]);

  return (
    <div className="space-y-6 animate-fade-in pb-16">
      {/* Header */}
      <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4 bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-5 shadow-sm">
        <div className="flex items-start gap-3">
          {onBack && (
            <button
              type="button"
              onClick={onBack}
              className="mt-0.5 px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 hover:bg-slate-100 dark:hover:bg-slate-700 text-xs font-semibold text-slate-700 dark:text-slate-200 flex items-center gap-1.5 transition cursor-pointer"
            >
              <ArrowLeft className="w-4 h-4" />
              <span className="hidden sm:inline">{t('backToDashboard')}</span>
            </button>
          )}
          <div>
            <h1 className="text-lg sm:text-xl font-bold text-slate-900 dark:text-white flex items-center gap-2">
              <Receipt className="w-5 h-5 text-indigo-600 dark:text-indigo-400" />
              <span>{t('payrollPageTitle')}</span>
            </h1>
            <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
              {t('payrollPageSubtitle')}
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <label className="inline-flex items-center gap-2 bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 rounded-xl px-3 py-1.5 text-xs font-semibold text-slate-700 dark:text-slate-200">
            <span>{t('payrollTaxYearLabel')}:</span>
            <select
              value={taxYear}
              onChange={(e) => setTaxYear(Number(e.target.value))}
              className="bg-transparent font-mono font-bold text-indigo-600 dark:text-indigo-400 focus:outline-none cursor-pointer"
            >
              <option value={2026}>2026 (2569)</option>
              <option value={2025}>2025 (2568)</option>
              <option value={2024}>2024 (2567)</option>
            </select>
          </label>

          {profileDraft && (
            <label className="inline-flex items-center gap-2 px-3 py-1.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 text-xs font-semibold text-slate-700 dark:text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={profileDraft.annualize_projection}
                onChange={(e) => {
                  const next = e.target.checked;
                  setProfileDraft({ ...profileDraft, annualize_projection: next });
                  handleSaveProfile(next);
                }}
              />
              <span>{t('payrollProjectRemainingLabel')}</span>
            </label>
          )}

          <button
            type="button"
            onClick={() => setManualDraft(emptyDraft(taxYear))}
            className="px-3.5 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-bold flex items-center gap-1.5 transition cursor-pointer shadow-sm"
          >
            <Plus className="w-4 h-4" />
            <span>{t('payrollAddManualBtn').replace(/^\+\s*/, '')}</span>
          </button>
        </div>
      </div>

      {/* Section 1: Scan & Monthly Ledger */}
      <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-5 shadow-sm space-y-4">
        <div
          onClick={() => fileInputRef.current?.click()}
          className="border-2 border-dashed border-indigo-300 hover:border-indigo-500 dark:border-indigo-800/70 rounded-2xl p-6 flex flex-col items-center justify-center text-center cursor-pointer transition bg-indigo-50/40 hover:bg-indigo-50/70 dark:bg-slate-950/40"
        >
          <input
            ref={fileInputRef}
            type="file"
            accept=".pdf,image/png,image/jpeg,image/webp"
            multiple
            onChange={handleFilesSelected}
            className="hidden"
          />
          <div className="w-11 h-11 rounded-xl bg-indigo-100 dark:bg-indigo-950 text-indigo-600 dark:text-indigo-400 flex items-center justify-center mb-2">
            {parsing ? <RefreshCw className="w-5 h-5 animate-spin" /> : <Upload className="w-5 h-5" />}
          </div>
          <p className="text-sm font-bold text-slate-900 dark:text-white">
            {parsing ? t('payrollParsingStatus') : t('payrollUploadTitle')}
          </p>
          <p className="text-xs text-slate-500 dark:text-slate-400 mt-1 flex items-center gap-1">
            <ShieldCheck className="w-3.5 h-3.5 text-emerald-500 shrink-0" />
            <span>{t('payrollUploadHint')}</span>
          </p>
        </div>

        {isPasswordRequired && (
          <PasswordPromptCard
            pdfPassword={pdfPassword}
            onPasswordChange={setPdfPassword}
            onSubmit={handlePasswordUnlock}
            loading={parsing}
          />
        )}

        {/* Pending Extracted Drafts Review */}
        {pendingDrafts.map(({ draft, sourceType }, idx) => (
          <div
            key={`${draft.pay_month}-${idx}`}
            className="rounded-xl border border-amber-300 dark:border-amber-800 bg-amber-50/50 dark:bg-amber-950/20 p-4 space-y-3"
          >
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold text-amber-800 dark:text-amber-300 flex items-center gap-1.5">
                <Sparkles className="w-4 h-4" />
                <span>{t('payrollDraftTitle')}</span>
              </span>
              <button
                type="button"
                onClick={() => setPendingDrafts((prev) => prev.filter((_, i) => i !== idx))}
                className="text-slate-400 hover:text-slate-700 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <DraftEditorFields
              draft={draft}
              onChange={(updated) =>
                setPendingDrafts((prev) =>
                  prev.map((item, i) => (i === idx ? { ...item, draft: updated } : item))
                )
              }
            />
            <div className="flex justify-end">
              <button
                type="button"
                onClick={() => handleSaveDraft(draft, sourceType, idx)}
                className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer"
              >
                <Check className="w-4 h-4" />
                <span>{t('payrollReviewSaveBtn')}</span>
              </button>
            </div>
          </div>
        ))}

        {/* Manual / Edit Modal Inline */}
        {manualDraft && (
          <div className="rounded-xl border border-indigo-300 dark:border-indigo-800 bg-indigo-50/40 dark:bg-indigo-950/20 p-4 space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold text-indigo-800 dark:text-indigo-300">
                {t('payrollDraftTitle')}
              </span>
              <button
                type="button"
                onClick={() => setManualDraft(null)}
                className="text-slate-400 hover:text-slate-700 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <DraftEditorFields draft={manualDraft} onChange={setManualDraft} />
            <div className="flex justify-end">
              <button
                type="button"
                onClick={() => handleSaveDraft(manualDraft, 'MANUAL')}
                className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer"
              >
                <Check className="w-4 h-4" />
                <span>{t('payrollReviewSaveBtn')}</span>
              </button>
            </div>
          </div>
        )}

        {/* Monthly Ledger Table */}
        <div>
          <h2 className="text-sm font-bold text-slate-900 dark:text-white mb-2.5">
            {t('payrollLedgerTitle')} ({records.length})
          </h2>
          {loading ? (
            <div className="py-8 text-center text-xs text-slate-500">{t('loading')}</div>
          ) : records.length === 0 ? (
            <div className="py-8 text-center text-xs text-slate-500 dark:text-slate-400 border border-slate-200 dark:border-slate-800 rounded-xl">
              {t('payrollNoRecords')}
            </div>
          ) : (
            <div className="overflow-x-auto rounded-xl border border-slate-200 dark:border-slate-800">
              <table className="w-full text-xs">
                <thead className="bg-slate-50 dark:bg-slate-950 text-slate-600 dark:text-slate-400 border-b border-slate-200 dark:border-slate-800">
                  <tr>
                    <th className="p-2.5 text-left">{t('payrollMonthCol')}</th>
                    <th className="p-2.5 text-left">{t('payrollEmployerCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollSalaryCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollBonusCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollOtherIncomeCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollPvdCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollSsoCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollTaxWithheldCol')}</th>
                    <th className="p-2.5 text-right">{t('payrollNetPayCol')}</th>
                    <th className="p-2.5 text-center w-20" />
                  </tr>
                </thead>
                <tbody>
                  {records.map((r) => (
                    <tr
                      key={r.id}
                      className="border-b border-slate-100 dark:border-slate-800/60 last:border-0 hover:bg-slate-50 dark:hover:bg-slate-800/40"
                    >
                      <td className="p-2.5 font-mono font-bold text-slate-900 dark:text-white">{r.pay_month}</td>
                      <td className="p-2.5 text-slate-600 dark:text-slate-300">{r.employer_name || '—'}</td>
                      <td className="p-2.5 text-right font-mono">{fmtMoney(r.gross_salary)}</td>
                      <td className="p-2.5 text-right font-mono">{fmtMoney(r.bonus)}</td>
                      <td className="p-2.5 text-right font-mono">{fmtMoney(r.other_income)}</td>
                      <td className="p-2.5 text-right font-mono text-indigo-600 dark:text-indigo-400">{fmtMoney(r.pvd_employee)}</td>
                      <td className="p-2.5 text-right font-mono">{fmtMoney(r.social_security)}</td>
                      <td className="p-2.5 text-right font-mono text-amber-600 dark:text-amber-400">{fmtMoney(r.tax_withheld)}</td>
                      <td className="p-2.5 text-right font-mono font-bold text-emerald-600 dark:text-emerald-400">{fmtMoney(r.net_pay)}</td>
                      <td className="p-2.5 text-center">
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() =>
                              setManualDraft({
                                pay_month: r.pay_month,
                                employer_name: r.employer_name || '',
                                gross_salary: r.gross_salary,
                                bonus: r.bonus,
                                other_income: r.other_income,
                                tax_withheld: r.tax_withheld,
                                social_security: r.social_security,
                                pvd_employee: r.pvd_employee,
                                pvd_employer: r.pvd_employer,
                                other_deductions: r.other_deductions,
                                net_pay: r.net_pay,
                              })
                            }
                            className="p-1 text-slate-400 hover:text-indigo-500 cursor-pointer"
                            aria-label={`Edit ${r.pay_month}`}
                          >
                            <Edit3 className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => handleDeleteRecord(r.id)}
                            className="p-1 text-slate-400 hover:text-rose-500 cursor-pointer"
                            aria-label={`Delete ${r.pay_month}`}
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>

      {/* Section 2 & 3 Grid */}
      {summary && (
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6">
          {/* Section 2: Income Tax Summary (Baseline) */}
          <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-5 shadow-sm space-y-4">
            <div className="flex items-start justify-between gap-2">
              <div>
                <h2 className="text-base font-bold text-slate-900 dark:text-white flex items-center gap-2">
                  <Calculator className="w-4 h-4 text-indigo-600 dark:text-indigo-400" />
                  <span>{t('payrollIncomeTaxTitle')}</span>
                </h2>
                <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
                  {t('payrollIncomeTaxSubtitle')}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setShowAllowancesEditor((v) => !v)}
                className="px-3 py-1.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
              >
                <SlidersHorizontal className="w-3.5 h-3.5" />
                <span>{t('payrollAllowancesEditTitle')}</span>
              </button>
            </div>

            {/* Full-Year Tax Forecast Banner */}
            {summary.months_recorded > 0 && summary.months_recorded < 12 && (
              <div className="p-3.5 rounded-xl border border-indigo-200 dark:border-indigo-800/60 bg-indigo-50/50 dark:bg-indigo-950/20 space-y-2.5 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="font-bold text-indigo-800 dark:text-indigo-300">
                      {t('payrollForecastTitle')}
                    </div>
                    <div className="text-[11px] text-slate-600 dark:text-slate-400">
                      {summary.is_projected
                        ? t('payrollForecastBadge', {
                            recorded: summary.months_recorded,
                            added: summary.projected_months_added ?? 12 - summary.months_recorded,
                          })
                        : t('payrollForecastYtdBadge', { recorded: summary.months_recorded })}
                    </div>
                  </div>
                  <label className="inline-flex items-center gap-1.5 font-semibold text-indigo-700 dark:text-indigo-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={forecastEnabled}
                      onChange={(e) => setForecastEnabled(e.target.checked)}
                    />
                    <span>{t('payrollProjectRemainingLabel')}</span>
                  </label>
                </div>

                {forecastEnabled && (
                  <label className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-indigo-200/70 dark:border-indigo-800/40">
                    <span className="text-[11px] font-semibold text-slate-700 dark:text-slate-300">
                      {t('payrollForecastExpectedBonus')}
                    </span>
                    <CommaNumberInput
                      value={expectedBonus}
                      min={0}
                      onChange={setExpectedBonus}
                      className="w-40 px-2.5 py-1 rounded-lg border border-indigo-200 dark:border-indigo-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                    />
                  </label>
                )}
              </div>
            )}

            {showAllowancesEditor && profileDraft && (
              <div className="p-4 rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/60 space-y-3">
                <div className="grid grid-cols-2 sm:grid-cols-3 gap-2.5 text-xs">
                  {(
                    [
                      ['income_40_2', t('payrollIncome402')],
                      ['tax_withheld_40_2', t('payrollTaxWithheld402')],
                      ['personal_allowance', t('payrollPersonalAllowance')],
                      ['spouse_allowance', t('payrollSpouseAllowance')],
                      ['child_allowance', t('payrollChildAllowance')],
                      ['parent_allowance', t('payrollParentAllowance')],
                      ['disabled_allowance', t('payrollDisabledAllowance')],
                      ['life_insurance', t('payrollLifeInsurance')],
                      ['health_insurance', t('payrollHealthInsurance')],
                      ['parent_health_insurance', t('payrollParentHealthInsurance')],
                      ['pension_insurance', t('payrollPensionInsurance')],
                      ['home_loan_interest', t('payrollHomeLoanInterest')],
                      ['easy_e_receipt', t('payrollEasyEReceipt')],
                      ['domestic_travel_allowance', t('payrollDomesticTravel')],
                      ['political_party_donation', t('payrollPoliticalParty')],
                      ['donation_education_2x', t('payrollDonationEdu2x')],
                      ['donation_general', t('payrollDonationGeneral')],
                    ] as Array<[keyof TaxProfile, string]>
                  ).map(([field, label]) => (
                    <label key={field} className="block">
                      <span className="text-[11px] text-slate-600 dark:text-slate-400 block mb-0.5 truncate">
                        {label}
                      </span>
                      <CommaNumberInput
                        value={Number(profileDraft[field] ?? 0)}
                        min={0}
                        onChange={(val) =>
                          setProfileDraft({
                            ...profileDraft,
                            [field]: val,
                          })
                        }
                        className="w-full px-2.5 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                      />
                    </label>
                  ))}
                </div>
                <div className="flex justify-end">
                  <button
                    type="button"
                    disabled={savingProfile}
                    onClick={() => handleSaveProfile()}
                    className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-bold cursor-pointer"
                  >
                    {t('payrollSaveProfileBtn')}
                  </button>
                </div>
              </div>
            )}

            <div className="space-y-2 text-xs">
              <TaxRow label={t('payrollGrossIncome401')} value={fmtMoney(summary.income_tax_baseline.income_40_1_gross)} />
              <TaxRow label={t('payrollPvdExemptOver10k')} value={`-${fmtMoney(summary.income_tax_baseline.pvd_exempt_over_10k)}`} muted />
              {summary.income_tax_baseline.income_40_2 > 0 && (
                <TaxRow label={t('payrollIncome402')} value={`+${fmtMoney(summary.income_tax_baseline.income_40_2)}`} />
              )}
              <TaxRow label={t('payrollExpense50Pct')} value={`-${fmtMoney(summary.income_tax_baseline.standard_expense_deduction)}`} muted />
              <TaxRow label={t('payrollTotalAllowances')} value={`-${fmtMoney(summary.income_tax_baseline.total_allowances)}`} muted />
              <TaxRow label={t('payrollNetTaxableIncome')} value={fmtMoney(summary.income_tax_baseline.net_taxable_income)} bold />
              <div className="border-t border-slate-200 dark:border-slate-800 my-2 pt-2 space-y-2">
                <TaxRow
                  label={`${t('payrollTaxPayable')} (${t('payrollMarginalBracket', { rate: summary.income_tax_baseline.marginal_rate_percent })})`}
                  value={fmtMoney(summary.income_tax_baseline.tax_payable)}
                  bold
                />
                <TaxRow label={t('payrollWithheldTotal')} value={fmtMoney(summary.income_tax_baseline.total_tax_withheld)} />
                <div
                  className={`p-3 rounded-xl border flex items-center justify-between font-bold ${
                    summary.income_tax_baseline.net_tax_due_or_refund <= 0
                      ? 'bg-emerald-50 dark:bg-emerald-950/30 border-emerald-200 dark:border-emerald-800 text-emerald-700 dark:text-emerald-300'
                      : 'bg-rose-50 dark:bg-rose-950/30 border-rose-200 dark:border-rose-800 text-rose-700 dark:text-rose-300'
                  }`}
                >
                  <span>
                    {summary.income_tax_baseline.net_tax_due_or_refund <= 0
                      ? t('payrollTaxRefundLabel')
                      : t('payrollTaxDueLabel')}
                  </span>
                  <span className="font-mono text-base">
                    {fmtMoney(Math.abs(summary.income_tax_baseline.net_tax_due_or_refund))}
                  </span>
                </div>
              </div>
            </div>
          </div>

          {/* Section 3: Portfolio Tax Optimizer (What-If) */}
          <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-5 shadow-sm space-y-4">
            <div>
              <h2 className="text-base font-bold text-slate-900 dark:text-white flex items-center gap-2">
                <Sparkles className="w-4 h-4 text-emerald-600 dark:text-emerald-400" />
                <span>{t('payrollOptimizerTitle')}</span>
              </h2>
              <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
                {t('payrollOptimizerSubtitle')}
              </p>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div className="p-3.5 rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/50">
                <div className="text-[11px] text-slate-500">{t('payrollPortfolioBoughtRmf')}</div>
                <div className="text-base font-bold font-mono text-slate-900 dark:text-white mt-0.5">
                  {fmtMoney(summary.portfolio_purchases.rmf_amount)}
                </div>
                <div className="text-[11px] text-indigo-600 dark:text-indigo-400 font-mono mt-0.5">
                  {t('payrollRemainingQuota', { amt: fmtMoney(summary.quotas.rmf_remaining) })}
                </div>
              </div>

              <div className="p-3.5 rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/50">
                <div className="text-[11px] text-slate-500">{t('payrollPortfolioBoughtThaiEsg')}</div>
                <div className="text-base font-bold font-mono text-slate-900 dark:text-white mt-0.5">
                  {fmtMoney(summary.portfolio_purchases.thai_esg_amount)}
                </div>
                <div className="text-[11px] text-emerald-600 dark:text-emerald-400 font-mono mt-0.5">
                  {t('payrollRemainingQuota', { amt: fmtMoney(summary.quotas.thai_esg_remaining) })}
                </div>
              </div>
            </div>

            {/* Interactive What-If Inputs */}
            <div className="space-y-3 p-4 rounded-xl border border-emerald-200 dark:border-emerald-800/50 bg-emerald-50/40 dark:bg-emerald-950/15">
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
                <label className="block">
                  <span className="font-semibold text-slate-700 dark:text-slate-300 block mb-1">
                    {t('payrollWhatIfRmf')}
                  </span>
                  <CommaNumberInput
                    value={extraRmf}
                    min={0}
                    max={summary.quotas.rmf_remaining}
                    onChange={setExtraRmf}
                    ariaLabel={t('payrollWhatIfRmf')}
                    className="w-full px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                  />
                </label>

                <label className="block">
                  <span className="font-semibold text-slate-700 dark:text-slate-300 block mb-1">
                    {t('payrollWhatIfThaiEsg')}
                  </span>
                  <CommaNumberInput
                    value={extraThaiEsg}
                    min={0}
                    max={summary.quotas.thai_esg_remaining}
                    onChange={setExtraThaiEsg}
                    ariaLabel={t('payrollWhatIfThaiEsg')}
                    className="w-full px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                  />
                </label>
              </div>

              {whatIf && (
                <div className="pt-2 border-t border-emerald-200 dark:border-emerald-800/40 space-y-2 text-xs">
                  <TaxRow
                    label={t('payrollTaxSavedResult')}
                    value={`+${fmtMoney(whatIf.taxSavedVsBaseline)}`}
                    bold
                  />
                  <TaxRow
                    label={`${t('payrollAfterOptTax')} (${t('payrollMarginalBracket', { rate: whatIf.marginalRate })})`}
                    value={
                      whatIf.netDueOrRefund <= 0
                        ? `${t('payrollTaxRefundLabel')}: ${fmtMoney(Math.abs(whatIf.netDueOrRefund))}`
                        : `${t('payrollTaxDueLabel')}: ${fmtMoney(whatIf.netDueOrRefund)}`
                    }
                    bold
                  />
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

const TaxRow: React.FC<{ label: string; value: string; bold?: boolean; muted?: boolean }> = ({
  label,
  value,
  bold,
  muted,
}) => (
  <div
    className={`flex items-center justify-between ${
      bold
        ? 'font-bold text-slate-900 dark:text-white'
        : muted
        ? 'text-slate-500 dark:text-slate-400'
        : 'text-slate-700 dark:text-slate-200'
    }`}
  >
    <span>{label}</span>
    <span className="font-mono">{value}</span>
  </div>
);

const DraftEditorFields: React.FC<{
  draft: ParsedPayrollDraft;
  onChange: (next: ParsedPayrollDraft) => void;
}> = ({ draft, onChange }) => {
  const { t } = useI18n();
  return (
    <div className="grid grid-cols-2 sm:grid-cols-5 gap-2.5 text-xs">
      <label className="block">
        <span className="text-[11px] text-slate-500 block mb-0.5">{t('payrollMonthCol')} (YYYY-MM)</span>
        <input
          type="text"
          value={draft.pay_month}
          onChange={(e) => onChange({ ...draft, pay_month: e.target.value })}
          className="w-full px-2.5 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono"
        />
      </label>
      <label className="block">
        <span className="text-[11px] text-slate-500 block mb-0.5">{t('payrollEmployerCol')}</span>
        <input
          type="text"
          value={draft.employer_name || ''}
          onChange={(e) => onChange({ ...draft, employer_name: e.target.value })}
          className="w-full px-2.5 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900"
        />
      </label>
      {(
        [
          ['gross_salary', t('payrollSalaryCol')],
          ['bonus', t('payrollBonusCol')],
          ['other_income', t('payrollOtherIncomeCol')],
          ['pvd_employee', t('payrollPvdCol')],
          ['social_security', t('payrollSsoCol')],
          ['tax_withheld', t('payrollTaxWithheldCol')],
          ['net_pay', t('payrollNetPayCol')],
        ] as Array<[keyof ParsedPayrollDraft, string]>
      ).map(([field, label]) => (
        <label key={field} className="block">
          <span className="text-[11px] text-slate-500 block mb-0.5">{label}</span>
          <CommaNumberInput
            value={Number(draft[field] ?? 0)}
            min={0}
            onChange={(val) => onChange({ ...draft, [field]: val })}
            className="w-full px-2.5 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-right"
          />
        </label>
      ))}
    </div>
  );
};

const CommaNumberInput: React.FC<{
  value: number;
  onChange: (val: number) => void;
  min?: number;
  max?: number;
  className?: string;
  ariaLabel?: string;
}> = ({ value, onChange, min, max, className, ariaLabel }) => {
  const [editingText, setEditingText] = useState<string | null>(null);

  const formatted = Number.isFinite(value)
    ? value.toLocaleString('en-US', { maximumFractionDigits: 2 })
    : '0';

  return (
    <input
      type="text"
      inputMode="decimal"
      aria-label={ariaLabel}
      value={editingText !== null ? editingText : formatted}
      onFocus={() => setEditingText(value === 0 ? '' : String(value))}
      onBlur={() => setEditingText(null)}
      onChange={(e) => {
        const raw = e.target.value.replace(/,/g, '');
        if (raw === '' || raw === '.') {
          setEditingText(e.target.value);
          onChange(0);
          return;
        }
        if (!/^\d*\.?\d*$/.test(raw)) return;
        setEditingText(e.target.value);
        let num = Number(raw);
        if (!Number.isFinite(num)) num = 0;
        if (typeof min === 'number') num = Math.max(min, num);
        if (typeof max === 'number') num = Math.min(max, num);
        onChange(num);
      }}
      className={className}
    />
  );
};
