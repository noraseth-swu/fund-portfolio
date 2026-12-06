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
  updatePayrollRecord,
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
import { useConfirm } from '../lib/confirm';
import * as Sentry from '@sentry/react';
import { PasswordPromptCard } from './import/PasswordPromptCard';
import { CommaNumberInput } from './CommaNumberInput';
import { Pnd90FormSection } from './Pnd90FormSection';

interface QueuedSlipFile {
  name: string;
  buffer: ArrayBuffer;
  isPdf: boolean;
  mimeType: string;
}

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
  const confirm = useConfirm();

  const currentYear = new Date().getFullYear();
  const taxYearOptions = useMemo(
    () => [currentYear, currentYear - 1, currentYear - 2],
    [currentYear]
  );
  const [taxYear, setTaxYear] = useState<number>(currentYear);
  const [records, setRecords] = useState<PayrollRecord[]>([]);
  const [summary, setSummary] = useState<TaxSummaryResponse | null>(null);
  const [profileDraft, setProfileDraft] = useState<TaxProfile | null>(null);
  const [loading, setLoading] = useState(false);

  // Slip scanning & password queue
  const [parsing, setParsing] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [pendingDrafts, setPendingDrafts] = useState<Array<{ draft: ParsedPayrollDraft; sourceType: string }>>([]);
  const [manualDraft, setManualDraft] = useState<ParsedPayrollDraft | null>(null);
  const [manualDraftMeta, setManualDraftMeta] = useState<{ id?: string; sourceType: string } | null>(null);
  const [savingDraftKey, setSavingDraftKey] = useState<string | null>(null);
  const [confirmDeleteRecord, setConfirmDeleteRecord] = useState<PayrollRecord | null>(null);
  const [pendingFileQueue, setPendingFileQueue] = useState<QueuedSlipFile[]>([]);
  const [pdfPassword, setPdfPassword] = useState('');
  const [isPasswordRequired, setIsPasswordRequired] = useState(false);
  const knownPasswordsRef = useRef<string[]>([]);

  // Allowances editor save state
  const [savingProfile, setSavingProfile] = useState(false);
  const [copyingPrevYear, setCopyingPrevYear] = useState(false);

  // What-If Simulator & Full-Year Forecast
  const [extraRmf, setExtraRmf] = useState<number>(0);
  const [extraThaiEsg, setExtraThaiEsg] = useState<number>(0);
  const [extraByItem, setExtraByItem] = useState<Record<string, number>>({});
  const [extraOtherDeduction, setExtraOtherDeduction] = useState<number>(0);
  const [forecastEnabled, setForecastEnabled] = useState<boolean>(true);
  const [expectedBonus, setExpectedBonus] = useState<number>(0);
  const [debouncedBonus, setDebouncedBonus] = useState<number>(0);

  const fileInputRef = useRef<HTMLInputElement>(null);
  const manualEditorRef = useRef<HTMLDivElement>(null);
  const pnd90FormRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedBonus(expectedBonus), 300);
    return () => window.clearTimeout(timer);
  }, [expectedBonus]);

  const fmtMoney = useCallback(
    (val: number) => {
      if (isPrivacyMode) return '••••••';
      const safe = Number.isFinite(val) ? val : 0;
      return safe.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    },
    [isPrivacyMode]
  );

  const [summaryRequest, setSummaryRequest] = useState<{
    taxYear: number;
    tick: number;
    forceProfile: boolean;
  }>({ taxYear, tick: 0, forceProfile: false });
  const appliedForceTickRef = useRef(0);

  const loadAll = useCallback(
    async (forceProfile = false) => {
      setLoading(true);
      try {
        const recRes = await getPayrollRecords(taxYear);
        setRecords(recRes.records || []);
        setSummaryRequest((prev) => ({
          taxYear,
          tick: prev.tick + 1,
          forceProfile,
        }));
      } catch (err: any) {
        toast.error(err.message || 'Failed to load payroll & tax data');
      } finally {
        setLoading(false);
      }
    },
    [taxYear, toast]
  );

  // Reload only tax summary when forecastEnabled, debouncedBonus, or ledger changes (prevents stale closure, double fetch, and ledger flicker)
  useEffect(() => {
    if (summaryRequest.tick === 0 || summaryRequest.taxYear !== taxYear) {
      return;
    }
    let active = true;
    getTaxSummary(taxYear, {
      project: forecastEnabled,
      expectedBonus: debouncedBonus,
    })
      .then((sumRes) => {
        if (!active) return;
        const shouldForceProfile =
          summaryRequest.forceProfile &&
          appliedForceTickRef.current !== summaryRequest.tick;
        if (shouldForceProfile) {
          appliedForceTickRef.current = summaryRequest.tick;
        }
        setSummary(sumRes);
        setProfileDraft((curr) =>
          shouldForceProfile || !curr || curr.tax_year !== sumRes.profile.tax_year
            ? sumRes.profile
            : curr
        );
      })
      .catch((err: any) => {
        if (active) {
          toast.error(err?.message || 'Failed to load tax summary');
        }
      });
    return () => {
      active = false;
    };
  }, [summaryRequest, taxYear, forecastEnabled, debouncedBonus, toast]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  const tryExtractPdfWithKnownPasswords = async (
    buffer: ArrayBuffer,
    explicitPassword?: string
  ): Promise<{ needsPassword: boolean; wrongExplicitPassword?: boolean; text: string }> => {
    if (explicitPassword) {
      const parsed = await extractTextFromPdf(buffer, explicitPassword);
      if (parsed.needsPassword) {
        return { needsPassword: true, wrongExplicitPassword: true, text: '' };
      }
      knownPasswordsRef.current = [
        explicitPassword,
        ...knownPasswordsRef.current.filter((p) => p !== explicitPassword),
      ];
      return { needsPassword: false, text: parsed.text };
    }

    const initial = await extractTextFromPdf(buffer);
    if (!initial.needsPassword) {
      return { needsPassword: false, text: initial.text };
    }

    for (const pwd of knownPasswordsRef.current) {
      const attempt = await extractTextFromPdf(buffer, pwd);
      if (!attempt.needsPassword) {
        return { needsPassword: false, text: attempt.text };
      }
    }

    return { needsPassword: true, text: '' };
  };

  const processFileQueue = async (queue: QueuedSlipFile[], explicitPassword?: string) => {
    let remaining = [...queue];
    let passwordForHead = explicitPassword;

    while (remaining.length > 0) {
      const current = remaining[0];
      if (current.isPdf) {
        const extracted = await tryExtractPdfWithKnownPasswords(current.buffer, passwordForHead);
        if (extracted.needsPassword) {
          if (extracted.wrongExplicitPassword) {
            toast.error(t('pdfPasswordWrong'));
          }
          setPendingFileQueue(remaining);
          setIsPasswordRequired(true);
          return;
        }
        passwordForHead = undefined;
        setIsPasswordRequired(false);
        setPdfPassword('');

        try {
          const res =
            extracted.text && extracted.text.length > 50
              ? await parsePayrollSlip({ text: extracted.text })
              : await parsePayrollSlip({ pdf_base64: arrayBufferToBase64(current.buffer.slice(0)) });
          setPendingDrafts((prev) => [...prev, { draft: res.draft, sourceType: 'PDF' }]);
        } catch (err: any) {
          Sentry.captureException(err);
          toast.error(`${current.name}: ${err.message || 'Failed to parse payroll slip'}`);
        }
      } else {
        passwordForHead = undefined;
        try {
          const b64 = arrayBufferToBase64(current.buffer);
          const res = await parsePayrollSlip({ image_base64: b64, mime_type: current.mimeType });
          setPendingDrafts((prev) => [...prev, { draft: res.draft, sourceType: 'IMAGE' }]);
        } catch (err: any) {
          Sentry.captureException(err);
          toast.error(`${current.name}: ${err.message || 'Failed to parse payroll slip'}`);
        }
      }

      remaining = remaining.slice(1);
      setPendingFileQueue(remaining);
    }

    setIsPasswordRequired(false);
    setPdfPassword('');
    setPendingFileQueue([]);
  };

  const enqueueFiles = async (files: File[]) => {
    if (files.length === 0) return;

    setParsing(true);
    try {
      const queued: QueuedSlipFile[] = await Promise.all(
        files.map(async (file) => ({
          name: file.name,
          buffer: await file.arrayBuffer(),
          isPdf: file.type === 'application/pdf' || file.name.toLowerCase().endsWith('.pdf'),
          mimeType: file.type || 'image/png',
        }))
      );
      const combinedQueue = [...pendingFileQueue, ...queued];
      setPendingFileQueue(combinedQueue);
      await processFileQueue(combinedQueue);
    } catch (err: any) {
      Sentry.captureException(err);
      toast.error(err.message || 'Failed to parse payroll slip');
    } finally {
      setParsing(false);
      if (fileInputRef.current) fileInputRef.current.value = '';
    }
  };

  const handleFilesSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    await enqueueFiles(Array.from(e.target.files || []));
  };

  const handlePasswordUnlock = async (e: React.FormEvent) => {
    e.preventDefault();
    if (pendingFileQueue.length === 0 || !pdfPassword) return;
    setParsing(true);
    try {
      await processFileQueue(pendingFileQueue, pdfPassword);
    } catch (err: any) {
      toast.error(err.message || t('pdfPasswordWrong'));
    } finally {
      setParsing(false);
    }
  };

  const handleSkipLockedFile = async () => {
    if (pendingFileQueue.length === 0) return;
    const nextQueue = pendingFileQueue.slice(1);
    setPendingFileQueue(nextQueue);
    setPdfPassword('');
    if (nextQueue.length === 0) {
      setIsPasswordRequired(false);
      return;
    }
    setParsing(true);
    try {
      await processFileQueue(nextQueue);
    } finally {
      setParsing(false);
    }
  };

  const handleSaveDraft = async (draft: ParsedPayrollDraft, sourceType: string, idx?: number) => {
    const key = typeof idx === 'number' ? `pending-${idx}` : 'manual';
    setSavingDraftKey(key);
    try {
      if (typeof idx !== 'number' && manualDraftMeta?.id) {
        await updatePayrollRecord(manualDraftMeta.id, {
          ...draft,
          source_type: manualDraftMeta.sourceType || sourceType,
        });
      } else {
        await upsertPayrollRecord({
          ...draft,
          source_type: sourceType,
        });
      }
      toast.success(t('payrollSavedToast', { month: draft.pay_month }));
      if (typeof idx === 'number') {
        setPendingDrafts((prev) => prev.filter((_, i) => i !== idx));
      } else {
        setManualDraft(null);
        setManualDraftMeta(null);
      }
      await loadAll();
    } catch (err: any) {
      if (err?.status === 409) {
        toast.error(t('payrollMonthConflictErr', { month: draft.pay_month }));
      } else {
        toast.error(err.message || 'Failed to save payroll record');
      }
    } finally {
      setSavingDraftKey(null);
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
      await loadAll(true);
    } catch (err: any) {
      toast.error(err.message || 'Failed to save tax profile');
    } finally {
      setSavingProfile(false);
    }
  };

  const handleCopyPrevYear = async () => {
    if (!profileDraft) return;
    setCopyingPrevYear(true);
    try {
      const prevYear = taxYear - 1;
      const prevSummary = await getTaxSummary(prevYear);
      const prev = prevSummary.profile;
      const hasAnyPrevData =
        prev.spouse_allowance > 0 ||
        prev.child_allowance > 0 ||
        prev.parent_allowance > 0 ||
        prev.disabled_allowance > 0 ||
        prev.parent_health_insurance > 0 ||
        prev.life_insurance > 0 ||
        prev.health_insurance > 0 ||
        prev.pension_insurance > 0 ||
        prev.home_loan_interest > 0 ||
        prev.political_party_donation > 0 ||
        prev.nsf_contribution > 0 ||
        prev.pregnancy_childbirth > 0 ||
        prev.social_enterprise > 0 ||
        prev.donation_general > 0 ||
        prev.donation_education_2x > 0 ||
        prev.other_deduction > 0 ||
        prev.easy_e_receipt > 0 ||
        prev.domestic_travel_allowance > 0 ||
        prev.thai_esgx > 0 ||
        prev.home_construction > 0 ||
        prev.art_purchase > 0 ||
        prev.income_40_2 > 0 ||
        prev.tax_withheld_40_2 > 0;

      if (!hasAnyPrevData) {
        toast.info(t('pnd90CopyPrevYearEmpty', { year: prevYear }));
        return;
      }

      const rules = summary?.rules;
      setProfileDraft((curr) => {
        if (!curr) return curr;
        return {
          ...curr,
          income_40_2: prev.income_40_2,
          tax_withheld_40_2: prev.tax_withheld_40_2,
          personal_allowance: prev.personal_allowance,
          spouse_allowance: prev.spouse_allowance,
          child_allowance: prev.child_allowance,
          parent_allowance: prev.parent_allowance,
          disabled_allowance: prev.disabled_allowance,
          parent_health_insurance: prev.parent_health_insurance,
          life_insurance: prev.life_insurance,
          health_insurance: prev.health_insurance,
          pension_insurance: prev.pension_insurance,
          home_loan_interest: prev.home_loan_interest,
          political_party_donation: prev.political_party_donation,
          nsf_contribution: prev.nsf_contribution,
          pregnancy_childbirth: prev.pregnancy_childbirth,
          social_enterprise: prev.social_enterprise,
          donation_general: prev.donation_general,
          donation_education_2x: prev.donation_education_2x,
          other_deduction: prev.other_deduction,
          // กรองมาตรการชั่วคราวตาม TaxYearRules ของปีปัจจุบัน
          easy_e_receipt: rules && !rules.easy_e_receipt_enabled ? 0 : prev.easy_e_receipt,
          domestic_travel_allowance:
            rules && !rules.domestic_travel_enabled ? 0 : prev.domestic_travel_allowance,
          thai_esgx: rules && !rules.thai_esgx_enabled ? 0 : prev.thai_esgx,
          home_construction: rules && !rules.home_construction_enabled ? 0 : prev.home_construction,
          art_purchase: rules && !rules.art_purchase_enabled ? 0 : prev.art_purchase,
        };
      });
      toast.success(t('pnd90CopyPrevYearSuccess', { year: prevYear }));
    } catch (err: any) {
      toast.error(err.message || 'Failed to load previous year allowances');
    } finally {
      setCopyingPrevYear(false);
    }
  };

  // Allowance Utilization & Maxed Checklist (Live from profileDraft + portfolio + rules)
  const allowanceChecklist = useMemo(() => {
    if (!summary || !profileDraft) return [];
    const rules = summary.rules;
    const totalIncome =
      summary.payroll_totals.total_income_40_1 + Math.max(0, profileDraft.income_40_2);
    const pensionMax = Math.min(totalIncome * 0.15, 200_000, summary.quotas.retirement_bucket_remaining + profileDraft.pension_insurance);

    const items: Array<{ key: string; label: string; used: number; max: number }> = [
      {
        key: 'rmf',
        label: 'RMF (10)',
        used: summary.quotas.rmf_used,
        max: summary.quotas.rmf_max_quota,
      },
      {
        key: 'thaiesg',
        label: 'Thai ESG (18)',
        used: summary.quotas.thai_esg_used,
        max: summary.quotas.thai_esg_max_quota,
      },
      {
        key: 'life_health',
        label: `${t('payrollLifeInsurance')} + ${t('payrollHealthInsurance')} (7.1+7.2)`,
        used: Math.min(
          profileDraft.life_insurance + Math.min(profileDraft.health_insurance, 25_000),
          100_000
        ),
        max: 100_000,
      },
      {
        key: 'pension',
        label: `${t('payrollPensionInsurance')} (7.3)`,
        used: profileDraft.pension_insurance,
        max: Math.max(0, Math.round(pensionMax)),
      },
      {
        key: 'home_interest',
        label: `${t('payrollHomeLoanInterest')} (11)`,
        used: profileDraft.home_loan_interest,
        max: 100_000,
      },
      {
        key: 'parent_health',
        label: `${t('payrollParentHealthInsurance')} (6)`,
        used: profileDraft.parent_health_insurance,
        max: 15_000,
      },
      {
        key: 'political',
        label: `${t('payrollPoliticalParty')} (15)`,
        used: profileDraft.political_party_donation,
        max: 10_000,
      },
    ];

    if (rules?.easy_e_receipt_enabled) {
      items.push({
        key: 'easy_e_receipt',
        label: `${t('payrollEasyEReceipt')} (17)`,
        used: profileDraft.easy_e_receipt,
        max: rules.easy_e_receipt_max,
      });
    }
    if (rules?.art_purchase_enabled) {
      items.push({
        key: 'art_purchase',
        label: t('payrollArtPurchase'),
        used: profileDraft.art_purchase,
        max: rules.art_purchase_max,
      });
    }
    return items;
  }, [summary, profileDraft, t]);

  // Live What-If Optimizer Calculation
  const whatIf = useMemo(() => {
    if (!summary) return null;
    const clampedRmf = Math.min(Math.max(0, extraRmf), summary.quotas.rmf_remaining);
    const clampedEsg = Math.min(Math.max(0, extraThaiEsg), summary.quotas.thai_esg_remaining);

    let checklistExtraTotal = 0;
    for (const item of allowanceChecklist) {
      if (item.key === 'rmf' || item.key === 'thaiesg') continue;
      const rawExtra = Math.max(0, extraByItem[item.key] ?? 0);
      if (rawExtra <= 0) continue;
      let effectiveRemaining = Math.max(0, item.max - item.used);
      if (item.key === 'pension') {
        effectiveRemaining = Math.min(
          effectiveRemaining,
          Math.max(0, summary.quotas.retirement_bucket_remaining - clampedRmf)
        );
      }
      checklistExtraTotal += Math.min(rawExtra, effectiveRemaining);
    }

    const extraOther = Math.max(0, extraOtherDeduction);
    const extraTotal = clampedRmf + clampedEsg + checklistExtraTotal + extraOther;

    const newNetTaxable = Math.max(0, summary.with_portfolio.net_taxable_income - extraTotal);
    const { tax, marginalRate } = computeProgressiveThaiTax(newNetTaxable);
    const finalTaxPayable = Math.max(tax, summary.with_portfolio.min_tax_40_2);
    const taxSavedVsBaseline = Math.max(0, summary.income_tax_baseline.tax_payable - finalTaxPayable);
    const netDueOrRefund = finalTaxPayable - summary.with_portfolio.total_tax_withheld;

    return {
      clampedRmf,
      clampedEsg,
      checklistExtraTotal,
      extraOther,
      extraTotal,
      newNetTaxable,
      marginalRate,
      finalTaxPayable,
      taxSavedVsBaseline,
      netDueOrRefund,
    };
  }, [summary, allowanceChecklist, extraRmf, extraThaiEsg, extraByItem, extraOtherDeduction]);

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
              {taxYearOptions.map((y) => (
                <option key={y} value={y}>
                  {y} ({y + 543})
                </option>
              ))}
            </select>
          </label>

          <label className="inline-flex items-center gap-2 px-3 py-1.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 text-xs font-semibold text-slate-700 dark:text-slate-200 cursor-pointer">
            <input
              type="checkbox"
              checked={forecastEnabled}
              onChange={(e) => setForecastEnabled(e.target.checked)}
            />
            <span>{t('payrollProjectRemainingLabel')}</span>
          </label>

          <button
            type="button"
            onClick={() => {
              setManualDraft(emptyDraft(taxYear));
              setManualDraftMeta({ sourceType: 'MANUAL' });
              window.setTimeout(() => {
                manualEditorRef.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
              }, 0);
            }}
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
          role="button"
          tabIndex={0}
          aria-label={t('payrollUploadTitle')}
          onClick={() => fileInputRef.current?.click()}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              fileInputRef.current?.click();
            }
          }}
          onDragOver={(e) => {
            e.preventDefault();
            if (!isDragging) setIsDragging(true);
          }}
          onDragLeave={(e) => {
            e.preventDefault();
            setIsDragging(false);
          }}
          onDrop={async (e) => {
            e.preventDefault();
            setIsDragging(false);
            const dropped = Array.from(e.dataTransfer.files || []);
            await enqueueFiles(dropped);
          }}
          className={`border-2 border-dashed rounded-2xl p-6 flex flex-col items-center justify-center text-center cursor-pointer transition ${
            isDragging
              ? 'border-indigo-500 bg-indigo-100/70 dark:bg-indigo-950/60 scale-[1.01]'
              : 'border-indigo-300 hover:border-indigo-500 dark:border-indigo-800/70 bg-indigo-50/40 hover:bg-indigo-50/70 dark:bg-slate-950/40'
          }`}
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
            {parsing
              ? t('payrollParsingStatus')
              : isDragging
                ? t('payrollDragActiveHint')
                : t('payrollUploadTitle')}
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
            fileName={pendingFileQueue[0]?.name}
            remainingCount={Math.max(0, pendingFileQueue.length - 1)}
            onSkip={handleSkipLockedFile}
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
                aria-label={t('payrollCloseBoxAria')}
                onClick={() => setPendingDrafts((prev) => prev.filter((_, i) => i !== idx))}
                className="text-slate-400 hover:text-slate-700 dark:hover:text-slate-200 cursor-pointer p-1 rounded-lg"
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
                disabled={savingDraftKey === `pending-${idx}`}
                onClick={() => handleSaveDraft(draft, sourceType, idx)}
                className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer"
              >
                {savingDraftKey === `pending-${idx}` ? (
                  <RefreshCw className="w-4 h-4 animate-spin" />
                ) : (
                  <Check className="w-4 h-4" />
                )}
                <span>{t('payrollReviewSaveBtn')}</span>
              </button>
            </div>
          </div>
        ))}

        {/* Manual / Edit Modal Inline */}
        {manualDraft && (
          <div
            ref={manualEditorRef}
            className="rounded-xl border border-indigo-300 dark:border-indigo-800 bg-indigo-50/40 dark:bg-indigo-950/20 p-4 space-y-3"
          >
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold text-indigo-800 dark:text-indigo-300">
                {manualDraftMeta?.id
                  ? t('payrollEditFormTitle', { month: manualDraft.pay_month })
                  : t('payrollAddFormTitle')}
              </span>
              <button
                type="button"
                aria-label={t('payrollCloseBoxAria')}
                onClick={() => {
                  setManualDraft(null);
                  setManualDraftMeta(null);
                }}
                className="text-slate-400 hover:text-slate-700 dark:hover:text-slate-200 cursor-pointer p-1 rounded-lg"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <DraftEditorFields draft={manualDraft} onChange={setManualDraft} />
            <div className="flex justify-end">
              <button
                type="button"
                disabled={savingDraftKey === 'manual'}
                onClick={() =>
                  handleSaveDraft(manualDraft, manualDraftMeta?.sourceType || 'MANUAL')
                }
                className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer"
              >
                {savingDraftKey === 'manual' ? (
                  <RefreshCw className="w-4 h-4 animate-spin" />
                ) : (
                  <Check className="w-4 h-4" />
                )}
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
                    <th className="p-2.5 text-left sticky left-0 z-10 bg-slate-50 dark:bg-slate-950">{t('payrollMonthCol')}</th>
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
                      <td className="p-2.5 font-mono font-bold text-slate-900 dark:text-white sticky left-0 bg-white dark:bg-slate-900">{r.pay_month}</td>
                      <td className="p-2.5 text-slate-600 dark:text-slate-300">{r.employer_name || '—'}</td>
                      <td className="p-2.5 text-right font-mono text-slate-800 dark:text-slate-200">{fmtMoney(r.gross_salary)}</td>
                      <td className="p-2.5 text-right font-mono text-slate-800 dark:text-slate-200">{fmtMoney(r.bonus)}</td>
                      <td className="p-2.5 text-right font-mono text-slate-800 dark:text-slate-200">{fmtMoney(r.other_income)}</td>
                      <td className="p-2.5 text-right font-mono text-indigo-600 dark:text-indigo-400">{fmtMoney(r.pvd_employee)}</td>
                      <td className="p-2.5 text-right font-mono text-slate-800 dark:text-slate-200">{fmtMoney(r.social_security)}</td>
                      <td className="p-2.5 text-right font-mono text-amber-600 dark:text-amber-400">{fmtMoney(r.tax_withheld)}</td>
                      <td className="p-2.5 text-right font-mono font-bold text-emerald-600 dark:text-emerald-400">{fmtMoney(r.net_pay)}</td>
                      <td className="p-2.5 text-center">
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={async () => {
                              if (manualDraft && manualDraftMeta?.id !== r.id) {
                                const ok = await confirm({
                                  message: t('payrollOverwriteDraftConfirm', { month: r.pay_month }),
                                  variant: 'primary',
                                });
                                if (!ok) return;
                              }
                              setManualDraftMeta({
                                id: r.id,
                                sourceType: r.source_type || 'MANUAL',
                              });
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
                              });
                              window.setTimeout(() => {
                                manualEditorRef.current?.scrollIntoView({
                                  behavior: 'smooth',
                                  block: 'center',
                                });
                              }, 0);
                            }}
                            className="p-1.5 text-slate-400 hover:text-indigo-500 cursor-pointer"
                            aria-label={t('payrollEditRowAria', { month: r.pay_month })}
                          >
                            <Edit3 className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => setConfirmDeleteRecord(r)}
                            className="p-1.5 text-slate-400 hover:text-rose-500 cursor-pointer"
                            aria-label={t('payrollDeleteRowAria', { month: r.pay_month })}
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
                onClick={() =>
                  pnd90FormRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' })
                }
                className="px-3 py-1.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 hover:bg-slate-100 dark:hover:bg-slate-700 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
              >
                <SlidersHorizontal className="w-3.5 h-3.5" />
                <span>{t('payrollEditAllowancesInForm')}</span>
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

            {/* Current Allowance Utilization Checklist (Maxed vs Remaining) */}
            {allowanceChecklist.length > 0 && (
              <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/50 p-3.5 space-y-2">
                <div className="text-xs font-bold text-slate-800 dark:text-slate-200">
                  {t('payrollQuotaChecklistTitle')}
                </div>
                <div className="space-y-1.5 max-h-48 overflow-y-auto pr-1">
                  {allowanceChecklist.map((item) => {
                    const remaining = Math.max(0, item.max - item.used);
                    const isMaxed = item.max > 0 && remaining <= 0.01;
                    const pct = item.max > 0 ? Math.min(100, Math.round((item.used / item.max) * 100)) : 0;
                    return (
                      <div key={item.key} className="text-[11px] space-y-0.5">
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-slate-700 dark:text-slate-300 truncate">{item.label}</span>
                          <div className="flex items-center gap-1.5 shrink-0 font-mono">
                            <span className="text-slate-500">
                              {fmtMoney(item.used)} / {fmtMoney(item.max)}
                            </span>
                            {isMaxed ? (
                              <span className="px-1.5 py-0.5 rounded bg-emerald-100 dark:bg-emerald-950 text-emerald-700 dark:text-emerald-300 text-[9px] font-bold">
                                {t('payrollQuotaMaxed')}
                              </span>
                            ) : (
                              <span className="px-1.5 py-0.5 rounded bg-amber-100 dark:bg-amber-950/60 text-amber-700 dark:text-amber-300 text-[9px] font-bold">
                                {t('payrollQuotaRemainingLabel', { amt: fmtMoney(remaining) })}
                              </span>
                            )}
                          </div>
                        </div>
                        <div className="w-full h-1.5 rounded-full bg-slate-200 dark:bg-slate-800 overflow-hidden">
                          <div
                            className={`h-full rounded-full ${isMaxed ? 'bg-emerald-500' : 'bg-indigo-500'}`}
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {/* Interactive What-If Inputs */}
            <div className="space-y-3 p-4 rounded-xl border border-emerald-200 dark:border-emerald-800/50 bg-emerald-50/40 dark:bg-emerald-950/15">
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3 text-xs">
                <div className="block">
                  <div className="flex items-center justify-between gap-1 mb-1">
                    <span className="font-semibold text-slate-700 dark:text-slate-300 truncate">
                      {t('payrollWhatIfRmf')}
                    </span>
                    {summary.quotas.rmf_remaining > 0.01 && (
                      <button
                        type="button"
                        onClick={() => setExtraRmf(Math.round(summary.quotas.rmf_remaining * 100) / 100)}
                        className="text-[10px] font-bold text-emerald-700 dark:text-emerald-400 hover:underline shrink-0 cursor-pointer"
                      >
                        {t('payrollWhatIfMaxBtn')}
                      </button>
                    )}
                  </div>
                  <CommaNumberInput
                    value={extraRmf}
                    min={0}
                    max={summary.quotas.rmf_remaining}
                    onChange={setExtraRmf}
                    ariaLabel={t('payrollWhatIfRmf')}
                    className="w-full px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                  />
                </div>

                <div className="block">
                  <div className="flex items-center justify-between gap-1 mb-1">
                    <span className="font-semibold text-slate-700 dark:text-slate-300 truncate">
                      {t('payrollWhatIfThaiEsg')}
                    </span>
                    {summary.quotas.thai_esg_remaining > 0.01 && (
                      <button
                        type="button"
                        onClick={() =>
                          setExtraThaiEsg(Math.round(summary.quotas.thai_esg_remaining * 100) / 100)
                        }
                        className="text-[10px] font-bold text-emerald-700 dark:text-emerald-400 hover:underline shrink-0 cursor-pointer"
                      >
                        {t('payrollWhatIfMaxBtn')}
                      </button>
                    )}
                  </div>
                  <CommaNumberInput
                    value={extraThaiEsg}
                    min={0}
                    max={summary.quotas.thai_esg_remaining}
                    onChange={setExtraThaiEsg}
                    ariaLabel={t('payrollWhatIfThaiEsg')}
                    className="w-full px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                  />
                </div>

                {allowanceChecklist
                  .filter((item) => item.key !== 'rmf' && item.key !== 'thaiesg' && item.max - item.used > 0.01)
                  .map((item) => {
                    const remaining =
                      item.key === 'pension'
                        ? Math.max(
                            0,
                            Math.min(
                              item.max - item.used,
                              summary.quotas.retirement_bucket_remaining -
                                Math.min(Math.max(0, extraRmf), summary.quotas.rmf_remaining)
                            )
                          )
                        : Math.max(0, item.max - item.used);
                    const roundedRem = Math.round(remaining * 100) / 100;
                    return (
                      <div key={item.key} className="block">
                        <div className="flex items-center justify-between gap-1 mb-1">
                          <span
                            className="font-semibold text-slate-700 dark:text-slate-300 truncate"
                            title={item.label}
                          >
                            {item.label}
                          </span>
                          {roundedRem > 0 && (
                            <button
                              type="button"
                              onClick={() =>
                                setExtraByItem((prev) => ({ ...prev, [item.key]: roundedRem }))
                              }
                              className="text-[10px] font-bold text-emerald-700 dark:text-emerald-400 hover:underline shrink-0 cursor-pointer"
                            >
                              {t('payrollWhatIfMaxBtn')}
                            </button>
                          )}
                        </div>
                        <CommaNumberInput
                          value={extraByItem[item.key] ?? 0}
                          min={0}
                          max={roundedRem}
                          onChange={(val) =>
                            setExtraByItem((prev) => ({ ...prev, [item.key]: val }))
                          }
                          ariaLabel={item.label}
                          className="w-full px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                        />
                      </div>
                    );
                  })}

                <label className="block">
                  <span className="font-semibold text-slate-700 dark:text-slate-300 block mb-1 truncate">
                    {t('payrollWhatIfOther')}
                  </span>
                  <CommaNumberInput
                    value={extraOtherDeduction}
                    min={0}
                    onChange={setExtraOtherDeduction}
                    ariaLabel={t('payrollWhatIfOther')}
                    className="w-full px-3 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 font-mono text-xs text-right"
                  />
                </label>
              </div>

              {(extraRmf > 0 ||
                extraThaiEsg > 0 ||
                extraOtherDeduction > 0 ||
                Object.values(extraByItem).some((v) => v > 0)) && (
                <div className="flex justify-end">
                  <button
                    type="button"
                    onClick={() => {
                      setExtraRmf(0);
                      setExtraThaiEsg(0);
                      setExtraByItem({});
                      setExtraOtherDeduction(0);
                    }}
                    className="text-[11px] font-semibold text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200 underline cursor-pointer"
                  >
                    {t('payrollWhatIfReset')}
                  </button>
                </div>
              )}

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

      {/* Official P.N.D.90/91 Complete Worksheet */}
      {summary && profileDraft && (
        <div ref={pnd90FormRef}>
          <Pnd90FormSection
            summary={summary}
            profileDraft={profileDraft}
            onProfileChange={setProfileDraft}
            onSaveProfile={() => handleSaveProfile()}
            savingProfile={savingProfile}
            onCopyPrevYear={handleCopyPrevYear}
            copyingPrevYear={copyingPrevYear}
            fmtMoney={fmtMoney}
          />
        </div>
      )}

      {/* Confirm Delete Modal (Slice 38.2) */}
      {confirmDeleteRecord && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
          role="dialog"
          aria-modal="true"
        >
          <div className="w-full max-w-md rounded-2xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 p-5 shadow-xl space-y-4">
            <h3 className="text-base font-bold text-slate-900 dark:text-white">
              {t('payrollDeleteConfirmTitle')}
            </h3>
            <p className="text-xs text-slate-600 dark:text-slate-300 leading-relaxed">
              {t('payrollDeleteConfirmDesc', { month: confirmDeleteRecord.pay_month })}
            </p>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setConfirmDeleteRecord(null)}
                className="px-4 py-2 rounded-xl border border-slate-200 dark:border-slate-700 text-xs font-semibold text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 cursor-pointer"
              >
                {t('btnCancel')}
              </button>
              <button
                type="button"
                onClick={async () => {
                  const target = confirmDeleteRecord;
                  setConfirmDeleteRecord(null);
                  await handleDeleteRecord(target.id);
                }}
                className="px-4 py-2 rounded-xl bg-rose-600 hover:bg-rose-500 text-white text-xs font-bold cursor-pointer"
              >
                {t('actionDelete')}
              </button>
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
          type="month"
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
