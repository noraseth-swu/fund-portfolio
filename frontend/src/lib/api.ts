import { registerTransactionTypeAliases } from './transactionMath';

export interface HoldingPosition {
  proj_id: string;
  fund_abbr: string;
  fund_name_th?: string;
  platform: string;
  total_units: string;
  avg_cost: string;
  total_cost: string;
  current_nav: string;
  nav_date?: string;
  asset_type?: 'FUND' | 'STOCK' | 'PVD';
  market_value: string;
  unrealized_pl: string;
  unrealized_pl_pct: string;
  realized_pl: string;
  total_dividend: string;
  currency?: string;
  price_foreign?: string;
  avg_cost_foreign?: string;
  exchange_rate?: string;
}

export interface PlatformSummary {
  platform: string;
  total_cost: string;
  market_value: string;
  unrealized_pl: string;
  unrealized_pl_pct: string;
  realized_pl: string;
  allocation_pct: string;
}

export interface PortfolioSummary {
  total_cost: string;
  market_value: string;
  total_unrealized_pl: string;
  total_unrealized_pl_pct: string;
  total_realized_pl: string;
  total_dividend: string;
  holdings: HoldingPosition[];
  platforms: Record<string, PlatformSummary>;
}

export interface Transaction {
  id: string;
  proj_id: string;
  fund_abbr?: string;
  platform: string;
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  total_amount: string;
  fee: string;
  note?: string;
}

export interface FundSearchResult {
  proj_id: string;
  proj_abbr_name?: string;
  proj_name_th?: string;
  proj_name_en?: string;
  last_nav?: string;
  last_nav_date?: string;
}

export interface BrokerItem {
  code: string;
  name_th: string;
  name_en: string;
  category: string;
}

const API_BASE = '/api';

let tokenGetter: (() => Promise<string | null>) | null = null;

export function setTokenGetter(fn: () => Promise<string | null>) {
  tokenGetter = fn;
}

async function authFetch(url: string, init?: RequestInit): Promise<Response> {
  const headers = new Headers(init?.headers);
  if (tokenGetter) {
    try {
      const token = await tokenGetter();
      if (token) {
        headers.set('Authorization', `Bearer ${token}`);
      }
    } catch (e) {
      console.warn('Could not get Clerk auth token:', e);
    }
  }
  return fetch(url, { ...init, headers });
}

export async function getPortfolio(): Promise<PortfolioSummary> {
  const res = await authFetch(`${API_BASE}/portfolio`);
  if (!res.ok) throw new Error('Failed to fetch portfolio summary');
  return res.json();
}

export async function getTransactions(): Promise<Transaction[]> {
  const res = await authFetch(`${API_BASE}/transactions`);
  if (!res.ok) throw new Error('Failed to fetch transactions');
  return res.json();
}

export async function createTransaction(payload: {
  proj_id: string;
  fund_abbr?: string;
  platform: string;
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  total_amount?: string;
  fee?: string;
  note?: string;
  allow_duplicate?: boolean;
}): Promise<{ success: boolean; inserted: boolean; transaction: Transaction }> {
  const res = await authFetch(`${API_BASE}/transactions`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const err = new Error(
      res.status === 409 ? 'Duplicate transaction detected' : 'Failed to create transaction'
    ) as Error & { status?: number; isDuplicate?: boolean };
    err.status = res.status;
    err.isDuplicate = res.status === 409;
    throw err;
  }
  return res.json();
}

export async function createTransactionsBatch(payloads: Array<{
  proj_id: string;
  fund_abbr?: string;
  platform: string;
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  fee?: string;
  note?: string;
}>): Promise<{ success: boolean; inserted_count: number; skipped_count: number }> {
  const res = await authFetch(`${API_BASE}/transactions/batch`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payloads),
  });
  if (!res.ok) throw new Error('Failed to batch import transactions');
  return res.json();
}

export async function updateTransaction(id: string, payload: {
  proj_id: string;
  fund_abbr?: string;
  platform: string;
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  total_amount?: string;
  fee?: string;
  note?: string;
}): Promise<{ success: boolean; message: string; transaction: Transaction }> {
  const res = await authFetch(`${API_BASE}/transactions/${id}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) throw new Error('Failed to update transaction');
  return res.json();
}

export async function deleteTransaction(id: string): Promise<boolean> {
  const res = await authFetch(`${API_BASE}/transactions/${id}`, {
    method: 'DELETE',
  });
  if (!res.ok) throw new Error('Failed to delete transaction');
  return true;
}

export async function bulkDeleteTransactions(ids: string[]): Promise<{ success: boolean; deleted_count: number }> {
  const res = await authFetch(`${API_BASE}/transactions/bulk-delete`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ids }),
  });
  if (!res.ok) throw new Error('Failed to bulk delete transactions');
  return res.json();
}

export async function searchFunds(q: string): Promise<FundSearchResult[]> {
  const res = await authFetch(`${API_BASE}/funds/search?q=${encodeURIComponent(q)}&limit=15`);
  if (!res.ok) throw new Error('Failed to search funds');
  return res.json();
}

export async function getBrokers(): Promise<BrokerItem[]> {
  const res = await authFetch(`${API_BASE}/brokers`);
  if (!res.ok) throw new Error('Failed to fetch brokers');
  return res.json();
}

export async function triggerNavSync(): Promise<{ success: boolean; updated_funds_count: number; latest_nav_date?: string }> {
  const res = await authFetch(`${API_BASE}/funds/sync`, {
    method: 'POST',
  });
  if (!res.ok) throw new Error('Failed to sync NAV');
  return res.json();
}

export interface TokenUsage {
  prompt_tokens: number;
  candidates_tokens: number;
  thoughts_tokens?: number;
  total_tokens: number;
}

export interface ParsedAiTransaction {
  trans_date: string;
  platform: string;
  fund_abbr: string;
  trans_type: string;
  units: number;
  unit_price: number;
  fee: number;
  note?: string;
}

export async function parseStatementAi(payload: {
  pdf_base64?: string;
  text?: string;
}): Promise<{
  success: boolean;
  count: number;
  transactions: ParsedAiTransaction[];
  usage?: TokenUsage;
  parser_mode?: string;
}> {
  const res = await authFetch(`${API_BASE}/parse/statement`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to parse statement');
  }
  return res.json();
}

export interface ReconcileSummary {
  total_in_statement: number;
  matched_count: number;
  missing_count: number;
  dividend_count: number;
  cancelled_skipped_count: number;
  ending_balance_checks_count: number;
  ending_balance_mismatches_count: number;
}

export interface ReconciledRow {
  trans_date: string;
  platform: string;
  fund_abbr: string;
  resolved_proj_id?: string | null;
  resolved_fund_abbr: string;
  trans_type: string;
  units: number;
  unit_price: number;
  total_amount: number;
  fee: number;
  note: string;
  status: 'MATCHED' | 'MISSING' | 'DIVIDEND' | 'CANCELLED';
  matched_transaction_id?: string | null;
}

export interface EndingBalanceComparison {
  platform: string;
  fund_abbr: string;
  resolved_proj_id?: string | null;
  as_of_date: string;
  statement_units: number;
  system_units: number;
  diff_units: number;
  is_matched: boolean;
}

export interface ReconcileStatementResponse {
  success: boolean;
  parser_mode: string;
  summary: ReconcileSummary;
  rows: ReconciledRow[];
  ending_balances: EndingBalanceComparison[];
}

export async function reconcileStatement(payload: {
  text?: string;
  transactions?: Array<{
    trans_date: string;
    platform: string;
    fund_abbr: string;
    trans_type: string;
    units: number;
    unit_price: number;
    total_amount: number;
    fee: number;
    note: string;
    is_cancelled?: boolean;
  }>;
}): Promise<ReconcileStatementResponse> {
  const res = await authFetch(`${API_BASE}/transactions/reconcile-statement`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const err = await res.text();
    const error = new Error(err || 'Failed to reconcile statement') as Error & { status?: number };
    error.status = res.status;
    throw error;
  }
  return res.json();
}

export interface UserSettings {
  user_id: string;
  gmail_account?: string;
  gmail_app_password?: string;
  dob_day?: string;
  dob_month?: string;
  dob_year_ce?: string;
  dob_year_be?: string;
  national_id_last5?: string;
  custom_pdf_passwords?: string;
  auto_sync_enabled: boolean;
  last_sync_at?: string;
}

export interface EmailTestResult {
  success: boolean;
  message?: string;
  inbox_messages?: number;
  error?: string;
}

export interface EmailSyncResult {
  success: boolean;
  emails_scanned: number;
  attachments_found: number;
  transactions_extracted: number;
  transactions_inserted: number;
  transactions_skipped: number;
  tokens_used?: TokenUsage;
  details: string[];
  error?: string;
}

export async function getUserSettings(): Promise<UserSettings> {
  const res = await authFetch(`${API_BASE}/settings/profile`);
  if (!res.ok) throw new Error('Failed to fetch user settings');
  return res.json();
}

export async function updateUserSettings(settings: Partial<UserSettings>): Promise<UserSettings> {
  const res = await authFetch(`${API_BASE}/settings/profile`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(settings),
  });
  if (!res.ok) throw new Error('Failed to update user settings');
  return res.json();
}

export async function testEmailConnection(payload?: {
  gmail_account?: string;
  gmail_app_password?: string;
}): Promise<EmailTestResult> {
  const res = await authFetch(`${API_BASE}/email/test-connection`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload || {}),
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to test email connection');
  }
  return res.json();
}

export interface EmailSyncProgress {
  is_running: boolean;
  completed?: boolean;
  cancelled?: boolean;
  failed?: boolean;
  error_message?: string;
  user_id?: string;
  broker?: string;
  broker_index?: number;
  total_brokers?: number;
  email_index?: number;
  total_emails?: number;
  current_subject?: string;
  current_attachment?: string;
  emails_scanned?: number;
  attachments_found?: number;
  transactions_inserted?: number;
  transactions_skipped?: number;
  new_tx_count?: number;
  skipped_tx_count?: number;
  tokens_used?: {
    prompt_tokens: number;
    candidates_tokens: number;
    total_tokens: number;
  };
  status_text?: string;
  recent_logs?: string[];
  log_tail?: string[];
  result?: EmailSyncResult;
  error?: string;
}

export async function startEmailSync(): Promise<{ started: boolean; pid?: number; already_running?: boolean; message?: string }> {
  const res = await authFetch(`${API_BASE}/email/sync/start`, {
    method: 'POST',
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to start email sync');
  }
  return res.json();
}

export async function getEmailSyncStatus(): Promise<EmailSyncProgress> {
  const res = await authFetch(`${API_BASE}/email/sync/status`, {
    method: 'GET',
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to get email sync status');
  }
  return res.json();
}

export async function cancelEmailSync(): Promise<{ cancelled: boolean; message?: string }> {
  const res = await authFetch(`${API_BASE}/email/sync/cancel`, {
    method: 'POST',
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to cancel email sync');
  }
  return res.json();
}

export async function syncEmailStatements(): Promise<EmailSyncResult> {
  const res = await authFetch(`${API_BASE}/email/sync`, {
    method: 'POST',
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to sync emails');
  }
  return res.json();
}

export interface SyncCacheStats {
  total_emails: number;
  by_broker: Record<string, number>;
  total_attachments: number;
  pending_count: number;
}

export interface CachedEmailItem {
  message_id: string;
  broker: string;
  subject: string;
  email_date: string;
  tx_count: number;
  created_at?: string;
}

export interface ResetSyncCachePayload {
  broker?: string;
  clear_attachments?: boolean;
  clear_pending?: boolean;
}

export async function getSyncCacheStats(): Promise<SyncCacheStats> {
  const res = await authFetch(`${API_BASE}/email/sync/cache/stats`);
  if (!res.ok) throw new Error('Failed to fetch sync cache stats');
  return res.json();
}

export async function resetSyncCache(payload: ResetSyncCachePayload): Promise<{
  success: boolean;
  deleted_emails: number;
  deleted_attachments: number;
  deleted_pending: number;
}> {
  const res = await authFetch(`${API_BASE}/email/sync/cache/reset`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) throw new Error('Failed to reset sync cache');
  return res.json();
}

export async function listCachedEmails(broker?: string, limit = 100): Promise<CachedEmailItem[]> {
  const url = `${API_BASE}/email/sync/cache/list?${broker ? `broker=${encodeURIComponent(broker)}&` : ''}limit=${limit}`;
  const res = await authFetch(url);
  if (!res.ok) throw new Error('Failed to list cached emails');
  return res.json();
}

export async function deleteCachedEmail(messageId: string): Promise<{ deleted: boolean }> {
  const res = await authFetch(`${API_BASE}/email/sync/cache/${encodeURIComponent(messageId)}`, {
    method: 'DELETE',
  });
  if (!res.ok) throw new Error('Failed to delete cached email');
  return res.json();
}

export interface EmailBrokerConfig {
  key: string;
  name: string;
  enabled: boolean;
  sender_emails: string[];
  subject_includes: string[];
  subject_excludes: string[];
  extraction_type: string;
  password_patterns: string[];
  ai_prompt_variant: string;
}

export async function getEmailBrokerConfigs(): Promise<EmailBrokerConfig[]> {
  const res = await authFetch(`${API_BASE}/email/sync/brokers`);
  if (!res.ok) throw new Error('Failed to fetch broker configs');
  return res.json();
}

export async function updateEmailBrokerConfigs(configs: EmailBrokerConfig[]): Promise<EmailBrokerConfig[]> {
  const res = await authFetch(`${API_BASE}/email/sync/brokers`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(configs),
  });
  if (!res.ok) throw new Error('Failed to update broker configs');
  return res.json();
}

export async function resetEmailBrokerConfigs(): Promise<EmailBrokerConfig[]> {
  const res = await authFetch(`${API_BASE}/email/sync/brokers/reset`, {
    method: 'POST',
  });
  if (!res.ok) throw new Error('Failed to reset broker configs');
  return res.json();
}

// ==========================================
// Staged Import (Review Before Commit) APIs
// ==========================================

export interface FundSuggestion {
  proj_id: string;
  fund_abbr: string;
  fund_name_th?: string;
  fund_name_en?: string;
  last_nav?: string;
}

export interface PendingTransaction {
  id: string;
  sync_batch_id: string;
  source_file?: string;
  source_email?: string;
  platform: string;
  raw_fund_name: string;
  proj_id?: string;
  fund_abbr?: string;
  fund_name_th?: string;
  fund_name_en?: string;
  match_confidence: 'EXACT' | 'FUZZY' | 'NONE';
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  nav_source: string;
  total_amount: string;
  fee: string;
  note?: string;
  status: string;
  suggestions?: FundSuggestion[];
  candidate_classes?: string[];
  created_at?: string;
}

export interface NavByDateResult {
  nav: string;
  nav_date: string;
  nav_source: string;
  is_exact_date: boolean;
}

export async function getPendingTransactions(status = 'PENDING'): Promise<PendingTransaction[]> {
  const res = await authFetch(`${API_BASE}/transactions/pending?status=${encodeURIComponent(status)}`, {
    method: 'GET',
  });
  if (!res.ok) {
    throw new Error('Failed to load pending transactions');
  }
  return res.json();
}

export async function getNavByDate(projId: string, date: string, fundAbbr?: string): Promise<NavByDateResult> {
  let url = `${API_BASE}/nav/by-date?proj_id=${encodeURIComponent(projId)}&date=${encodeURIComponent(date)}`;
  if (fundAbbr) {
    url += `&fund_abbr=${encodeURIComponent(fundAbbr)}`;
  }
  const res = await authFetch(url, {
    method: 'GET',
  });
  if (!res.ok) {
    throw new Error('Failed to get NAV by date');
  }
  return res.json();
}

export async function getNavDatesForMonth(
  projId: string,
  month: string,
  fundAbbr?: string
): Promise<{
  proj_id: string;
  month: string;
  nav_dates: Record<string, string>;
}> {
  let url = `${API_BASE}/nav/month-dates?proj_id=${encodeURIComponent(projId)}&month=${encodeURIComponent(month)}`;
  if (fundAbbr) {
    url += `&fund_abbr=${encodeURIComponent(fundAbbr)}`;
  }
  const res = await authFetch(url, {
    method: 'GET',
  });
  if (!res.ok) {
    throw new Error('Failed to get NAV dates for month');
  }
  return res.json();
}

export async function updatePendingTransaction(id: string, patch: Partial<PendingTransaction>): Promise<void> {
  const res = await authFetch(`${API_BASE}/transactions/pending/${encodeURIComponent(id)}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(patch),
  });
  if (!res.ok) {
    throw new Error('Failed to update pending transaction');
  }
}

export async function deletePendingTransaction(id: string): Promise<void> {
  const res = await authFetch(`${API_BASE}/transactions/pending/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
  if (!res.ok) {
    throw new Error('Failed to delete pending transaction');
  }
}

export async function batchDeletePending(ids: string[]): Promise<{ count: number }> {
  const res = await authFetch(`${API_BASE}/transactions/pending/batch-delete`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ids }),
  });
  if (!res.ok) {
    throw new Error('Failed to batch delete pending transactions');
  }
  return res.json();
}

export class CommitPendingValidationError extends Error {
  invalidIds: string[];

  constructor(message: string, invalidIds: string[]) {
    super(message);
    this.name = 'CommitPendingValidationError';
    this.invalidIds = invalidIds;
  }
}

export async function commitPendingTransactions(payload: { ids?: string[]; all?: boolean }): Promise<{ count: number }> {
  const res = await authFetch(`${API_BASE}/transactions/pending/commit`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    let body: any = null;
    try {
      body = await res.json();
    } catch {
      body = null;
    }
    if (res.status === 400 && Array.isArray(body?.invalid_ids) && body.invalid_ids.length > 0) {
      throw new CommitPendingValidationError(
        body.error || 'Invalid transaction type in pending rows',
        body.invalid_ids
      );
    }
    throw new Error(body?.error || 'Failed to commit pending transactions');
  }
  return res.json();
}

export async function createPendingTransaction(payload: {
  platform: string;
  raw_fund_name: string;
  proj_id?: string;
  fund_abbr?: string;
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  total_amount?: string;
  fee?: string;
  note?: string;
}): Promise<{ id: string }> {
  const res = await authFetch(`${API_BASE}/transactions/pending`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    throw new Error('Failed to create pending transaction');
  }
  return res.json();
}

export async function createPendingTransactionsBatch(payloads: Array<{
  platform: string;
  raw_fund_name: string;
  proj_id?: string;
  fund_abbr?: string;
  trans_type: string;
  trans_date: string;
  units: string;
  unit_price: string;
  total_amount?: string;
  fee?: string;
  note?: string;
  sync_batch_id?: string;
  source_file?: string;
}>): Promise<{ inserted_count: number; status: string }> {
  const res = await authFetch(`${API_BASE}/transactions/pending/batch`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payloads),
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(err || 'Failed to create pending transactions batch');
  }
  return res.json();
}

// ==========================================
// Thai Fund NAV Board & Market Explorer APIs (Milestone 37.4)
// ==========================================

export interface ConcentrationAlert {
  master_fund_group_id?: string;
  master_fund_name: string;
  held_funds: string[];
}

export interface MarketFundItem {
  proj_id: string;
  fund_class_name: string;
  proj_abbr_name?: string;
  proj_name_th?: string;
  proj_name_en?: string;
  amc_short?: string;
  amc_name_th?: string;
  category?: string;
  theme?: string;
  region?: string;
  master_fund_name?: string;
  master_fund_group_id?: string;
  master_country?: string;
  fx_policy?: string;
  effective_fx_hedge?: string;
  style?: string;
  risk_level?: number | string | null;
  dividend_policy?: string;
  latest_nav?: number | string | null;
  latest_nav_date?: string | null;
  return_1d?: number | null;
  return_1w?: number | null;
  return_1m?: number | null;
  return_3m?: number | null;
  return_6m?: number | null;
  return_ytd?: number | null;
  return_1y?: number | null;
  return_3y?: number | null;
  return_5y?: number | null;
  sd_1y?: number | null;
  net_asset?: number | null;
  total_expense_ratio?: number | null;
  front_end_fee?: number | null;
  back_end_fee?: number | null;
  mgmt_fee?: number | null;
  factsheet_url?: string | null;
  sec_url?: string | null;
  is_held_by_user?: boolean;
}

export interface MarketFundsFacets {
  categories: string[];
  themes: string[];
  regions: string[];
  amcs: string[];
  fx_hedges?: string[];
}

export interface MarketFundsResponse {
  items: MarketFundItem[];
  total: number;
  page: number;
  page_size: number;
  facets: MarketFundsFacets;
  concentration_alerts: ConcentrationAlert[];
  last_market_sync?: string | null;
}

export interface MarketFundsQueryParams {
  q?: string;
  category?: string;
  theme?: string;
  region?: string;
  amc?: string;
  fx_hedge?: string;
  tax_type?: 'ALL' | 'SSF' | 'RMF' | 'THAIESG';
  dividend_only?: boolean;
  held_only?: boolean;
  sort_by?: string;
  sort_dir?: 'asc' | 'desc';
  page?: number;
  page_size?: number;
}

export interface MarketFundNavPoint {
  nav_date: string;
  nav: number | string;
  total_return_nav?: number | string | null;
}

export interface MarketDividendItem {
  book_close_date: string;
  payment_date?: string | null;
  dividend_per_unit: number | string;
}

export interface MarketShareClassItem {
  proj_id?: string;
  fund_class_name: string;
  proj_abbr_name?: string;
  latest_nav?: number | string | null;
  latest_nav_date?: string | null;
  ter?: number | null;
  return_1y?: number | null;
  return_ytd?: number | null;
  effective_fx_hedge?: string | null;
  tax_type?: string | null;
  is_held_by_user?: boolean;
}

export interface MarketMasterPeerItem {
  proj_id: string;
  fund_class_name: string;
  proj_abbr_name?: string;
  amc_short?: string;
  latest_nav?: number | string | null;
  ter?: number | null;
  return_1y?: number | null;
  return_ytd?: number | null;
  effective_fx_hedge?: string | null;
  is_held_by_user?: boolean;
}

export interface MarketFundDetailResponse {
  fund: MarketFundItem & {
    policy_text?: string | null;
    inception_date?: string | null;
    benchmark_ytd?: number | null;
    benchmark_1y?: number | null;
    factsheet_as_of?: string | null;
  };
  share_classes: MarketShareClassItem[];
  nav_history: MarketFundNavPoint[];
  dividends: MarketDividendItem[];
  master_fund_peers: MarketMasterPeerItem[];
  user_holding?: {
    units: string;
    avg_cost: string;
    market_value_thb: string;
  } | null;
}

export interface MarketSyncResult {
  funds_synced: number;
  metadata_rows: number;
  dividends_synced: number;
  nav_rows_synced: number;
  synced_at: string;
}

export interface MarketBackfillStatus {
  is_running: boolean;
  completed?: boolean;
  range?: '1Y' | '3Y' | 'ALL' | string;
  total_days?: number;
  completed_days?: number;
  records_inserted?: number;
  current_date?: string | null;
  error?: string | null;
}

export async function getMarketFunds(params: MarketFundsQueryParams = {}): Promise<MarketFundsResponse> {
  const qs = new URLSearchParams();
  if (params.q) qs.set('q', params.q);
  if (params.category) qs.set('category', params.category);
  if (params.theme) qs.set('theme', params.theme);
  if (params.region) qs.set('region', params.region);
  if (params.amc) qs.set('amc', params.amc);
  if (params.fx_hedge) qs.set('fx_hedge', params.fx_hedge);
  if (params.tax_type && params.tax_type !== 'ALL') qs.set('tax_type', params.tax_type);
  if (params.dividend_only) qs.set('dividend_only', 'true');
  if (params.held_only) qs.set('held_only', 'true');
  if (params.sort_by) qs.set('sort_by', params.sort_by);
  if (params.sort_dir) qs.set('sort_dir', params.sort_dir);
  if (params.page) qs.set('page', String(params.page));
  if (params.page_size) qs.set('page_size', String(params.page_size));

  const queryStr = qs.toString();
  const res = await authFetch(`${API_BASE}/market/funds${queryStr ? `?${queryStr}` : ''}`);
  if (!res.ok) throw new Error('Failed to fetch market funds');
  return res.json();
}

export async function getMarketFundDetail(
  projId: string,
  params?: { class?: string; range?: string }
): Promise<MarketFundDetailResponse> {
  const qs = new URLSearchParams();
  if (params?.class) qs.set('class', params.class);
  if (params?.range) qs.set('range', params.range);
  const queryStr = qs.toString();
  const res = await authFetch(
    `${API_BASE}/market/funds/${encodeURIComponent(projId)}${queryStr ? `?${queryStr}` : ''}`
  );
  if (!res.ok) throw new Error('Failed to fetch market fund detail');
  return res.json();
}

export async function triggerMarketSync(): Promise<MarketSyncResult> {
  const res = await authFetch(`${API_BASE}/market/sync`, { method: 'POST' });
  if (!res.ok) throw new Error('Failed to sync market funds');
  return res.json();
}

export async function startMarketBackfill(
  range: '1Y' | '3Y' | 'ALL'
): Promise<MarketBackfillStatus> {
  const res = await authFetch(`${API_BASE}/market/backfill`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ range }),
  });
  if (!res.ok) throw new Error('Failed to start market backfill');
  return res.json();
}

export async function getMarketBackfillStatus(): Promise<MarketBackfillStatus> {
  const res = await authFetch(`${API_BASE}/market/backfill/status`);
  if (!res.ok) throw new Error('Failed to fetch market backfill status');
  return res.json();
}

export interface MarketCoverageAmcStat {
  amc_short: string;
  fund_count: number;
}

export interface MarketSyncCoverageReport {
  total_master_funds: number;
  total_share_classes: number;
  funds_with_nav: number;
  total_nav_records: number;
  min_nav_date?: string | null;
  max_nav_date?: string | null;
  last_market_sync?: string | null;
  backfill_total_funds: number;
  backfill_completed_funds: number;
  backfill_pending_funds: number;
  backfill_failed_funds: number;
  top_amcs: MarketCoverageAmcStat[];
}

export async function getMarketSyncCoverage(): Promise<MarketSyncCoverageReport> {
  const res = await authFetch(`${API_BASE}/market/coverage`);
  if (!res.ok) throw new Error('Failed to fetch market coverage report');
  return res.json();
}

export interface PayrollLineItem {
  label: string;
  category: string;
  amount: number;
}

export interface PayrollRecord {
  id: string;
  user_id: string;
  tax_year: number;
  pay_month: string;
  employer_name?: string | null;
  gross_salary: number;
  bonus: number;
  other_income: number;
  tax_withheld: number;
  social_security: number;
  pvd_employee: number;
  pvd_employer: number;
  other_deductions: number;
  net_pay: number;
  line_items_json?: string | null;
  source_type: string;
  note?: string | null;
  updated_at?: string | null;
}

export interface ParsedPayrollDraft {
  pay_month: string;
  employer_name?: string | null;
  gross_salary: number;
  bonus: number;
  other_income: number;
  tax_withheld: number;
  social_security: number;
  pvd_employee: number;
  pvd_employer: number;
  other_deductions: number;
  net_pay: number;
  line_items?: PayrollLineItem[];
}

export interface TaxProfile {
  user_id: string;
  tax_year: number;
  income_40_2: number;
  tax_withheld_40_2: number;
  personal_allowance: number;
  spouse_allowance: number;
  child_allowance: number;
  parent_allowance: number;
  disabled_allowance: number;
  parent_health_insurance: number;
  life_insurance: number;
  health_insurance: number;
  pension_insurance: number;
  home_loan_interest: number;
  political_party_donation: number;
  easy_e_receipt: number;
  domestic_travel_allowance: number;
  donation_general: number;
  donation_education_2x: number;
  other_deduction: number;
  nsf_contribution: number;
  pregnancy_childbirth: number;
  social_enterprise: number;
  thai_esgx: number;
  home_construction: number;
  art_purchase: number;
  annualize_projection: boolean;
}

export interface TaxBracketStep {
  min_income: number;
  max_income?: number | null;
  rate_percent: number;
  taxable_in_bracket: number;
  tax_in_bracket: number;
}

export interface TaxCalculationResult {
  income_40_1_gross: number;
  pvd_exempt_over_10k: number;
  income_40_2: number;
  assessable_income_after_pvd: number;
  standard_expense_deduction: number;
  income_after_expense: number;
  pvd_allowance_up_to_10k: number;
  sso_used?: number;
  personal_and_other_allowances: number;
  portfolio_tax_fund_deduction: number;
  total_allowances: number;
  income_before_donation?: number;
  donation_edu_2x_used?: number;
  donation_general_used?: number;
  donation_deduction: number;
  net_taxable_income: number;
  marginal_rate_percent: number;
  calculated_tax: number;
  min_tax_40_2: number;
  tax_payable: number;
  total_tax_withheld: number;
  net_tax_due_or_refund: number;
  brackets: TaxBracketStep[];
}

export interface TaxQuotaSummary {
  rmf_max_quota: number;
  rmf_used: number;
  rmf_remaining: number;
  thai_esg_max_quota: number;
  thai_esg_used: number;
  thai_esg_remaining: number;
  retirement_bucket_cap: number;
  retirement_bucket_used: number;
  retirement_bucket_remaining: number;
}

export interface PayrollYtdTotals {
  gross_salary: number;
  bonus: number;
  other_income: number;
  total_income_40_1: number;
  tax_withheld: number;
  social_security: number;
  pvd_employee: number;
  pvd_employer: number;
  other_deductions: number;
  net_pay: number;
}

export interface TaxYearRules {
  tax_year: number;
  sso_max: number;
  ssf_enabled: boolean;
  ssf_max: number;
  thai_esg_max: number;
  thai_esgx_enabled: boolean;
  thai_esgx_max?: number;
  easy_e_receipt_enabled: boolean;
  easy_e_receipt_max: number;
  domestic_travel_enabled: boolean;
  domestic_travel_max: number;
  home_construction_enabled: boolean;
  home_construction_max: number;
  art_purchase_enabled: boolean;
  art_purchase_max: number;
}

export interface TaxSummaryResponse {
  tax_year: number;
  months_recorded: number;
  is_projected: boolean;
  projected_months_added?: number;
  expected_bonus?: number;
  rules?: TaxYearRules;
  payroll_totals: PayrollYtdTotals;
  profile: TaxProfile;
  portfolio_purchases: { rmf_amount: number; thai_esg_amount: number; ssf_amount: number };
  income_tax_baseline: TaxCalculationResult;
  with_portfolio: TaxCalculationResult;
  quotas: TaxQuotaSummary;
}

export async function parsePayrollSlip(payload: {
  text?: string;
  pdf_base64?: string;
  image_base64?: string;
  mime_type?: string;
}): Promise<{ success: boolean; draft: ParsedPayrollDraft; usage?: TokenUsage }> {
  const res = await authFetch(`${API_BASE}/payroll/parse`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const err = await res.text();
    if (err.trim().startsWith('<')) {
      throw new Error(
        `Server gateway error (${res.status}) — backend may be restarting or unreachable. Please try again.`
      );
    }
    throw new Error(err || 'Failed to parse payroll slip');
  }
  return res.json();
}

export async function getPayrollRecords(year: number): Promise<{
  tax_year: number;
  records: PayrollRecord[];
  totals: PayrollYtdTotals;
}> {
  const res = await authFetch(`${API_BASE}/payroll/records?year=${year}`);
  if (!res.ok) throw new Error('Failed to fetch payroll records');
  return res.json();
}

export async function upsertPayrollRecord(payload: {
  pay_month: string;
  employer_name?: string | null;
  gross_salary: number;
  bonus: number;
  other_income: number;
  tax_withheld: number;
  social_security: number;
  pvd_employee: number;
  pvd_employer: number;
  other_deductions: number;
  net_pay: number;
  line_items?: PayrollLineItem[];
  source_type?: string;
  note?: string | null;
}): Promise<{ success: boolean; pay_month: string }> {
  const res = await authFetch(`${API_BASE}/payroll/records`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) throw new Error('Failed to save payroll record');
  return res.json();
}

export async function updatePayrollRecord(
  id: string,
  payload: Parameters<typeof upsertPayrollRecord>[0]
): Promise<{ success: boolean; id: string; pay_month: string }> {
  const res = await authFetch(`${API_BASE}/payroll/records/${id}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  if (!res.ok) {
    const errText = await res.text().catch(() => '');
    const err = new Error(errText || 'Failed to update payroll record') as Error & { status?: number };
    err.status = res.status;
    throw err;
  }
  return res.json();
}

export async function deletePayrollRecord(id: string): Promise<{ success: boolean }> {
  const res = await authFetch(`${API_BASE}/payroll/records/${id}`, {
    method: 'DELETE',
  });
  if (!res.ok) throw new Error('Failed to delete payroll record');
  return res.json();
}

export async function getTaxSummary(
  year: number,
  options?: { project?: boolean; expectedBonus?: number }
): Promise<TaxSummaryResponse> {
  const params = new URLSearchParams({ year: String(year) });
  if (typeof options?.project === 'boolean') params.set('project', String(options.project));
  if (options?.expectedBonus && options.expectedBonus > 0) {
    params.set('expected_bonus', String(options.expectedBonus));
  }
  const res = await authFetch(`${API_BASE}/tax/summary?${params.toString()}`);
  if (!res.ok) throw new Error('Failed to load tax summary');
  return res.json();
}

export async function updateTaxProfile(
  year: number,
  profile: Omit<TaxProfile, 'user_id' | 'tax_year'>
): Promise<{ success: boolean; tax_year: number }> {
  const res = await authFetch(`${API_BASE}/tax/profile/${year}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(profile),
  });
  if (!res.ok) throw new Error('Failed to update tax profile');
  return res.json();
}

export async function syncTransactionTypeAliases(): Promise<void> {
  if (typeof fetch !== 'function') return;
  try {
    const res = await fetch(`${API_BASE}/transaction-types`);
    if (!res.ok) return;
    const data = await res.json();
    registerTransactionTypeAliases(data);
  } catch {
    // Keep built-in fallback synonym map if offline
  }
}
