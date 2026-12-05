import React, { useState, useEffect, useCallback } from 'react';
import {
  Compass,
  Search,
  RefreshCw,
  Database,
  AlertTriangle,
  ArrowUp,
  ArrowDown,
  ArrowUpDown,
  ExternalLink,
  Plus,
  Eye,
  X,
  ArrowLeft,
  ChevronLeft,
  ChevronRight,
  Info,
  Calendar,
} from 'lucide-react';
import {
  getMarketFunds,
  triggerMarketSync,
  startMarketBackfill,
  getMarketBackfillStatus,
  getMarketSyncCoverage,
  type MarketFundItem,
  type MarketFundsFacets,
  type ConcentrationAlert,
  type MarketBackfillStatus,
  type MarketSyncCoverageReport,
} from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useToast } from '../lib/toast';
import { FundDetailModal } from './FundDetailModal';

interface Props {
  onBack?: () => void;
  onBuyFund: (fund: MarketFundItem) => void;
}

const TAX_PILLS: Array<'ALL' | 'SSF' | 'RMF' | 'THAIESG'> = ['ALL', 'SSF', 'RMF', 'THAIESG'];

const formatPct = (val?: number | null): string => {
  if (val == null || Number.isNaN(val)) return '-';
  const sign = val > 0 ? '+' : '';
  return `${sign}${val.toFixed(2)}%`;
};

const getPctClass = (val?: number | null): string => {
  if (val == null || Number.isNaN(val)) return 'text-slate-400';
  if (val > 0) return 'text-emerald-600 dark:text-emerald-400 font-semibold';
  if (val < 0) return 'text-rose-600 dark:text-rose-400 font-semibold';
  return 'text-slate-600 dark:text-slate-300';
};

const formatAum = (val?: number | null): string => {
  if (val == null || Number.isNaN(val)) return '-';
  if (Math.abs(val) >= 1_000_000_000) {
    return `${(val / 1_000_000_000).toFixed(2)}B`;
  }
  if (Math.abs(val) >= 1_000_000) {
    return `${(val / 1_000_000).toFixed(1)}M`;
  }
  return val.toLocaleString(undefined, { maximumFractionDigits: 0 });
};

const getRiskBadgeClass = (risk?: number | string | null): string => {
  const n = Number(risk);
  if (Number.isNaN(n)) return 'bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-400';
  if (n <= 3) return 'bg-emerald-50 text-emerald-700 border-emerald-200 dark:bg-emerald-950/60 dark:text-emerald-300 dark:border-emerald-800';
  if (n <= 5) return 'bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950/60 dark:text-amber-300 dark:border-amber-800';
  return 'bg-rose-50 text-rose-700 border-rose-200 dark:bg-rose-950/60 dark:text-rose-300 dark:border-rose-800';
};

export const FundExplorerPage: React.FC<Props> = ({ onBack, onBuyFund }) => {
  const { locale, t } = useI18n();
  const toast = useToast();

  // Table & Facets State
  const [items, setItems] = useState<MarketFundItem[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState<number>(50);
  const [facets, setFacets] = useState<MarketFundsFacets>({
    categories: [],
    themes: [],
    regions: [],
    amcs: [],
  });
  const [concentrationAlerts, setConcentrationAlerts] = useState<ConcentrationAlert[]>([]);
  const [lastMarketSync, setLastMarketSync] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  // Filters & Search
  const [searchInput, setSearchInput] = useState('');
  const [debouncedQ, setDebouncedQ] = useState('');
  const [taxType, setTaxType] = useState<'ALL' | 'SSF' | 'RMF' | 'THAIESG'>('ALL');
  const [heldOnly, setHeldOnly] = useState(false);
  const [dividendOnly, setDividendOnly] = useState(false);
  const [category, setCategory] = useState('');
  const [region, setRegion] = useState('');
  const [theme, setTheme] = useState('');
  const [amc, setAmc] = useState('');
  const [fxHedge, setFxHedge] = useState('');

  // Sorting
  const [sortBy, setSortBy] = useState<string>('return_1y');
  const [sortDir, setSortDir] = useState<'asc' | 'desc'>('desc');

  // Sync & Backfill
  const [syncingMarket, setSyncingMarket] = useState(false);
  const [backfillRange, setBackfillRange] = useState<'1Y' | '3Y' | 'ALL'>('1Y');
  const [backfillStatus, setBackfillStatus] = useState<MarketBackfillStatus | null>(null);
  const [startingBackfill, setStartingBackfill] = useState(false);

  // Sync Coverage Report Modal
  const [coverageOpen, setCoverageOpen] = useState(false);
  const [coverageLoading, setCoverageLoading] = useState(false);
  const [coverageReport, setCoverageReport] = useState<MarketSyncCoverageReport | null>(null);

  // Detail Modal
  const [detailTarget, setDetailTarget] = useState<{ projId: string; fundClass: string } | null>(null);

  // Debounce search query
  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedQ(searchInput.trim());
      setPage(1);
    }, 200);
    return () => clearTimeout(timer);
  }, [searchInput]);

  const loadMarketFunds = useCallback(async () => {
    setLoading(true);
    try {
      const res = await getMarketFunds({
        q: debouncedQ || undefined,
        category: category || undefined,
        theme: theme || undefined,
        region: region || undefined,
        amc: amc || undefined,
        fx_hedge: fxHedge || undefined,
        tax_type: taxType,
        dividend_only: dividendOnly || undefined,
        held_only: heldOnly || undefined,
        sort_by: sortBy,
        sort_dir: sortDir,
        page: pageSize === 0 ? 1 : page,
        page_size: pageSize === 0 ? 20000 : pageSize,
      });
      setItems(res.items || []);
      setTotal(res.total || 0);
      setFacets(res.facets || { categories: [], themes: [], regions: [], amcs: [] });
      setConcentrationAlerts(res.concentration_alerts || []);
      setLastMarketSync(res.last_market_sync || null);
    } catch (err) {
      console.error('Failed to load market funds:', err);
    } finally {
      setLoading(false);
    }
  }, [debouncedQ, category, theme, region, amc, fxHedge, taxType, dividendOnly, heldOnly, sortBy, sortDir, page]);

  useEffect(() => {
    loadMarketFunds();
  }, [loadMarketFunds]);

  // Check backfill status on mount and poll while running
  useEffect(() => {
    let active = true;
    getMarketBackfillStatus()
      .then((st) => {
        if (active) setBackfillStatus(st);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!backfillStatus?.is_running) return;
    let active = true;
    const interval = setInterval(async () => {
      try {
        const st = await getMarketBackfillStatus();
        if (!active) return;
        setBackfillStatus(st);
        if (!st.is_running) {
          loadMarketFunds();
        }
      } catch {
        // ignore transient polling error
      }
    }, 2000);
    return () => {
      active = false;
      clearInterval(interval);
    };
  }, [backfillStatus?.is_running, loadMarketFunds]);

  const handleSyncMarket = async () => {
    setSyncingMarket(true);
    try {
      await triggerMarketSync();
      toast.success(t('marketSyncSuccess'));
      await loadMarketFunds();
    } catch {
      toast.error(t('marketSyncFailed'));
    } finally {
      setSyncingMarket(false);
    }
  };

  const handleStartBackfill = async () => {
    setStartingBackfill(true);
    try {
      const status = await startMarketBackfill(backfillRange);
      setBackfillStatus(status);
      toast.info(t('marketBackfillStarted', { range: backfillRange }));
    } catch {
      toast.error(t('marketBackfillFailed'));
    } finally {
      setStartingBackfill(false);
    }
  };

  const handleOpenCoverageModal = async () => {
    setCoverageOpen(true);
    setCoverageLoading(true);
    try {
      const report = await getMarketSyncCoverage();
      setCoverageReport(report);
    } catch {
      toast.error(t('syncCoverageError'));
    } finally {
      setCoverageLoading(false);
    }
  };

  const handleSort = (col: string) => {
    if (sortBy === col) {
      setSortDir((prev) => (prev === 'asc' ? 'desc' : 'asc'));
    } else {
      setSortBy(col);
      setSortDir(col === 'fund_class_name' || col === 'amc_short' ? 'asc' : 'desc');
    }
    setPage(1);
  };

  const renderSortIcon = (col: string) => {
    if (sortBy !== col) {
      return <ArrowUpDown className="w-3 h-3 text-slate-400 opacity-50 inline ml-1" />;
    }
    return sortDir === 'asc' ? (
      <ArrowUp className="w-3 h-3 text-indigo-600 dark:text-indigo-400 inline ml-1" />
    ) : (
      <ArrowDown className="w-3 h-3 text-indigo-600 dark:text-indigo-400 inline ml-1" />
    );
  };

  const resetAllFilters = () => {
    setSearchInput('');
    setDebouncedQ('');
    setTaxType('ALL');
    setHeldOnly(false);
    setDividendOnly(false);
    setCategory('');
    setRegion('');
    setTheme('');
    setAmc('');
    setFxHedge('');
    setPage(1);
  };

  const hasActiveFilters = Boolean(
    searchInput ||
      taxType !== 'ALL' ||
      heldOnly ||
      dividendOnly ||
      category ||
      region ||
      theme ||
      amc ||
      fxHedge
  );

  const fxOptions =
    facets.fx_hedges && facets.fx_hedges.length > 0 ? facets.fx_hedges : ['Hedged', 'Unhedged'];

  return (
    <div className="space-y-5 animate-fade-in pb-16">
      {/* Market Header */}
      <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-5 shadow-sm flex flex-col xl:flex-row xl:items-center justify-between gap-4">
        <div className="flex items-start sm:items-center gap-3">
          {onBack && (
            <button
              type="button"
              onClick={onBack}
              className="p-2.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-800 text-slate-700 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-700 transition cursor-pointer flex items-center gap-1.5 text-xs font-semibold shrink-0"
              title={t('backToDashboard')}
            >
              <ArrowLeft className="w-4 h-4" />
              <span className="hidden sm:inline">{t('backToDashboard')}</span>
            </button>
          )}
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-lg sm:text-xl font-bold text-slate-900 dark:text-white flex items-center gap-2">
                <Compass className="w-5 h-5 text-indigo-600 dark:text-indigo-400" />
                <span>{t('fundExplorerTitle')}</span>
              </h1>
              <button
                type="button"
                onClick={handleOpenCoverageModal}
                title={t('viewSyncCoverageTooltip')}
                className="px-2.5 py-0.5 rounded-full text-xs font-mono font-bold bg-indigo-50 hover:bg-indigo-100 dark:bg-indigo-950/70 dark:hover:bg-indigo-900/80 text-indigo-700 dark:text-indigo-300 border border-indigo-200 dark:border-indigo-800 inline-flex items-center gap-1.5 transition cursor-pointer underline decoration-indigo-400/60 underline-offset-2"
              >
                <span>{t('marketTotalFunds', { n: total.toLocaleString() })}</span>
                <Info className="w-3 h-3 opacity-80" />
              </button>
            </div>
            <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
              {t('fundExplorerSubtitle')} •{' '}
              <span className="font-mono">
                {lastMarketSync
                  ? t('lastMarketSyncLabel', { date: lastMarketSync })
                  : t('neverSynced')}
              </span>
            </p>
          </div>
        </div>

        {/* Sync Market & Fast Backfill Controls */}
        <div className="flex flex-wrap items-center gap-2.5">
          <div className="flex items-center gap-1.5 bg-slate-50 dark:bg-slate-800/80 border border-slate-200 dark:border-slate-700 rounded-xl p-1 text-xs">
            <span className="text-[11px] font-medium text-slate-500 dark:text-slate-400 pl-2 hidden sm:inline">
              {t('fastBackfillLabel')}
            </span>
            <select
              value={backfillRange}
              onChange={(e) => setBackfillRange(e.target.value as '1Y' | '3Y' | 'ALL')}
              aria-label={t('fastBackfillLabel')}
              className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 rounded-lg px-2 py-1 text-xs font-bold text-slate-800 dark:text-slate-100 cursor-pointer"
            >
              <option value="1Y">1Y</option>
              <option value="3Y">3Y</option>
              <option value="ALL">ALL</option>
            </select>
            <button
              type="button"
              onClick={handleStartBackfill}
              disabled={startingBackfill || Boolean(backfillStatus?.is_running)}
              className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 dark:bg-slate-700 dark:hover:bg-slate-600 text-white font-semibold inline-flex items-center gap-1 transition cursor-pointer disabled:opacity-50"
            >
              <Database className="w-3.5 h-3.5" />
              <span>{t('startBackfillBtn')}</span>
            </button>
          </div>

          <button
            type="button"
            onClick={handleSyncMarket}
            disabled={syncingMarket}
            className="px-3.5 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-bold inline-flex items-center gap-1.5 shadow-xs transition cursor-pointer disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${syncingMarket ? 'animate-spin' : ''}`} />
            <span>{syncingMarket ? t('syncingMarketBtn') : t('syncMarketBtn')}</span>
          </button>
        </div>
      </div>

      {/* Backfill Live Progress Bar */}
      {backfillStatus?.is_running && (() => {
        const totalDays = backfillStatus.total_days ?? 0;
        const completedDays = backfillStatus.completed_days ?? 0;
        const pct = totalDays > 0 ? Math.min(100, Math.round((completedDays / totalDays) * 100)) : 0;
        return (
          <div className="p-3.5 rounded-xl bg-indigo-50 dark:bg-indigo-950/40 border border-indigo-200 dark:border-indigo-800 text-xs space-y-1.5">
            <div className="flex items-center justify-between text-indigo-800 dark:text-indigo-200 font-semibold">
              <span className="flex items-center gap-2">
                <RefreshCw className="w-3.5 h-3.5 animate-spin text-indigo-500" />
                <span>
                  {t('marketBackfillProgress', {
                    range: backfillStatus.range || backfillRange,
                    completed: completedDays,
                    total: totalDays,
                    pct,
                  })}
                </span>
              </span>
              {backfillStatus.current_date && (
                <span className="font-mono text-[11px]">{backfillStatus.current_date}</span>
              )}
            </div>
            <div className="w-full h-2 rounded-full bg-indigo-200/70 dark:bg-indigo-900 overflow-hidden">
              <div
                className="h-full bg-indigo-600 transition-all duration-300 rounded-full"
                style={{ width: `${pct}%` }}
              />
            </div>
          </div>
        );
      })()}

      {/* Concentration Alert Banner */}
      {concentrationAlerts.length > 0 && (
        <div
          role="region"
          aria-label={t('concentrationAlertTitle')}
          className="p-4 rounded-2xl bg-amber-50/90 dark:bg-amber-950/30 border border-amber-300/80 dark:border-amber-800/60 flex items-start gap-3 text-xs"
        >
          <div className="p-2 rounded-xl bg-amber-100 dark:bg-amber-900/60 text-amber-700 dark:text-amber-300 shrink-0">
            <AlertTriangle className="w-4 h-4" />
          </div>
          <div className="space-y-1">
            <div className="font-bold text-amber-900 dark:text-amber-200">
              {t('concentrationAlertTitle')}
            </div>
            <p className="text-amber-800 dark:text-amber-300/90">{t('concentrationAlertDesc')}</p>
            <ul className="space-y-1 pt-0.5">
              {concentrationAlerts.map((alert, idx) => (
                <li
                  key={`${alert.master_fund_group_id || alert.master_fund_name}-${idx}`}
                  className="text-amber-900 dark:text-amber-100 font-medium"
                >
                  <span className="font-bold">{alert.master_fund_name}:</span>{' '}
                  <span className="font-mono">{alert.held_funds.join(', ')}</span>
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}

      {/* Search & Filter Toolbar */}
      <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl p-4 shadow-sm space-y-3">
        <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-3">
          {/* Search Input */}
          <div className="relative flex-1 min-w-[240px]">
            <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder={t('marketSearchPlaceholder')}
              className="w-full pl-10 pr-9 py-2 rounded-xl text-xs sm:text-sm bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-900 dark:text-white placeholder-slate-400 focus:outline-none focus:ring-2 focus:ring-indigo-500/30 focus:border-indigo-500"
            />
            {searchInput && (
              <button
                type="button"
                onClick={() => setSearchInput('')}
                className="absolute right-3 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-600 dark:hover:text-slate-200 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            )}
          </div>

          {/* Quick Filter Pills */}
          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            <button
              type="button"
              onClick={() => {
                setTaxType('ALL');
                setHeldOnly(false);
                setDividendOnly(false);
                setPage(1);
              }}
              className={`px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer ${
                taxType === 'ALL' && !heldOnly && !dividendOnly
                  ? 'bg-indigo-600 text-white shadow-xs'
                  : 'bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-slate-200 dark:hover:bg-slate-700'
              }`}
            >
              {t('pillAllFunds')}
            </button>

            <button
              type="button"
              onClick={() => {
                setHeldOnly((prev) => !prev);
                setPage(1);
              }}
              className={`px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer ${
                heldOnly
                  ? 'bg-emerald-600 text-white shadow-xs'
                  : 'bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-slate-200 dark:hover:bg-slate-700'
              }`}
            >
              {t('pillMyHoldings')}
            </button>

            {TAX_PILLS.filter((p) => p !== 'ALL').map((pill) => (
              <button
                key={pill}
                type="button"
                onClick={() => {
                  setTaxType((prev) => (prev === pill ? 'ALL' : pill));
                  setPage(1);
                }}
                className={`px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer ${
                  taxType === pill
                    ? 'bg-indigo-600 text-white shadow-xs'
                    : 'bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-slate-200 dark:hover:bg-slate-700'
                }`}
              >
                {pill === 'THAIESG' ? 'ThaiESG' : pill}
              </button>
            ))}

            <button
              type="button"
              onClick={() => {
                setDividendOnly((prev) => !prev);
                setPage(1);
              }}
              className={`px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer ${
                dividendOnly
                  ? 'bg-purple-600 text-white shadow-xs'
                  : 'bg-slate-100 dark:bg-slate-800 text-slate-600 dark:text-slate-300 hover:bg-slate-200 dark:hover:bg-slate-700'
              }`}
            >
              {t('pillDividend')}
            </button>
          </div>
        </div>

        {/* Facet Dropdowns */}
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-2.5 text-xs">
          <select
            value={category}
            onChange={(e) => {
              setCategory(e.target.value);
              setPage(1);
            }}
            aria-label={t('filterCategoryAll')}
            className="py-2 px-3 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-800 dark:text-slate-100 cursor-pointer"
          >
            <option value="">{t('filterCategoryAll')}</option>
            {facets.categories.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </select>

          <select
            value={region}
            onChange={(e) => {
              setRegion(e.target.value);
              setPage(1);
            }}
            aria-label={t('filterRegionAll')}
            className="py-2 px-3 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-800 dark:text-slate-100 cursor-pointer"
          >
            <option value="">{t('filterRegionAll')}</option>
            {facets.regions.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>

          <select
            value={theme}
            onChange={(e) => {
              setTheme(e.target.value);
              setPage(1);
            }}
            aria-label={t('filterThemeAll')}
            className="py-2 px-3 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-800 dark:text-slate-100 cursor-pointer"
          >
            <option value="">{t('filterThemeAll')}</option>
            {facets.themes.map((th) => (
              <option key={th} value={th}>
                {th}
              </option>
            ))}
          </select>

          <select
            value={amc}
            onChange={(e) => {
              setAmc(e.target.value);
              setPage(1);
            }}
            aria-label={t('filterAmcAll')}
            className="py-2 px-3 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-800 dark:text-slate-100 cursor-pointer"
          >
            <option value="">{t('filterAmcAll')}</option>
            {facets.amcs.map((a) => (
              <option key={a} value={a}>
                {a}
              </option>
            ))}
          </select>

          <select
            value={fxHedge}
            onChange={(e) => {
              setFxHedge(e.target.value);
              setPage(1);
            }}
            aria-label={t('filterFxAll')}
            className="py-2 px-3 rounded-xl bg-slate-50 dark:bg-slate-800 border border-slate-200 dark:border-slate-700 text-slate-800 dark:text-slate-100 cursor-pointer"
          >
            <option value="">{t('filterFxAll')}</option>
            {fxOptions.map((fx) => (
              <option key={fx} value={fx}>
                {fx}
              </option>
            ))}
          </select>

          {hasActiveFilters && (
            <button
              type="button"
              onClick={resetAllFilters}
              className="py-2 px-3 rounded-xl border border-indigo-200 dark:border-indigo-800 bg-indigo-50/70 dark:bg-indigo-950/40 text-indigo-700 dark:text-indigo-300 font-semibold hover:bg-indigo-100 transition cursor-pointer"
            >
              {t('resetAllFilters')}
            </button>
          )}
        </div>
      </div>

      {/* Market Funds Table */}
      <div className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl shadow-sm overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-50 dark:bg-slate-950 border-b border-slate-200 dark:border-slate-800 text-slate-500 dark:text-slate-400 font-semibold text-[11px] uppercase tracking-wider select-none">
              <tr>
                <th
                  onClick={() => handleSort('fund_class_name')}
                  className="py-3 px-4 cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 min-w-[220px]"
                >
                  {t('colFundClass')}
                  {renderSortIcon('fund_class_name')}
                </th>
                <th
                  onClick={() => handleSort('amc_short')}
                  className="py-3 px-3 cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colAmc')}
                  {renderSortIcon('amc_short')}
                </th>
                <th className="py-3 px-3 min-w-[170px]">{t('colCategoryRegionTheme')}</th>
                <th
                  onClick={() => handleSort('risk_level')}
                  className="py-3 px-3 text-center cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colRisk')}
                  {renderSortIcon('risk_level')}
                </th>
                <th
                  onClick={() => handleSort('latest_nav')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colLatestNav')}
                  {renderSortIcon('latest_nav')}
                </th>
                <th
                  onClick={() => handleSort('return_1d')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colRet1d')}
                  {renderSortIcon('return_1d')}
                </th>
                <th
                  onClick={() => handleSort('return_1m')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colRet1m')}
                  {renderSortIcon('return_1m')}
                </th>
                <th
                  onClick={() => handleSort('return_ytd')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colRetYtd')}
                  {renderSortIcon('return_ytd')}
                </th>
                <th
                  onClick={() => handleSort('return_1y')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colRet1y')}
                  {renderSortIcon('return_1y')}
                </th>
                <th
                  onClick={() => handleSort('net_asset')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colAum')}
                  {renderSortIcon('net_asset')}
                </th>
                <th
                  onClick={() => handleSort('total_expense_ratio')}
                  className="py-3 px-3 text-right cursor-pointer hover:text-slate-800 dark:hover:text-slate-200 whitespace-nowrap"
                >
                  {t('colTer')}
                  {renderSortIcon('total_expense_ratio')}
                </th>
                <th className="py-3 px-4 text-right whitespace-nowrap">{t('colActions')}</th>
              </tr>
            </thead>

            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {loading && items.length === 0 ? (
                <tr>
                  <td colSpan={12} className="py-14 text-center text-slate-400">
                    <RefreshCw className="w-6 h-6 animate-spin mx-auto mb-2 text-indigo-500" />
                    <span>{t('loadingMarketFunds')}</span>
                  </td>
                </tr>
              ) : items.length === 0 ? (
                <tr>
                  <td colSpan={12} className="py-14 text-center text-slate-400 space-y-1">
                    <p className="font-semibold text-slate-600 dark:text-slate-300">
                      {t('noMarketFundsFound')}
                    </p>
                    <p className="text-[11px]">{t('trySyncMarketHint')}</p>
                  </td>
                </tr>
              ) : (
                items.map((item) => {
                  const isMainClass =
                    !item.fund_class_name || item.fund_class_name.toLowerCase() === 'main';
                  const fundLabel = isMainClass
                    ? item.proj_abbr_name || item.proj_id
                    : item.fund_class_name;
                  const subName =
                    locale === 'th'
                      ? item.proj_name_th || item.proj_name_en
                      : item.proj_name_en || item.proj_name_th;
                  const navNum =
                    item.latest_nav != null && item.latest_nav !== ''
                      ? Number(item.latest_nav)
                      : null;

                  return (
                    <tr
                      key={`${item.proj_id}_${item.fund_class_name}`}
                      onClick={() =>
                        setDetailTarget({ projId: item.proj_id, fundClass: item.fund_class_name })
                      }
                      className="hover:bg-indigo-50/40 dark:hover:bg-slate-800/40 transition cursor-pointer"
                    >
                      <td className="py-3 px-4">
                        <div className="flex items-center gap-1.5 flex-wrap">
                          <span className="font-bold text-slate-900 dark:text-white">
                            {fundLabel}
                          </span>
                          {item.is_held_by_user && (
                            <span className="px-1.5 py-0.5 rounded text-[10px] font-bold bg-emerald-100 dark:bg-emerald-950/70 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800">
                              {t('heldBadge')}
                            </span>
                          )}
                        </div>
                        {subName && (
                          <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate max-w-[260px]">
                            {subName}
                          </div>
                        )}
                      </td>

                      <td className="py-3 px-3 whitespace-nowrap font-semibold text-slate-700 dark:text-slate-300">
                        {item.amc_short || '-'}
                      </td>

                      <td className="py-3 px-3">
                        <div className="flex flex-wrap gap-1">
                          {item.category && (
                            <span className="px-1.5 py-0.5 rounded text-[10px] bg-slate-100 dark:bg-slate-800 text-slate-700 dark:text-slate-300">
                              {item.category}
                            </span>
                          )}
                          {item.region && (
                            <span className="px-1.5 py-0.5 rounded text-[10px] bg-sky-50 dark:bg-sky-950/50 text-sky-700 dark:text-sky-300">
                              {item.region}
                            </span>
                          )}
                          {item.theme && (
                            <span className="px-1.5 py-0.5 rounded text-[10px] bg-purple-50 dark:bg-purple-950/50 text-purple-700 dark:text-purple-300">
                              {item.theme}
                            </span>
                          )}
                        </div>
                      </td>

                      <td className="py-3 px-3 text-center">
                        {item.risk_level != null ? (
                          <span
                            className={`inline-block px-2 py-0.5 rounded text-[11px] font-bold border ${getRiskBadgeClass(
                              item.risk_level
                            )}`}
                          >
                            {item.risk_level}
                          </span>
                        ) : (
                          '-'
                        )}
                      </td>

                      <td className="py-3 px-3 text-right font-mono tabular-nums">
                        <div className="font-bold text-slate-900 dark:text-white">
                          {navNum != null && !Number.isNaN(navNum) ? navNum.toFixed(4) : '-'}
                        </div>
                        {item.latest_nav_date && (
                          <div className="text-[10px] text-slate-400">{item.latest_nav_date}</div>
                        )}
                      </td>

                      <td className={`py-3 px-3 text-right font-mono tabular-nums ${getPctClass(item.return_1d)}`}>
                        {formatPct(item.return_1d)}
                      </td>
                      <td className={`py-3 px-3 text-right font-mono tabular-nums ${getPctClass(item.return_1m)}`}>
                        {formatPct(item.return_1m)}
                      </td>
                      <td className={`py-3 px-3 text-right font-mono tabular-nums ${getPctClass(item.return_ytd)}`}>
                        {formatPct(item.return_ytd)}
                      </td>
                      <td className={`py-3 px-3 text-right font-mono tabular-nums ${getPctClass(item.return_1y)}`}>
                        {formatPct(item.return_1y)}
                      </td>

                      <td className="py-3 px-3 text-right font-mono tabular-nums text-slate-700 dark:text-slate-300">
                        {formatAum(item.net_asset)}
                      </td>

                      <td className="py-3 px-3 text-right font-mono tabular-nums text-slate-700 dark:text-slate-300">
                        {item.total_expense_ratio != null
                          ? `${item.total_expense_ratio.toFixed(2)}%`
                          : '-'}
                      </td>

                      <td
                        className="py-3 px-4 text-right whitespace-nowrap"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <div className="inline-flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() =>
                              setDetailTarget({
                                projId: item.proj_id,
                                fundClass: item.fund_class_name,
                              })
                            }
                            className="p-1.5 rounded-lg border border-slate-200 dark:border-slate-700 text-slate-600 dark:text-slate-300 hover:border-indigo-400 hover:text-indigo-600 dark:hover:text-indigo-400 transition cursor-pointer"
                            title={t('viewDetailBtn')}
                            aria-label={`${t('viewDetailBtn')} ${fundLabel}`}
                          >
                            <Eye className="w-3.5 h-3.5" />
                          </button>

                          {item.factsheet_url && (
                            <a
                              href={item.factsheet_url}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="p-1.5 rounded-lg border border-slate-200 dark:border-slate-700 text-slate-600 dark:text-slate-300 hover:border-indigo-400 hover:text-indigo-600 dark:hover:text-indigo-400 transition"
                              title={t('factsheetPdfBtn')}
                              aria-label={`${t('factsheetPdfBtn')} ${fundLabel}`}
                            >
                              <ExternalLink className="w-3.5 h-3.5" />
                            </a>
                          )}

                          <button
                            type="button"
                            onClick={() => onBuyFund(item)}
                            className="px-2.5 py-1 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-[11px] font-bold inline-flex items-center gap-0.5 transition cursor-pointer"
                          >
                            <Plus className="w-3 h-3" />
                            <span>{t('buyFundBtn').replace(/^\+\s*/, '')}</span>
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

        {/* Pagination */}
        {total > 0 && (() => {
          const effectiveTotalPages = pageSize === 0 ? 1 : Math.max(1, Math.ceil(total / pageSize));
          return (
            <div className="px-4 py-3 border-t border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/60 flex flex-wrap items-center justify-between gap-3 text-xs text-slate-600 dark:text-slate-400">
              <div className="flex flex-wrap items-center gap-3">
                <span>
                  {t('marketPageInfo', {
                    page: pageSize === 0 ? 1 : page,
                    totalPages: effectiveTotalPages,
                    total: total.toLocaleString(),
                  })}
                </span>
                <label className="inline-flex items-center gap-1.5">
                  <span>{t('rowsPerPageLabel')}:</span>
                  <select
                    value={pageSize}
                    onChange={(e) => {
                      setPageSize(Number(e.target.value));
                      setPage(1);
                    }}
                    aria-label={t('rowsPerPageLabel')}
                    className="px-2 py-1 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800 text-slate-800 dark:text-slate-200 font-mono text-xs cursor-pointer"
                  >
                    <option value={25}>25</option>
                    <option value={50}>50</option>
                    <option value={100}>100</option>
                    <option value={200}>200</option>
                    <option value={0}>{t('rowsPerPageAll')}</option>
                  </select>
                </label>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={page <= 1 || pageSize === 0}
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  className="px-3 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800 font-semibold inline-flex items-center gap-1 disabled:opacity-40 cursor-pointer"
                >
                  <ChevronLeft className="w-3.5 h-3.5" />
                  <span>{t('prevPageBtn')}</span>
                </button>
                <button
                  type="button"
                  disabled={page >= effectiveTotalPages || pageSize === 0}
                  onClick={() => setPage((p) => Math.min(effectiveTotalPages, p + 1))}
                  className="px-3 py-1.5 rounded-lg border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800 font-semibold inline-flex items-center gap-1 disabled:opacity-40 cursor-pointer"
                >
                  <span>{t('nextPageBtn')}</span>
                  <ChevronRight className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          );
        })()}
      </div>

      {/* Fund Detail Modal */}
      <FundDetailModal
        isOpen={Boolean(detailTarget)}
        projId={detailTarget?.projId || null}
        fundClass={detailTarget?.fundClass || null}
        onClose={() => setDetailTarget(null)}
        onBuyFund={onBuyFund}
      />

      {/* Market Sync & NAV Coverage Modal */}
      {coverageOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/65 backdrop-blur-sm animate-fade-in"
          onClick={() => setCoverageOpen(false)}
        >
          <div
            className="bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl w-full max-w-2xl p-5 sm:p-6 shadow-2xl space-y-4"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-3 border-b border-slate-200 dark:border-slate-800 pb-3">
              <div className="flex items-center gap-2.5">
                <div className="p-2 rounded-xl bg-indigo-50 dark:bg-indigo-950/60 text-indigo-600 dark:text-indigo-400 border border-indigo-200 dark:border-indigo-800">
                  <Database className="w-4 h-4" />
                </div>
                <h2 className="text-base font-bold text-slate-900 dark:text-white">
                  {t('syncCoverageTitle')}
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setCoverageOpen(false)}
                className="p-1.5 rounded-lg text-slate-400 hover:text-slate-700 dark:hover:text-white hover:bg-slate-100 dark:hover:bg-slate-800 cursor-pointer"
                aria-label={t('syncCoverageClose')}
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {coverageLoading && (
              <div className="py-10 text-center text-xs text-slate-500 flex items-center justify-center gap-2">
                <RefreshCw className="w-4 h-4 animate-spin text-indigo-500" />
                <span>{t('syncCoverageLoading')}</span>
              </div>
            )}

            {!coverageLoading && coverageReport && (
              <div className="space-y-4">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/50 p-3.5">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">
                      {t('syncCoverageSyncedFunds')}
                    </div>
                    <div className="text-lg font-bold font-mono text-slate-900 dark:text-white mt-0.5">
                      {coverageReport.funds_with_nav.toLocaleString()} / {coverageReport.total_master_funds.toLocaleString()}
                    </div>
                    <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                      {t('syncCoverageShareClasses')}: <span className="font-mono font-semibold">{coverageReport.total_share_classes.toLocaleString()}</span>
                    </div>
                  </div>

                  <div className="rounded-xl border border-indigo-200 dark:border-indigo-800/60 bg-indigo-50/50 dark:bg-indigo-950/20 p-3.5">
                    <div className="text-[11px] text-indigo-700 dark:text-indigo-400 flex items-center gap-1">
                      <Calendar className="w-3.5 h-3.5" />
                      <span>{t('syncCoverageDateRange')}</span>
                    </div>
                    <div className="text-base font-bold font-mono text-indigo-900 dark:text-indigo-200 mt-1">
                      {coverageReport.min_nav_date || '—'} → {coverageReport.max_nav_date || '—'}
                    </div>
                    <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5">
                      {t('syncCoverageNavRecords')}: <span className="font-mono font-semibold">{coverageReport.total_nav_records.toLocaleString()}</span>
                    </div>
                  </div>

                  <div className="rounded-xl border border-emerald-200 dark:border-emerald-800/60 bg-emerald-50/50 dark:bg-emerald-950/20 p-3.5">
                    <div className="text-[11px] text-emerald-700 dark:text-emerald-400">
                      {t('syncCoverageBackfillStatus')}
                    </div>
                    <div className="text-base font-bold font-mono text-emerald-800 dark:text-emerald-300 mt-0.5">
                      {coverageReport.backfill_completed_funds.toLocaleString()} / {coverageReport.backfill_total_funds.toLocaleString()}
                    </div>
                    <div className="text-[11px] text-slate-500 dark:text-slate-400 mt-0.5 font-mono">
                      Pending: {coverageReport.backfill_pending_funds.toLocaleString()} • Failed: {coverageReport.backfill_failed_funds.toLocaleString()}
                    </div>
                  </div>

                  <div className="rounded-xl border border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-950/50 p-3.5">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">
                      {t('lastMarketSyncLabel', { date: coverageReport.last_market_sync || '—' })}
                    </div>
                    <div className="text-sm font-mono font-semibold text-slate-800 dark:text-slate-200 mt-1">
                      {coverageReport.last_market_sync || t('neverSynced')}
                    </div>
                  </div>
                </div>

                {coverageReport.top_amcs.length > 0 && (
                  <div>
                    <div className="text-xs font-bold text-slate-700 dark:text-slate-300 mb-2">
                      {t('syncCoverageTopAmcs')}
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {coverageReport.top_amcs.map((amc) => (
                        <span
                          key={amc.amc_short}
                          className="px-2.5 py-1 rounded-lg text-[11px] font-mono bg-slate-100 dark:bg-slate-800 text-slate-700 dark:text-slate-200 border border-slate-200 dark:border-slate-700"
                        >
                          {amc.amc_short}: <strong>{amc.fund_count.toLocaleString()}</strong>
                        </span>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            <div className="flex justify-end pt-2 border-t border-slate-200 dark:border-slate-800">
              <button
                type="button"
                onClick={() => setCoverageOpen(false)}
                className="px-4 py-2 rounded-xl text-xs font-semibold bg-slate-100 hover:bg-slate-200 dark:bg-slate-800 dark:hover:bg-slate-700 text-slate-700 dark:text-slate-200 cursor-pointer"
              >
                {t('syncCoverageClose')}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
