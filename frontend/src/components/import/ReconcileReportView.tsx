import React, { useMemo, useState } from 'react';
import {
  CheckCircle2,
  AlertTriangle,
  Scale,
  Ban,
  Coins,
  Upload,
  DatabaseZap,
} from 'lucide-react';
import type { ReconcileStatementResponse, ReconciledRow } from '../../lib/api';
import { useI18n } from '../../lib/i18n';

interface ReconcileReportViewProps {
  report: ReconcileStatementResponse;
  fileNames: string[];
  loading: boolean;
  onReupload: () => void;
  onImportDirect: (rows: ReconciledRow[]) => void;
  onStageMissing: (rows: ReconciledRow[]) => void;
}

export const ReconcileReportView: React.FC<ReconcileReportViewProps> = ({
  report,
  fileNames,
  loading,
  onReupload,
  onImportDirect,
  onStageMissing,
}) => {
  const { t } = useI18n();
  const [filterMode, setFilterMode] = useState<'missing' | 'all'>(
    report.summary.missing_count > 0 ? 'missing' : 'all'
  );

  const missingRows = useMemo(
    () => report.rows.filter((r) => r.status === 'MISSING'),
    [report.rows]
  );

  // เก็บ index ของแถวที่ถูกเลือกสำหรับนำเข้า (ค่าเริ่มต้นเลือก Missing ทั้งหมด)
  const [selectedKeys, setSelectedKeys] = useState<Set<number>>(() => {
    const set = new Set<number>();
    report.rows.forEach((r, idx) => {
      if (r.status === 'MISSING') set.add(idx);
    });
    return set;
  });

  const visibleEntries = useMemo(() => {
    return report.rows
      .map((row, idx) => ({ row, idx }))
      .filter(({ row }) => (filterMode === 'missing' ? row.status === 'MISSING' : true));
  }, [report.rows, filterMode]);

  const selectedMissingRows = useMemo(
    () => report.rows.filter((r, idx) => r.status === 'MISSING' && selectedKeys.has(idx)),
    [report.rows, selectedKeys]
  );

  const toggleRow = (idx: number) => {
    setSelectedKeys((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  };

  const toggleAllMissing = () => {
    if (selectedMissingRows.length === missingRows.length) {
      setSelectedKeys(new Set());
    } else {
      const all = new Set<number>();
      report.rows.forEach((r, idx) => {
        if (r.status === 'MISSING') all.add(idx);
      });
      setSelectedKeys(all);
    }
  };

  return (
    <div className="flex-1 flex flex-col min-h-0 space-y-3">
      {/* Header & Source Files */}
      <div className="flex flex-wrap items-center justify-between gap-2 bg-slate-50 dark:bg-slate-950/60 border border-slate-200 dark:border-slate-800 rounded-xl px-3.5 py-2.5">
        <div className="text-xs text-slate-600 dark:text-slate-300 truncate max-w-2xl">
          <span className="font-semibold text-slate-900 dark:text-white">{t('dataSource')}: </span>
          {fileNames.join(', ')}
        </div>
        <button
          type="button"
          onClick={onReupload}
          className="text-xs font-semibold text-indigo-600 dark:text-indigo-400 hover:underline flex items-center gap-1 cursor-pointer"
        >
          <Upload className="w-3.5 h-3.5" />
          <span>{t('reupload')}</span>
        </button>
      </div>

      {/* Summary Cards */}
      <div className="grid grid-cols-2 sm:grid-cols-5 gap-2.5">
        <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950/60 p-3">
          <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('reconcileTotalLabel')}</div>
          <div className="text-lg font-bold text-slate-900 dark:text-white font-mono">
            {report.summary.total_in_statement}
          </div>
        </div>
        <div className="rounded-xl border border-emerald-200 dark:border-emerald-800/50 bg-emerald-50/70 dark:bg-emerald-950/20 p-3">
          <div className="text-[11px] text-emerald-700 dark:text-emerald-400 flex items-center gap-1">
            <CheckCircle2 className="w-3.5 h-3.5" />
            <span>{t('reconcileMatchedLabel')}</span>
          </div>
          <div className="text-lg font-bold text-emerald-700 dark:text-emerald-300 font-mono">
            {report.summary.matched_count}
          </div>
        </div>
        <div className="rounded-xl border border-amber-200 dark:border-amber-800/50 bg-amber-50/70 dark:bg-amber-950/20 p-3">
          <div className="text-[11px] text-amber-700 dark:text-amber-400 flex items-center gap-1">
            <AlertTriangle className="w-3.5 h-3.5" />
            <span>{t('reconcileMissingLabel')}</span>
          </div>
          <div className="text-lg font-bold text-amber-700 dark:text-amber-300 font-mono">
            {report.summary.missing_count}
          </div>
        </div>
        <div className="rounded-xl border border-sky-200 dark:border-sky-800/50 bg-sky-50/70 dark:bg-sky-950/20 p-3">
          <div className="text-[11px] text-sky-700 dark:text-sky-400 flex items-center gap-1">
            <Coins className="w-3.5 h-3.5" />
            <span>{t('reconcileDividendLabel')}</span>
          </div>
          <div className="text-lg font-bold text-sky-700 dark:text-sky-300 font-mono">
            {report.summary.dividend_count}
          </div>
        </div>
        <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50 dark:bg-slate-900/40 p-3">
          <div className="text-[11px] text-slate-500 dark:text-slate-400 flex items-center gap-1">
            <Ban className="w-3.5 h-3.5" />
            <span>{t('reconcileCancelledLabel')}</span>
          </div>
          <div className="text-lg font-bold text-slate-600 dark:text-slate-300 font-mono">
            {report.summary.cancelled_skipped_count}
          </div>
        </div>
      </div>

      {/* Ending Unit Balance Check (if available e.g. KBank) */}
      {report.ending_balances.length > 0 && (
        <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/60 dark:bg-slate-950/40 p-3">
          <div className="text-xs font-bold text-slate-800 dark:text-slate-200 flex items-center gap-1.5 mb-2">
            <Scale className="w-4 h-4 text-indigo-500" />
            <span>{t('reconcileBalanceTitle')}</span>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead>
                <tr className="text-left text-slate-500 dark:text-slate-400 border-b border-slate-200 dark:border-slate-800">
                  <th className="py-1.5 pr-3">{t('fundCodeName')}</th>
                  <th className="py-1.5 pr-3">{t('effectiveDate')}</th>
                  <th className="py-1.5 pr-3 text-right">{t('reconcileStmtUnits')}</th>
                  <th className="py-1.5 pr-3 text-right">{t('reconcileSysUnits')}</th>
                  <th className="py-1.5 text-right">{t('reconcileDiffUnits')}</th>
                </tr>
              </thead>
              <tbody>
                {report.ending_balances.map((b, i) => (
                  <tr key={`${b.fund_abbr}-${i}`} className="border-b border-slate-100 dark:border-slate-800/60 last:border-0">
                    <td className="py-1.5 pr-3 font-semibold text-slate-900 dark:text-white">{b.fund_abbr}</td>
                    <td className="py-1.5 pr-3 font-mono text-slate-600 dark:text-slate-300">{b.as_of_date}</td>
                    <td className="py-1.5 pr-3 text-right font-mono">{b.statement_units.toLocaleString(undefined, { minimumFractionDigits: 4, maximumFractionDigits: 4 })}</td>
                    <td className="py-1.5 pr-3 text-right font-mono">{b.system_units.toLocaleString(undefined, { minimumFractionDigits: 4, maximumFractionDigits: 4 })}</td>
                    <td className={`py-1.5 text-right font-mono font-bold ${b.is_matched ? 'text-emerald-600 dark:text-emerald-400' : 'text-amber-600 dark:text-amber-400'}`}>
                      {b.diff_units > 0 ? `+${b.diff_units.toFixed(4)}` : b.diff_units.toFixed(4)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Filter Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setFilterMode('missing')}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer ${
              filterMode === 'missing'
                ? 'bg-amber-500/20 text-amber-700 dark:text-amber-300 border border-amber-500/40'
                : 'bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-400'
            }`}
          >
            {t('reconcileFilterMissing', { n: report.summary.missing_count })}
          </button>
          <button
            type="button"
            onClick={() => setFilterMode('all')}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer ${
              filterMode === 'all'
                ? 'bg-indigo-500/20 text-indigo-700 dark:text-indigo-300 border border-indigo-500/40'
                : 'bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-400'
            }`}
          >
            {t('reconcileFilterAll', { n: report.rows.length })}
          </button>
        </div>

        {report.summary.missing_count === 0 && (
          <div className="text-xs font-semibold text-emerald-600 dark:text-emerald-400 flex items-center gap-1.5">
            <CheckCircle2 className="w-4 h-4" />
            <span>{t('reconcileAllMatched')}</span>
          </div>
        )}
      </div>

      {/* Rows Table */}
      <div className="flex-1 overflow-auto rounded-xl border border-slate-200 dark:border-slate-800 bg-white dark:bg-slate-950/60">
        <table className="w-full text-xs">
          <thead className="sticky top-0 bg-slate-100 dark:bg-slate-900 text-slate-600 dark:text-slate-300 border-b border-slate-200 dark:border-slate-800 z-10">
            <tr>
              <th className="p-2.5 w-8 text-center">
                {missingRows.length > 0 && (
                  <input
                    type="checkbox"
                    checked={selectedMissingRows.length === missingRows.length && missingRows.length > 0}
                    onChange={toggleAllMissing}
                    aria-label="Select all missing"
                  />
                )}
              </th>
              <th className="p-2.5 text-left">{t('effectiveDate')}</th>
              <th className="p-2.5 text-left">Platform</th>
              <th className="p-2.5 text-left">{t('fundCodeName')}</th>
              <th className="p-2.5 text-left">{t('transType')}</th>
              <th className="p-2.5 text-right">Units</th>
              <th className="p-2.5 text-right">NAV</th>
              <th className="p-2.5 text-right">{t('amountThb')}</th>
              <th className="p-2.5 text-left">Status</th>
            </tr>
          </thead>
          <tbody>
            {visibleEntries.map(({ row, idx }) => {
              const isMissing = row.status === 'MISSING';
              return (
                <tr
                  key={`${row.trans_date}-${row.fund_abbr}-${idx}`}
                  className={`border-b border-slate-100 dark:border-slate-800/60 last:border-0 ${
                    isMissing ? 'bg-amber-50/40 dark:bg-amber-950/10' : ''
                  }`}
                >
                  <td className="p-2.5 text-center">
                    {isMissing ? (
                      <input
                        type="checkbox"
                        checked={selectedKeys.has(idx)}
                        onChange={() => toggleRow(idx)}
                        aria-label={`Select row ${idx}`}
                      />
                    ) : null}
                  </td>
                  <td className="p-2.5 font-mono whitespace-nowrap">{row.trans_date}</td>
                  <td className="p-2.5 font-semibold">{row.platform}</td>
                  <td className="p-2.5 font-semibold">
                    {row.resolved_fund_abbr || row.fund_abbr}
                    {row.resolved_fund_abbr && row.resolved_fund_abbr !== row.fund_abbr && (
                      <span className="ml-1 text-[10px] text-slate-400">({row.fund_abbr})</span>
                    )}
                  </td>
                  <td className="p-2.5 font-mono">{row.trans_type}</td>
                  <td className="p-2.5 text-right font-mono">{row.units.toFixed(4)}</td>
                  <td className="p-2.5 text-right font-mono">{row.unit_price.toFixed(4)}</td>
                  <td className="p-2.5 text-right font-mono">{row.total_amount.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}</td>
                  <td className="p-2.5">
                    {row.status === 'MATCHED' && (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-bold bg-emerald-500/15 text-emerald-700 dark:text-emerald-300">
                        MATCHED
                      </span>
                    )}
                    {row.status === 'MISSING' && (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-bold bg-amber-500/20 text-amber-700 dark:text-amber-300">
                        MISSING
                      </span>
                    )}
                    {row.status === 'DIVIDEND' && (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-bold bg-sky-500/15 text-sky-700 dark:text-sky-300">
                        DIVIDEND
                      </span>
                    )}
                    {row.status === 'CANCELLED' && (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-bold bg-slate-500/15 text-slate-500">
                        CANCELLED
                      </span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {/* Bottom Actions */}
      {missingRows.length > 0 && (
        <div className="flex flex-wrap items-center justify-end gap-2.5 pt-2 border-t border-slate-200 dark:border-slate-800">
          <button
            type="button"
            disabled={loading || selectedMissingRows.length === 0}
            onClick={() => onStageMissing(selectedMissingRows)}
            className="px-4 py-2 rounded-xl border border-slate-300 dark:border-slate-700 text-xs font-semibold text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 disabled:opacity-50 transition cursor-pointer"
          >
            {t('reconcileStageMissing', { n: selectedMissingRows.length })}
          </button>
          <button
            type="button"
            disabled={loading || selectedMissingRows.length === 0}
            onClick={() => onImportDirect(selectedMissingRows)}
            className="flex items-center gap-2 px-5 py-2.5 bg-gradient-to-r from-emerald-600 to-teal-600 hover:from-emerald-500 hover:to-teal-500 disabled:opacity-50 text-white rounded-xl text-xs font-bold transition shadow-sm cursor-pointer"
          >
            <DatabaseZap className="w-4 h-4" />
            <span>{t('reconcileImportDirect', { n: selectedMissingRows.length })}</span>
          </button>
        </div>
      )}
    </div>
  );
};
