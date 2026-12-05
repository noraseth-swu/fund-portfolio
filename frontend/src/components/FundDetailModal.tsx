import React, { useState, useEffect, useMemo } from 'react';
import {
  X,
  TrendingUp,
  TrendingDown,
  ExternalLink,
  Plus,
  Layers,
  Building2,
  Coins,
  ShieldAlert,
  Globe,
  RefreshCw,
  AlertCircle,
} from 'lucide-react';
import {
  getMarketFundDetail,
  type MarketFundDetailResponse,
  type MarketFundItem,
} from '../lib/api';
import { useI18n } from '../lib/i18n';

interface Props {
  isOpen: boolean;
  projId: string | null;
  fundClass?: string | null;
  onClose: () => void;
  onBuyFund: (fund: MarketFundItem) => void;
}

const RANGES = ['1M', '3M', '6M', 'YTD', '1Y', '3Y', 'ALL'] as const;
type RangeOption = (typeof RANGES)[number];
type DetailTab = 'classes' | 'peers' | 'dividends';

const formatReturn = (val?: number | null): string => {
  if (val == null || Number.isNaN(val)) return '-';
  const sign = val > 0 ? '+' : '';
  return `${sign}${val.toFixed(2)}%`;
};

const getReturnColor = (val?: number | null): string => {
  if (val == null || Number.isNaN(val)) return 'text-slate-400';
  if (val > 0) return 'text-emerald-600 dark:text-emerald-400';
  if (val < 0) return 'text-rose-600 dark:text-rose-400';
  return 'text-slate-600 dark:text-slate-300';
};

const formatNum = (val?: number | string | null, decimals = 4): string => {
  if (val == null || val === '') return '-';
  const num = typeof val === 'number' ? val : parseFloat(val);
  if (Number.isNaN(num)) return '-';
  return num.toLocaleString(undefined, {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  });
};

export const FundDetailModal: React.FC<Props> = ({
  isOpen,
  projId,
  fundClass,
  onClose,
  onBuyFund,
}) => {
  const { locale, t } = useI18n();
  const [activeProjId, setActiveProjId] = useState<string>(projId || '');
  const [activeClass, setActiveClass] = useState<string>(fundClass || '');
  const [range, setRange] = useState<RangeOption>('1Y');
  const [showTotalReturn, setShowTotalReturn] = useState(false);
  const [activeTab, setActiveTab] = useState<DetailTab>('classes');
  const [detail, setDetail] = useState<MarketFundDetailResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  // Sync incoming selection when modal opens or props change
  useEffect(() => {
    if (isOpen && projId) {
      setActiveProjId(projId);
      setActiveClass(fundClass || '');
      setActiveTab('classes');
      setHoverIdx(null);
    }
  }, [isOpen, projId, fundClass]);

  useEffect(() => {
    if (!isOpen || !activeProjId) return;

    let cancelled = false;
    const load = async () => {
      setLoading(true);
      setError(null);
      try {
        const res = await getMarketFundDetail(activeProjId, {
          class: activeClass || undefined,
          range,
        });
        if (!cancelled) {
          setDetail(res);
          setHoverIdx(null);
        }
      } catch (err: unknown) {
        if (!cancelled) {
          const msg = err instanceof Error ? err.message : t('fundDetailLoadError');
          setError(msg || t('fundDetailLoadError'));
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    };

    load();
    return () => {
      cancelled = true;
    };
  }, [isOpen, activeProjId, activeClass, range, t]);

  const chartSeries = useMemo(() => {
    const rawPoints = detail?.nav_history || [];
    const points = rawPoints
      .map((pt) => {
        const rawNav = Number(pt.nav);
        const trNav = pt.total_return_nav != null ? Number(pt.total_return_nav) : rawNav;
        const val = showTotalReturn ? trNav : rawNav;
        return {
          date: pt.nav_date,
          nav: rawNav,
          totalReturnNav: trNav,
          value: val,
        };
      })
      .filter((p) => Number.isFinite(p.value) && p.value > 0);

    if (points.length === 0) {
      return null;
    }

    const width = 720;
    const height = 220;
    const padLeft = 56;
    const padRight = 16;
    const padTop = 16;
    const padBottom = 28;
    const innerW = width - padLeft - padRight;
    const innerH = height - padTop - padBottom;

    const values = points.map((p) => p.value);
    const minVal = Math.min(...values);
    const maxVal = Math.max(...values);
    const span = maxVal - minVal || Math.max(maxVal * 0.02, 0.01);

    const coords = points.map((p, idx) => {
      const x = points.length === 1 ? padLeft + innerW / 2 : padLeft + (idx / (points.length - 1)) * innerW;
      const y = padTop + (1 - (p.value - minVal) / span) * innerH;
      return { ...p, x, y };
    });

    const linePoints = coords.map((c) => `${c.x.toFixed(1)},${c.y.toFixed(1)}`).join(' ');
    const areaPath =
      `M ${coords[0].x.toFixed(1)} ${(padTop + innerH).toFixed(1)} ` +
      coords.map((c) => `L ${c.x.toFixed(1)} ${c.y.toFixed(1)}`).join(' ') +
      ` L ${coords[coords.length - 1].x.toFixed(1)} ${(padTop + innerH).toFixed(1)} Z`;

    const firstVal = points[0].value;
    const lastVal = points[points.length - 1].value;
    const periodPct = firstVal > 0 ? ((lastVal - firstVal) / firstVal) * 100 : 0;

    return {
      width,
      height,
      padLeft,
      padRight,
      padTop,
      padBottom,
      innerW,
      innerH,
      minVal,
      maxVal,
      coords,
      linePoints,
      areaPath,
      periodPct,
    };
  }, [detail, showTotalReturn]);

  if (!isOpen) return null;

  const fund = detail?.fund;
  const displayName = fund
    ? locale === 'th'
      ? fund.proj_name_th || fund.proj_name_en || fund.fund_class_name
      : fund.proj_name_en || fund.proj_name_th || fund.fund_class_name
    : activeClass || activeProjId;

  const hoveredPoint =
    chartSeries && hoverIdx != null && chartSeries.coords[hoverIdx]
      ? chartSeries.coords[hoverIdx]
      : null;

  const isPositivePeriod = (chartSeries?.periodPct ?? 0) >= 0;
  const strokeColor = isPositivePeriod ? '#10b981' : '#f43f5e';

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-4 bg-slate-950/80 backdrop-blur-sm animate-fade-in"
      role="dialog"
      aria-modal="true"
      aria-label={
        fund?.fund_class_name && fund.fund_class_name.toLowerCase() !== 'main'
          ? fund.fund_class_name
          : fund?.proj_abbr_name || activeProjId
      }
    >
      <div className="relative w-full max-w-5xl max-h-[94vh] flex flex-col bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-800 rounded-2xl shadow-2xl overflow-hidden">
        {/* Header */}
        <div className="px-6 py-4 border-b border-slate-200 dark:border-slate-800 bg-slate-50/70 dark:bg-slate-900/70 flex flex-col sm:flex-row sm:items-start justify-between gap-3">
          <div className="min-w-0 space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-lg sm:text-xl font-bold text-slate-900 dark:text-white tracking-tight">
                {fund?.fund_class_name && fund.fund_class_name.toLowerCase() !== 'main'
                  ? fund.fund_class_name
                  : fund?.proj_abbr_name || activeClass || activeProjId}
              </h2>
              {fund?.amc_short && (
                <span className="px-2 py-0.5 rounded-md text-[11px] font-bold bg-indigo-50 dark:bg-indigo-950/70 text-indigo-700 dark:text-indigo-300 border border-indigo-200 dark:border-indigo-800">
                  {fund.amc_short}
                </span>
              )}
              {fund?.risk_level != null && (
                <span className="px-2 py-0.5 rounded-md text-[11px] font-bold bg-amber-50 dark:bg-amber-950/70 text-amber-700 dark:text-amber-300 border border-amber-200 dark:border-amber-800 inline-flex items-center gap-1">
                  <ShieldAlert className="w-3 h-3" />
                  <span>{t('riskLevelBadge', { level: fund.risk_level })}</span>
                </span>
              )}
              {(fund?.effective_fx_hedge || fund?.fx_policy) && (
                <span className="px-2 py-0.5 rounded-md text-[11px] font-semibold bg-cyan-50 dark:bg-cyan-950/60 text-cyan-700 dark:text-cyan-300 border border-cyan-200 dark:border-cyan-800 inline-flex items-center gap-1">
                  <Globe className="w-3 h-3" />
                  <span>{fund.effective_fx_hedge || fund.fx_policy}</span>
                </span>
              )}
              {(fund?.is_held_by_user || detail?.user_holding) && (
                <span className="px-2 py-0.5 rounded-md text-[11px] font-bold bg-emerald-100 dark:bg-emerald-950/80 text-emerald-700 dark:text-emerald-300 border border-emerald-300 dark:border-emerald-800">
                  {t('heldBadge')}
                </span>
              )}
            </div>

            <p className="text-xs text-slate-600 dark:text-slate-300 font-medium truncate">
              {displayName}
            </p>

            <div className="flex flex-wrap items-center gap-2 text-[11px] text-slate-500 dark:text-slate-400">
              {fund?.category && (
                <span className="px-2 py-0.5 rounded bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700">
                  {fund.category}
                </span>
              )}
              {fund?.region && (
                <span className="px-2 py-0.5 rounded bg-slate-100 dark:bg-slate-800 border border-slate-200 dark:border-slate-700">
                  {fund.region}
                </span>
              )}
              {fund?.theme && (
                <span className="px-2 py-0.5 rounded bg-purple-50 dark:bg-purple-950/50 text-purple-700 dark:text-purple-300 border border-purple-200 dark:border-purple-800/60">
                  {fund.theme}
                </span>
              )}
              {fund?.master_fund_name && (
                <span className="truncate max-w-md">
                  <span className="font-semibold">{t('masterFundLabel')}</span> {fund.master_fund_name}
                </span>
              )}
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            {fund?.factsheet_url && (
              <a
                href={fund.factsheet_url}
                target="_blank"
                rel="noopener noreferrer"
                className="px-3 py-1.5 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-800 text-slate-700 dark:text-slate-200 hover:border-indigo-400 text-xs font-semibold inline-flex items-center gap-1.5 transition"
              >
                <ExternalLink className="w-3.5 h-3.5 text-indigo-500" />
                <span>{t('factsheetPdfBtn')}</span>
              </a>
            )}
            {fund && (
              <button
                type="button"
                onClick={() => {
                  onBuyFund(fund);
                  onClose();
                }}
                className="px-3.5 py-1.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-bold inline-flex items-center gap-1 shadow-xs transition cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>{t('buyFundBtn').replace(/^\+\s*/, '')}</span>
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              aria-label={t('btnClose')}
              className="p-1.5 rounded-xl text-slate-400 hover:text-slate-700 dark:hover:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 transition cursor-pointer"
            >
              <X className="w-5 h-5" />
            </button>
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="flex-1 overflow-y-auto p-6 space-y-5">
          {error && (
            <div className="p-3.5 rounded-xl bg-rose-50 dark:bg-rose-950/50 border border-rose-200 dark:border-rose-800 text-rose-700 dark:text-rose-300 text-xs flex items-center gap-2">
              <AlertCircle className="w-4 h-4 shrink-0" />
              <span>{error}</span>
            </div>
          )}

          {loading && !detail ? (
            <div className="py-16 flex flex-col items-center justify-center text-slate-400 gap-2 text-xs">
              <RefreshCw className="w-6 h-6 animate-spin text-indigo-500" />
              <span>{t('loadingFundDetail')}</span>
            </div>
          ) : (
            <>
              {/* User Holding Strip */}
              {detail?.user_holding && (() => {
                const u = parseFloat(detail.user_holding.units) || 0;
                const avg = parseFloat(detail.user_holding.avg_cost) || 0;
                const mv = parseFloat(detail.user_holding.market_value_thb) || 0;
                const costBasis = u * avg;
                const unrealizedPl = mv - costBasis;
                const unrealizedPlPct = costBasis > 0 ? (unrealizedPl / costBasis) * 100 : 0;
                return (
                  <div className="p-3.5 rounded-xl bg-emerald-50/70 dark:bg-emerald-950/30 border border-emerald-200 dark:border-emerald-800/60 flex flex-wrap items-center justify-between gap-3 text-xs">
                    <span className="font-bold text-emerald-800 dark:text-emerald-300">
                      {t('yourHoldingTitle')}
                    </span>
                    <div className="flex flex-wrap items-center gap-4 font-mono">
                      <span>
                        {t('units')}: <strong>{formatNum(detail.user_holding.units, 4)}</strong>
                      </span>
                      <span>
                        {t('avgCostHeader')}: <strong>{formatNum(detail.user_holding.avg_cost, 4)}</strong>
                      </span>
                      <span>
                        {t('marketValHeader')}:{' '}
                        <strong>
                          {t('thbAmount', { amount: formatNum(detail.user_holding.market_value_thb, 2) })}
                        </strong>
                      </span>
                      <span
                        className={
                          unrealizedPl >= 0
                            ? 'text-emerald-700 dark:text-emerald-300 font-bold'
                            : 'text-rose-600 dark:text-rose-400 font-bold'
                        }
                      >
                        {unrealizedPl >= 0 ? '+' : ''}
                        {formatNum(unrealizedPl, 2)} ({unrealizedPlPct.toFixed(2)}%)
                      </span>
                    </div>
                  </div>
                );
              })()}

              {/* Quick KPI Row */}
              {fund && (
                <div className="grid grid-cols-2 sm:grid-cols-6 gap-2.5 text-xs">
                  <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700/60">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('colLatestNav')}</div>
                    <div className="text-base font-bold font-mono text-slate-900 dark:text-white mt-0.5">
                      {formatNum(fund.latest_nav, 4)}
                    </div>
                    {fund.latest_nav_date && (
                      <div className="text-[10px] text-slate-400 font-mono">{fund.latest_nav_date}</div>
                    )}
                  </div>
                  <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700/60">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('colRet1d')}</div>
                    <div className={`text-base font-bold font-mono mt-0.5 ${getReturnColor(fund.return_1d)}`}>
                      {formatReturn(fund.return_1d)}
                    </div>
                  </div>
                  <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700/60">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('colRet1m')}</div>
                    <div className={`text-base font-bold font-mono mt-0.5 ${getReturnColor(fund.return_1m)}`}>
                      {formatReturn(fund.return_1m)}
                    </div>
                  </div>
                  <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700/60">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('colRetYtd')}</div>
                    <div className={`text-base font-bold font-mono mt-0.5 ${getReturnColor(fund.return_ytd)}`}>
                      {formatReturn(fund.return_ytd)}
                    </div>
                  </div>
                  <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700/60">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('colRet1y')}</div>
                    <div className={`text-base font-bold font-mono mt-0.5 ${getReturnColor(fund.return_1y)}`}>
                      {formatReturn(fund.return_1y)}
                    </div>
                  </div>
                  <div className="p-3 rounded-xl bg-slate-50 dark:bg-slate-800/60 border border-slate-200 dark:border-slate-700/60">
                    <div className="text-[11px] text-slate-500 dark:text-slate-400">{t('colTer')}</div>
                    <div className="text-base font-bold font-mono text-slate-900 dark:text-white mt-0.5">
                      {fund.total_expense_ratio != null ? `${fund.total_expense_ratio.toFixed(2)}%` : '-'}
                    </div>
                  </div>
                </div>
              )}

              {/* Interactive SVG NAV Chart */}
              <div className="p-4 rounded-2xl bg-slate-50/70 dark:bg-slate-950/60 border border-slate-200 dark:border-slate-800 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  {/* Range Pills */}
                  <div className="flex flex-wrap items-center gap-1 bg-white dark:bg-slate-900 p-1 rounded-xl border border-slate-200 dark:border-slate-800">
                    {RANGES.map((r) => (
                      <button
                        key={r}
                        type="button"
                        onClick={() => setRange(r)}
                        className={`px-2.5 py-1 rounded-lg text-xs font-bold transition cursor-pointer ${
                          range === r
                            ? 'bg-indigo-600 text-white shadow-xs'
                            : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
                        }`}
                      >
                        {r}
                      </button>
                    ))}
                  </div>

                  {/* Total Return Toggle + Period Summary */}
                  <div className="flex flex-wrap items-center gap-3">
                    {chartSeries && (
                      <span
                        className={`inline-flex items-center gap-1 text-xs font-bold font-mono px-2.5 py-1 rounded-lg ${
                          isPositivePeriod
                            ? 'bg-emerald-50 dark:bg-emerald-950/60 text-emerald-700 dark:text-emerald-300'
                            : 'bg-rose-50 dark:bg-rose-950/60 text-rose-700 dark:text-rose-300'
                        }`}
                      >
                        {isPositivePeriod ? (
                          <TrendingUp className="w-3.5 h-3.5" />
                        ) : (
                          <TrendingDown className="w-3.5 h-3.5" />
                        )}
                        <span>{t('periodReturnLabel')}</span>
                        <span>{formatReturn(chartSeries.periodPct)}</span>
                      </span>
                    )}

                    <label className="inline-flex items-center gap-2 text-xs font-semibold text-slate-700 dark:text-slate-300 cursor-pointer select-none">
                      <input
                        type="checkbox"
                        checked={showTotalReturn}
                        onChange={(e) => setShowTotalReturn(e.target.checked)}
                        className="w-4 h-4 rounded text-indigo-600 border-slate-300 focus:ring-indigo-500 cursor-pointer"
                      />
                      <span>{t('totalReturnToggle')}</span>
                    </label>
                  </div>
                </div>

                {/* Chart Body */}
                <div className="relative">
                  {chartSeries ? (
                    <>
                      {hoveredPoint && (
                        <div className="mb-2 px-3 py-1.5 rounded-xl bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700 shadow-sm inline-flex flex-wrap items-center gap-3 text-xs font-mono">
                          <span className="font-bold text-slate-900 dark:text-white">{hoveredPoint.date}</span>
                          <span className="text-slate-600 dark:text-slate-300">
                            {t('navPricePointLabel')}: <strong>{hoveredPoint.nav.toFixed(4)}</strong>
                          </span>
                          <span className="text-indigo-600 dark:text-indigo-400">
                            {t('totalReturnNavPointLabel')}:{' '}
                            <strong>{hoveredPoint.totalReturnNav.toFixed(4)}</strong>
                          </span>
                        </div>
                      )}

                      <svg
                        data-testid="nav-chart-svg"
                        viewBox={`0 0 ${chartSeries.width} ${chartSeries.height}`}
                        className="w-full h-56 overflow-visible select-none"
                        onMouseMove={(e) => {
                          const svg = e.currentTarget;
                          const ctm = typeof svg.getScreenCTM === 'function' ? svg.getScreenCTM() : null;
                          let relX: number;
                          if (ctm && ctm.a !== 0) {
                            relX = (e.clientX - ctm.e) / ctm.a;
                          } else {
                            const rect = svg.getBoundingClientRect();
                            relX = rect.width > 0 ? ((e.clientX - rect.left) / rect.width) * chartSeries.width : 0;
                          }
                          let nearestIdx = 0;
                          let bestDist = Infinity;
                          chartSeries.coords.forEach((c, idx) => {
                            const d = Math.abs(c.x - relX);
                            if (d < bestDist) {
                              bestDist = d;
                              nearestIdx = idx;
                            }
                          });
                          setHoverIdx(nearestIdx);
                        }}
                        onMouseLeave={() => setHoverIdx(null)}
                      >
                        <defs>
                          <linearGradient id="navAreaGrad" x1="0" y1="0" x2="0" y2="1">
                            <stop offset="0%" stopColor={strokeColor} stopOpacity="0.28" />
                            <stop offset="100%" stopColor={strokeColor} stopOpacity="0.02" />
                          </linearGradient>
                        </defs>

                        {/* Horizontal Gridlines & Y Labels */}
                        {[0, 0.5, 1].map((ratio) => {
                          const y = chartSeries.padTop + ratio * chartSeries.innerH;
                          const val =
                            chartSeries.maxVal - ratio * (chartSeries.maxVal - chartSeries.minVal);
                          return (
                            <g key={ratio}>
                              <line
                                x1={chartSeries.padLeft}
                                x2={chartSeries.width - chartSeries.padRight}
                                y1={y}
                                y2={y}
                                stroke="currentColor"
                                className="text-slate-200 dark:text-slate-800"
                                strokeDasharray="3 3"
                              />
                              <text
                                x={chartSeries.padLeft - 6}
                                y={y + 4}
                                textAnchor="end"
                                className="fill-slate-400 text-[10px] font-mono"
                              >
                                {val.toFixed(2)}
                              </text>
                            </g>
                          );
                        })}

                        {/* Area Fill & Line */}
                        <path d={chartSeries.areaPath} fill="url(#navAreaGrad)" />
                        <polyline
                          fill="none"
                          stroke={strokeColor}
                          strokeWidth="2.2"
                          strokeLinejoin="round"
                          strokeLinecap="round"
                          points={chartSeries.linePoints}
                        />

                        {/* X-axis Start / Mid / End Dates */}
                        {[
                          chartSeries.coords[0],
                          chartSeries.coords[Math.floor(chartSeries.coords.length / 2)],
                          chartSeries.coords[chartSeries.coords.length - 1],
                        ].map((pt, idx) => (
                          <text
                            key={`${pt.date}-${idx}`}
                            x={pt.x}
                            y={chartSeries.height - 6}
                            textAnchor={idx === 0 ? 'start' : idx === 2 ? 'end' : 'middle'}
                            className="fill-slate-400 text-[10px] font-mono"
                          >
                            {pt.date}
                          </text>
                        ))}

                        {/* Hover Crosshair & Dot */}
                        {hoveredPoint && (
                          <g>
                            <line
                              x1={hoveredPoint.x}
                              x2={hoveredPoint.x}
                              y1={chartSeries.padTop}
                              y2={chartSeries.padTop + chartSeries.innerH}
                              stroke="currentColor"
                              className="text-indigo-400/70"
                              strokeDasharray="3 3"
                            />
                            <circle
                              cx={hoveredPoint.x}
                              cy={hoveredPoint.y}
                              r="4.5"
                              fill={strokeColor}
                              stroke="#ffffff"
                              strokeWidth="2"
                            />
                          </g>
                        )}
                      </svg>
                    </>
                  ) : (
                    <div className="h-44 flex items-center justify-center text-xs text-slate-400 text-center px-4">
                      {t('noNavHistoryData')}
                    </div>
                  )}
                </div>
              </div>

              {/* Detail Sub-tabs */}
              <div className="space-y-3">
                <div className="flex flex-wrap border-b border-slate-200 dark:border-slate-800 gap-2 text-xs font-semibold">
                  <button
                    type="button"
                    onClick={() => setActiveTab('classes')}
                    className={`py-2.5 px-4 border-b-2 transition cursor-pointer flex items-center gap-1.5 ${
                      activeTab === 'classes'
                        ? 'border-indigo-600 text-indigo-600 dark:text-indigo-400'
                        : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
                    }`}
                  >
                    <Layers className="w-3.5 h-3.5" />
                    <span>{t('tabShareClasses', { n: detail?.share_classes?.length || 0 })}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => setActiveTab('peers')}
                    className={`py-2.5 px-4 border-b-2 transition cursor-pointer flex items-center gap-1.5 ${
                      activeTab === 'peers'
                        ? 'border-indigo-600 text-indigo-600 dark:text-indigo-400'
                        : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
                    }`}
                  >
                    <Building2 className="w-3.5 h-3.5" />
                    <span>{t('tabMasterPeers', { n: detail?.master_fund_peers?.length || 0 })}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => setActiveTab('dividends')}
                    className={`py-2.5 px-4 border-b-2 transition cursor-pointer flex items-center gap-1.5 ${
                      activeTab === 'dividends'
                        ? 'border-indigo-600 text-indigo-600 dark:text-indigo-400'
                        : 'border-transparent text-slate-500 hover:text-slate-800 dark:hover:text-slate-200'
                    }`}
                  >
                    <Coins className="w-3.5 h-3.5" />
                    <span>{t('tabDividendsFees')}</span>
                  </button>
                </div>

                {/* Tab 1: Share Classes */}
                {activeTab === 'classes' && (
                  <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-x-auto">
                    {!detail?.share_classes || detail.share_classes.length === 0 ? (
                      <div className="p-6 text-center text-xs text-slate-400">
                        {t('noShareClassesFound')}
                      </div>
                    ) : (
                      <table className="w-full text-left text-xs">
                        <thead className="bg-slate-50 dark:bg-slate-800/70 text-slate-500 dark:text-slate-400 font-semibold border-b border-slate-200 dark:border-slate-800">
                          <tr>
                            <th className="p-3">{t('colFundClass')}</th>
                            <th className="p-3">{t('filterFxAll')}</th>
                            <th className="p-3 text-right">{t('colLatestNav')}</th>
                            <th className="p-3 text-right">{t('colTer')}</th>
                            <th className="p-3 text-right">{t('colRet1y')}</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                          {detail.share_classes.map((sc) => {
                            const isCurrent =
                              sc.fund_class_name === (fund?.fund_class_name || activeClass);
                            return (
                              <tr
                                key={sc.fund_class_name}
                                onClick={() => setActiveClass(sc.fund_class_name)}
                                className={`cursor-pointer transition ${
                                  isCurrent
                                    ? 'bg-indigo-50/70 dark:bg-indigo-950/30'
                                    : 'hover:bg-slate-50 dark:hover:bg-slate-800/40'
                                }`}
                              >
                                <td className="p-3 font-bold text-slate-900 dark:text-white">
                                  <div className="flex items-center gap-2">
                                    <span>
                                      {sc.fund_class_name.toLowerCase() === 'main'
                                        ? fund?.proj_abbr_name || sc.fund_class_name
                                        : sc.fund_class_name}
                                    </span>
                                    {isCurrent && (
                                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-indigo-600 text-white">
                                        {t('currentClassBadge')}
                                      </span>
                                    )}
                                    {sc.is_held_by_user && (
                                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-emerald-100 dark:bg-emerald-950 text-emerald-700 dark:text-emerald-300">
                                        {t('heldBadge')}
                                      </span>
                                    )}
                                  </div>
                                </td>
                                <td className="p-3 text-slate-600 dark:text-slate-300">
                                  {sc.effective_fx_hedge || '-'}
                                </td>
                                <td className="p-3 text-right font-mono font-semibold text-slate-800 dark:text-slate-200">
                                  {formatNum(sc.latest_nav, 4)}
                                </td>
                                <td className="p-3 text-right font-mono text-slate-600 dark:text-slate-300">
                                  {sc.ter != null ? `${sc.ter.toFixed(2)}%` : '-'}
                                </td>
                                <td className={`p-3 text-right font-mono font-bold ${getReturnColor(sc.return_1y)}`}>
                                  {formatReturn(sc.return_1y)}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    )}
                  </div>
                )}

                {/* Tab 2: Master Fund Peers */}
                {activeTab === 'peers' && (
                  <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-x-auto">
                    {!detail?.master_fund_peers || detail.master_fund_peers.length === 0 ? (
                      <div className="p-6 text-center text-xs text-slate-400">
                        {t('noMasterPeersFound')}
                      </div>
                    ) : (
                      <table className="w-full text-left text-xs">
                        <thead className="bg-slate-50 dark:bg-slate-800/70 text-slate-500 dark:text-slate-400 font-semibold border-b border-slate-200 dark:border-slate-800">
                          <tr>
                            <th className="p-3">{t('colFundClass')}</th>
                            <th className="p-3">{t('colAmc')}</th>
                            <th className="p-3 text-right">{t('colLatestNav')}</th>
                            <th className="p-3 text-right">{t('colTer')}</th>
                            <th className="p-3 text-right">{t('colRet1y')}</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                          {detail.master_fund_peers.map((peer) => (
                            <tr
                              key={`${peer.proj_id}_${peer.fund_class_name}`}
                              onClick={() => {
                                setActiveProjId(peer.proj_id);
                                setActiveClass(peer.fund_class_name);
                              }}
                              className="cursor-pointer hover:bg-slate-50 dark:hover:bg-slate-800/40 transition"
                            >
                              <td className="p-3 font-bold text-indigo-600 dark:text-indigo-400">
                                {peer.fund_class_name || peer.proj_abbr_name || peer.proj_id}
                              </td>
                              <td className="p-3 text-slate-700 dark:text-slate-300">
                                {peer.amc_short || '-'}
                              </td>
                              <td className="p-3 text-right font-mono">
                                {formatNum(peer.latest_nav, 4)}
                              </td>
                              <td className="p-3 text-right font-mono">
                                {peer.ter != null ? `${peer.ter.toFixed(2)}%` : '-'}
                              </td>
                              <td className={`p-3 text-right font-mono font-bold ${getReturnColor(peer.return_1y)}`}>
                                {formatReturn(peer.return_1y)}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                )}

                {/* Tab 3: Dividends & Fees */}
                {activeTab === 'dividends' && (
                  <div className="space-y-4">
                    {/* Fees & Policy */}
                    {fund && (
                      <div className="p-4 rounded-xl bg-slate-50 dark:bg-slate-800/40 border border-slate-200 dark:border-slate-800 space-y-3">
                        <h4 className="text-xs font-bold text-slate-800 dark:text-slate-200">
                          {t('feesAndPolicyTitle')}
                        </h4>
                        <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5 text-xs">
                          <div className="p-2.5 rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700">
                            <div className="text-[11px] text-slate-500">{t('frontEndFeeLabel')}</div>
                            <div className="font-mono font-bold text-slate-900 dark:text-white mt-0.5">
                              {fund.front_end_fee != null ? `${fund.front_end_fee.toFixed(2)}%` : '-'}
                            </div>
                          </div>
                          <div className="p-2.5 rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700">
                            <div className="text-[11px] text-slate-500">{t('backEndFeeLabel')}</div>
                            <div className="font-mono font-bold text-slate-900 dark:text-white mt-0.5">
                              {fund.back_end_fee != null ? `${fund.back_end_fee.toFixed(2)}%` : '-'}
                            </div>
                          </div>
                          <div className="p-2.5 rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700">
                            <div className="text-[11px] text-slate-500">{t('mgmtFeeLabel')}</div>
                            <div className="font-mono font-bold text-slate-900 dark:text-white mt-0.5">
                              {fund.mgmt_fee != null ? `${fund.mgmt_fee.toFixed(2)}%` : '-'}
                            </div>
                          </div>
                          <div className="p-2.5 rounded-lg bg-white dark:bg-slate-900 border border-slate-200 dark:border-slate-700">
                            <div className="text-[11px] text-slate-500">{t('sd1yLabel')}</div>
                            <div className="font-mono font-bold text-slate-900 dark:text-white mt-0.5">
                              {fund.sd_1y != null ? `${fund.sd_1y.toFixed(2)}%` : '-'}
                            </div>
                          </div>
                        </div>

                        <div className="flex flex-wrap gap-4 text-[11px] text-slate-500 dark:text-slate-400">
                          {fund.inception_date && (
                            <span>
                              {t('inceptionDateLabel')}: <strong className="font-mono">{fund.inception_date}</strong>
                            </span>
                          )}
                          {fund.factsheet_as_of && (
                            <span>
                              {t('factsheetAsOfLabel')}: <strong className="font-mono">{fund.factsheet_as_of}</strong>
                            </span>
                          )}
                        </div>

                        <div className="text-xs text-slate-600 dark:text-slate-300 leading-relaxed">
                          <span className="font-semibold text-slate-800 dark:text-slate-200 block mb-1">
                            {t('investmentPolicyLabel')}
                          </span>
                          <p>{fund.policy_text || t('noPolicyText')}</p>
                        </div>
                      </div>
                    )}

                    {/* Dividend Payout Table */}
                    <div className="border border-slate-200 dark:border-slate-800 rounded-xl overflow-x-auto">
                      <div className="px-3.5 py-2.5 bg-slate-50 dark:bg-slate-800/60 border-b border-slate-200 dark:border-slate-800 text-xs font-bold text-slate-800 dark:text-slate-200">
                        {t('dividendHistoryTitle')}
                      </div>
                      {!detail?.dividends || detail.dividends.length === 0 ? (
                        <div className="p-6 text-center text-xs text-slate-400">
                          {t('noDividendsHistory')}
                        </div>
                      ) : (
                        <table className="w-full text-left text-xs">
                          <thead className="bg-slate-50/70 dark:bg-slate-900 text-slate-500 dark:text-slate-400 font-semibold border-b border-slate-200 dark:border-slate-800">
                            <tr>
                              <th className="p-3">{t('colBookCloseDate')}</th>
                              <th className="p-3">{t('colPaymentDate')}</th>
                              <th className="p-3 text-right">{t('colDividendPerUnit')}</th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                            {detail.dividends.map((d, idx) => (
                              <tr key={`${d.book_close_date}-${idx}`}>
                                <td className="p-3 font-mono text-slate-800 dark:text-slate-200">
                                  {d.book_close_date}
                                </td>
                                <td className="p-3 font-mono text-slate-500 dark:text-slate-400">
                                  {d.payment_date || '-'}
                                </td>
                                <td className="p-3 text-right font-mono font-bold text-emerald-600 dark:text-emerald-400">
                                  {formatNum(d.dividend_per_unit, 4)}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      )}
                    </div>
                  </div>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
