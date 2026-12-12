import { apiRequest, requireApiMode } from "@/lib/api/client";

export type JournalSessionWindowPreference = { timezone:string; start:string; end:string };
export type JournalSessionPreferences = {
  display_timezone:string;
  session_windows:{
    asia:JournalSessionWindowPreference;
    london:JournalSessionWindowPreference;
    new_york:JournalSessionWindowPreference;
  };
};

export type JournalAnalyticsSavedView = {
  id: string;
  name: string;
  journal_account_id: string | null;
  filters: { fromDate?: string; toDate?: string; datePreset?: string; symbolFilter?: string; setupFilter?: string };
  updated_at: string;
};

export type JournalAccount = {
  id: string; name: string; broker?: string | null; account_type: string;
  currency: string; initial_balance: string; archived?: boolean; linked_trading_account_id?: string | null;
};
export type JournalSetup = {
  id: string; name: string; description?: string | null; rules_json: Record<string, unknown>; archived?: boolean;
};
export type JournalPortfolioAccount = { account_id:string; name:string; currency:string; initial_balance:string; realized_net_pnl:string|null; net_cash_movements:string; journal_equity:string|null; unconverted_trade_count:number; trade_count:number; linked_trading_account_id:string|null; };
export type JournalCashEntry = {
  id:string; entry_type:"deposit"|"withdrawal"|"adjustment"|"reversal"; amount:string;
  signed_amount:string; currency:string; description?:string|null; idempotency_key:string;
  reverses_entry_id?:string|null; created_at:string;
};
export type JournalExposureReport = {
  reporting_currency:string; coverage_complete:boolean; valued_positions:number; unvalued_positions:number;
  signed_net_exposure:string|null; gross_exposure:string|null;
  positions:Array<{position_id:string;account_id:string;symbol:string;status:"valued"|"unvalued";reason:string|null;spec_version:number|null;asset_class:string|null;quantity_unit:string|null;base_currency:string|null;
    mark_source:string|null;marked_at:string|null;fx_source:string|null;fx_rate_at:string|null;quote_currency:string|null;signed_exposure:string|null;gross_exposure:string|null;
    reporting_currency:string;reporting_signed_exposure:string|null;reporting_gross_exposure:string|null}>;
};
export type JournalRiskPolicy = {
  profile_name: string; firm_name: string | null; program_name: string | null;
  account_type: "personal" | "prop" | "challenge" | "funded" | "demo";
  risk_appetite: "conservative" | "balanced" | "aggressive" | "custom";
  risk_per_trade_pct: number; max_risk_per_trade_amount: number | null;
  max_daily_loss_pct: number | null; max_daily_risk_pct: number | null; daily_loss_basis: "initial_balance" | "start_of_day_balance" | "start_of_day_equity";
  max_total_drawdown_pct: number | null; drawdown_basis: "static_initial" | "trailing_high_water";
  max_trades_per_day: number | null; max_open_positions: number | null;
  max_total_open_risk_pct: number | null; minimum_rr: number | null;
  max_lot_size: number | null; max_leverage: number | null;
  firm_limits_enforcement: "block" | "warn"; personal_limits_enforcement: "block" | "warn";
  daily_reset_timezone: string; notes: string | null;
};
export type JournalRiskPolicyEnvelope = { policy: JournalRiskPolicy; version: number; updated_at: string | null; account_currency?: string };

export type Mt5ImportIssue = {severity:"info"|"warning"|"error";code:string;message:string;section?:string|null;row?:number|null;source_id?:string|null};
export type Mt5ImportPreview = {
  preview_id:string;status:string;expires_in_minutes:number;
  journal_account:{id:string;currency:string};
  report:{platform:string;profile:string;account:{account_number?:string|null;currency?:string|null;broker_server?:string|null;environment?:string|null;margin_mode?:string|null;account_name?:string|null;company?:string|null};totals:Record<string,string|number|null>;source_file_name?:string|null;source_file_sha256:string};
  counts:{trades:number;executions:number};
  trades:Array<{source_trade_id:string;symbol:string;direction:"long"|"short";status:"open"|"closed";opened_at:{raw:string};closed_at?:{raw:string}|null;quantity:string;entry_price:string;exit_price?:string|null;gross_pnl?:string|null;net_pnl?:string|null}>;
  executions:Array<{source_execution_id:string;source_position_id?:string|null;symbol:string;kind:"entry"|"exit";side:"long"|"short";executed_at:{raw:string};quantity:string;price:string}>;
  issues:Mt5ImportIssue[];
  account_warnings:Array<{severity:"warning";code:string;message:string}>;
  timezone_profile?:{base_utc_offset_minutes:number;offset_transitions:Array<{effective_at:string;offset_minutes:number}>;profile_source:"catalog_verified"|"terminal_detected"|"user_confirmed";catalog_profile_id?:string;catalog_profile_version?:number;iana_timezone?:string|null}|null;
};
export type Mt5ImportResult = {batch_id:string;status:string;trades:{imported:number;skipped:number};executions:{imported:number;skipped:number};source_file_sha256:string};

export type JournalTrade = {
  id: string; journal_account_id: string; setup_id?: string | null; symbol: string;
  direction: "long" | "short"; status: string; source: string; source_system?: string | null;
  source_trade_id?: string | null; opened_at: string; closed_at?: string | null;
  quantity: string; entry_price: string; exit_price?: string | null; stop_loss?: string | null;
  take_profit?: string | null; gross_pnl?: string | null; commission: string; swap: string;
  other_fees: string; net_pnl?: string | null; pnl_currency: string;
  risk_amount?: string | null; r_multiple?: string | null; session?: string | null; session_override?: string | null; timeframe?: string | null; timezone?: string | null; mfe_r?: string | null; mae_r?: string | null; notes?: string | null; tags?: string[]; setup_valid?: boolean | null; rules_followed?: boolean | null; emotional_trade?: boolean | null; mistake?: boolean | null; mistake_notes?: string | null; discipline_score?: number | null; acknowledged_warnings?: string[];
};
type DataEnvelope<T> = { data: T };
export type PaginatedTrades = DataEnvelope<JournalTrade[]> & { pagination: { limit: number; offset: number } };

export const journalApi = {
  async listAnalyticsSavedViews(accountId?: string) {
    requireApiMode();
    const params = new URLSearchParams();
    if (accountId) params.set("journal_account_id", accountId);
    const suffix = params.toString() ? `?${params.toString()}` : "";
    const response = await apiRequest<DataEnvelope<JournalAnalyticsSavedView[]>>(`/api/v1/journal/analytics/saved-views${suffix}`, { service: "journal" });
    return response.data.map(view => ({ id:view.id, name:view.name, accountId:view.journal_account_id ?? "", fromDate:view.filters.fromDate ?? "", toDate:view.filters.toDate ?? "", datePreset:view.filters.datePreset ?? "all", symbolFilter:view.filters.symbolFilter ?? "", setupFilter:view.filters.setupFilter ?? "" }));
  },
  async saveAnalyticsSavedView(input: { name:string; accountId:string | null; filters:{fromDate:string;toDate:string;datePreset:string;symbolFilter:string;setupFilter:string} }) {
    requireApiMode();
    return apiRequest<DataEnvelope<JournalAnalyticsSavedView>>("/api/v1/journal/analytics/saved-views", { method:"POST", service:"journal", body:JSON.stringify({name:input.name,journal_account_id:input.accountId,filters:input.filters}) });
  },
  async deleteAnalyticsSavedView(id:string) {
    requireApiMode();
    return apiRequest<void>(`/api/v1/journal/analytics/saved-views/${encodeURIComponent(id)}`, { method:"DELETE", service:"journal" });
  },
  async getRiskPolicy(accountId: string) {
    requireApiMode();
    return apiRequest<{policy:JournalRiskPolicy;version:number;updated_at:string|null;account_currency?:string}>(`/api/v1/journal/accounts/${encodeURIComponent(accountId)}/risk-policy`, {service:"journal"});
  },
  async saveRiskPolicy(accountId: string, policy: JournalRiskPolicy) {
    requireApiMode();
    return apiRequest<JournalRiskPolicyEnvelope>(`/api/v1/journal/accounts/${encodeURIComponent(accountId)}/risk-policy`, {method:"PUT",service:"journal",body:JSON.stringify(policy)});
  },
  async evaluateRiskPolicy(accountId: string, input: {currency:string;risk_amount:number;potential_reward?:number|null;equity:number;start_of_day_balance?:number;start_of_day_equity?:number;peak_equity?:number;lot_size?:number;trade_notional?:number;current_open_notional?:number}) {
    requireApiMode();
    return apiRequest<Record<string,unknown>>(`/api/v1/journal/accounts/${encodeURIComponent(accountId)}/risk-policy/evaluate`, {method:"POST",service:"journal",body:JSON.stringify(input)});
  },

  async saveExcursions(tradeId: string, input: {mfe_price:number;mae_price:number;mfe_r:number|null;mae_r:number|null;timeframe:string;provider:string;candle_count:number;coverage_start:string;coverage_end:string}) {
    requireApiMode();
    return apiRequest<DataEnvelope<{trade_id:string;saved:boolean;precision:string}>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/excursions`, {method:"PUT",service:"journal",body:JSON.stringify(input)});
  },
  async createAttachmentUploadUrl(tradeId: string, input: {original_filename:string;content_type:string;byte_size:number;attachment_type:"before"|"after"}) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<{upload_url:string;storage_key:string;storage_provider:string;content_type:string;byte_size:number;original_filename:string;attachment_type:string;expires_in_seconds:number}>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/attachments/upload-url`,{method:"POST",service:"journal",body:JSON.stringify(input)})).data;
  },
  async uploadAttachment(tradeId: string, file: File, attachmentType: "before"|"after") {
    requireApiMode();
    const query = new URLSearchParams({
      original_filename: file.name,
      attachment_type: attachmentType,
    });
    return apiRequest<DataEnvelope<{id:string;trade_id:string;saved:boolean;storage_provider:string;original_filename:string;byte_size:number}>>(
      `/api/v1/journal/trades/${encodeURIComponent(tradeId)}/attachments/upload?${query.toString()}`,
      { method:"POST", service:"journal", headers:{"Content-Type":file.type}, body:file }
    );
  },
  async getAttachmentDownloadUrl(tradeId:string, attachmentId:string) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<{download_url:string;expires_in_seconds:number}>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/attachments/${encodeURIComponent(attachmentId)}/download-url`,{service:"journal"})).data;
  },
  async listAttachments(tradeId: string) {
    requireApiMode(); return (await apiRequest<DataEnvelope<JournalAttachment[]>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/attachments`,{service:"journal"})).data;
  },
  async createAttachment(tradeId: string,input:Omit<JournalAttachment,"id">) {
    requireApiMode(); return apiRequest<DataEnvelope<{id:string;trade_id:string;saved:boolean}>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/attachments`,{method:"POST",service:"journal",body:JSON.stringify(input)});
  },
  async deleteAttachment(tradeId:string,id:string) {
    requireApiMode(); return apiRequest<void>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/attachments/${encodeURIComponent(id)}`,{method:"DELETE",service:"journal"});
  },
  async getPsychology(tradeId: string) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<JournalPsychology | null>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/psychology`, { service: "journal" })).data;
  },
  async savePsychology(tradeId: string, input: JournalPsychology) {
    requireApiMode();
    return apiRequest<DataEnvelope<{trade_id:string;saved:boolean}>>(`/api/v1/journal/trades/${encodeURIComponent(tradeId)}/psychology`, { method:"PUT", service:"journal", body:JSON.stringify(input) });
  },
  async getSessionPreferences() {
    requireApiMode();
    return (await apiRequest<DataEnvelope<JournalSessionPreferences>>("/api/v1/journal/analytics/session-preferences", {service:"journal"})).data;
  },
  async updateSessionPreferences(input:JournalSessionPreferences) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<JournalSessionPreferences>>("/api/v1/journal/analytics/session-preferences", {method:"PUT",service:"journal",body:JSON.stringify(input)})).data;
  },
  async analyticsSummary(options: { journal_account_id?: string; from?: string; to?: string; symbol?: string; setup_id?: string } = {}) {
    requireApiMode();
    const params = new URLSearchParams();
    if (options.journal_account_id) params.set("journal_account_id", options.journal_account_id);
    if (options.from) params.set("from", options.from);
    if (options.to) params.set("to", options.to);
    if (options.symbol) params.set("symbol", options.symbol);
    if (options.setup_id) params.set("setup_id", options.setup_id);
    const suffix = params.toString() ? `?${params.toString()}` : "";
    return (await apiRequest<DataEnvelope<JournalAnalytics>>(`/api/v1/journal/analytics/summary${suffix}`, { service: "journal" })).data;
  },
  async analyticsIntelligence(options: { journal_account_id?: string; from?: string; to?: string; symbol?: string; setup_id?: string } = {}) {
    requireApiMode();
    const params = new URLSearchParams();
    if (options.journal_account_id) params.set("journal_account_id", options.journal_account_id);
    if (options.from) params.set("from", options.from);
    if (options.to) params.set("to", options.to);
    if (options.symbol) params.set("symbol", options.symbol);
    if (options.setup_id) params.set("setup_id", options.setup_id);
    const suffix = params.toString() ? `?${params.toString()}` : "";
    return (await apiRequest<DataEnvelope<JournalIntelligence>>(`/api/v1/journal/analytics/intelligence${suffix}`, { service: "journal" })).data;
  },
  async listAccounts() { requireApiMode(); return (await apiRequest<DataEnvelope<JournalAccount[]>>("/api/v1/journal/accounts", { service: "journal" })).data; },
  async linkTradingAccount(id: string, linkedTradingAccountId: string | null) {
    requireApiMode();
    return apiRequest<DataEnvelope<{journal_account_id:string;linked_trading_account_id:string|null}>>(`/api/v1/journal/accounts/${encodeURIComponent(id)}/trading-link`, {method:"PUT",service:"journal",body:JSON.stringify({linked_trading_account_id:linkedTradingAccountId})});
  },
  async journalPortfolio() {
    requireApiMode();
    return (await apiRequest<DataEnvelope<JournalPortfolioAccount[]>>("/api/v1/journal/portfolio",{service:"journal"})).data;
  },
  async listCashEntries(accountId:string) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<JournalCashEntry[]>>(`/api/v1/journal/accounts/${encodeURIComponent(accountId)}/cash-entries`,{service:"journal"})).data;
  },
  async createCashEntry(accountId:string,input:{entry_type:"deposit"|"withdrawal"|"adjustment";amount:string;direction?:"in"|"out";currency:string;description?:string;idempotency_key:string}) {
    requireApiMode();
    return apiRequest<DataEnvelope<{id:string;already_recorded?:boolean}>>(`/api/v1/journal/accounts/${encodeURIComponent(accountId)}/cash-entries`,{method:"POST",service:"journal",body:JSON.stringify(input)});
  },
  async reverseCashEntry(accountId:string,entryId:string,input:{idempotency_key:string;description?:string}) {
    requireApiMode();
    return apiRequest<DataEnvelope<{id:string;reverses_entry_id:string}>>(`/api/v1/journal/accounts/${encodeURIComponent(accountId)}/cash-entries/${encodeURIComponent(entryId)}/reverse`,{method:"POST",service:"journal",body:JSON.stringify(input)});
  },
  async journalExposure() {
    requireApiMode();
    return (await apiRequest<DataEnvelope<JournalExposureReport>>("/api/v1/journal/exposure",{service:"journal"})).data;
  },
  async updateAccount(id: string, input: { name: string; broker?: string | null; account_type: string; currency: string; initial_balance: string }) {
    requireApiMode(); return apiRequest<void>(`/api/v1/journal/accounts/${encodeURIComponent(id)}`, { method: "PUT", service: "journal", body: JSON.stringify(input) });
  },
  async archiveAccount(id: string) {
    requireApiMode(); return apiRequest<void>(`/api/v1/journal/accounts/${encodeURIComponent(id)}`, { method: "DELETE", service: "journal" });
  },
  async permanentlyDeleteAccount(id: string, confirmationName: string, reason: string) {
    requireApiMode();
    return apiRequest<void>(`/api/v1/journal/accounts/${encodeURIComponent(id)}/permanent`, {
      method: "DELETE", service: "journal",
      body: JSON.stringify({ confirmation_name: confirmationName, reason })
    });
  },
  async createAccount(input: { name: string; broker?: string; account_type?: string; currency?: string; initial_balance?: string }) {
    requireApiMode(); return (await apiRequest<DataEnvelope<JournalAccount>>("/api/v1/journal/accounts", { method: "POST", service: "journal", body: JSON.stringify(input) })).data;
  },
  async listSetups() { requireApiMode(); return (await apiRequest<DataEnvelope<JournalSetup[]>>("/api/v1/journal/setups", { service: "journal" })).data; },
  async updateSetup(id: string, input: { name: string; description?: string | null; rules_json?: Record<string, unknown> }) {
    requireApiMode(); return apiRequest<void>(`/api/v1/journal/setups/${encodeURIComponent(id)}`, { method: "PUT", service: "journal", body: JSON.stringify(input) });
  },
  async archiveSetup(id: string) {
    requireApiMode(); return apiRequest<void>(`/api/v1/journal/setups/${encodeURIComponent(id)}`, { method: "DELETE", service: "journal" });
  },
  async createSetup(input: { name: string; description?: string; rules_json?: Record<string, unknown> }) {
    requireApiMode(); return (await apiRequest<DataEnvelope<JournalSetup>>("/api/v1/journal/setups", { method: "POST", service: "journal", body: JSON.stringify(input) })).data;
  },

  async previewMt5Import(input: {journal_account_id:string;file:File}) {
    requireApiMode();
    const query = new URLSearchParams({journal_account_id:input.journal_account_id,file_name:input.file.name});
    return (await apiRequest<DataEnvelope<Mt5ImportPreview>>(
      "/api/v1/journal/import/mt5/preview?" + query.toString(),
      {method:"POST",service:"journal",headers:{"Content-Type":"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"},body:input.file}
    )).data;
  },
  async confirmMt5Import(input: {preview_id:string;base_utc_offset_minutes:number|null;offset_transitions:Array<{effective_at:string;offset_minutes:number}>;acknowledged_warning_codes:string[]}) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<Mt5ImportResult>>(
      "/api/v1/journal/import/mt5/confirm",
      {method:"POST",service:"journal",body:JSON.stringify(input)}
    )).data;
  },
  async previewCsvImport(input: {journal_account_id:string;source_system:string;csv_content:string}) {
    requireApiMode();
    return (await apiRequest<DataEnvelope<{row_count:number;trades:Omit<JournalTrade,"id">[]}>>("/api/v1/journal/import/preview",{method:"POST",service:"journal",body:JSON.stringify(input)})).data;
  },
  async importTrades(input: { journal_account_id: string; source_system: string; trades: Omit<JournalTrade, "id">[] }) {
    requireApiMode();
    return apiRequest<DataEnvelope<{ batch_id: string; source_count: number; imported_count: number; skipped_count: number; failed_count: number; status: string }>>("/api/v1/journal/import", { method: "POST", service: "journal", body: JSON.stringify(input) }).then(x=>x.data);
  },
  async listTrades(options: { journal_account_id?: string; limit?: number; offset?: number; closed_from?: string; closed_to?: string; symbol?: string; setup_id?: string } = {}) {
    requireApiMode();
    const params = new URLSearchParams();
    if (options.journal_account_id) params.set("journal_account_id", options.journal_account_id);
    if (options.limit !== undefined) params.set("limit", String(options.limit));
    if (options.offset !== undefined) params.set("offset", String(options.offset));
    if (options.closed_from) params.set("closed_from", options.closed_from);
    if (options.closed_to) params.set("closed_to", options.closed_to);
    if (options.symbol) params.set("symbol", options.symbol);
    if (options.setup_id) params.set("setup_id", options.setup_id);
    const query = params.toString();
    const suffix = query ? `?${query}` : "";
    return apiRequest<PaginatedTrades>(`/api/v1/journal/trades${suffix}`, { service: "journal" });
  },
  async createTrade(input: Omit<JournalTrade, "id">) {
    requireApiMode(); return (await apiRequest<DataEnvelope<JournalTrade>>("/api/v1/journal/trades", { method: "POST", service: "journal", body: JSON.stringify(input) })).data;
  },
  async getTrade(id: string) { requireApiMode(); return (await apiRequest<DataEnvelope<JournalTrade>>(`/api/v1/journal/trades/${encodeURIComponent(id)}`, { service: "journal" })).data; },
  async updateTrade(id: string, input: Omit<JournalTrade, "id">) {
    requireApiMode(); return apiRequest<void>(`/api/v1/journal/trades/${encodeURIComponent(id)}`, { method: "PUT", service: "journal", body: JSON.stringify(input) });
  },
  async deleteTrade(id: string) { requireApiMode(); return apiRequest<void>(`/api/v1/journal/trades/${encodeURIComponent(id)}`, { method: "DELETE", service: "journal" }); },
};

export type JournalAnalytics = {
  trade_count: number; wins: number; losses: number; breakeven: number;
  win_rate_percent: string; gross_profit: string; gross_loss: string; net_profit: string;
  profit_factor: string | null; expectancy: string; average_win: string | null; average_loss: string | null;
  generated_at?: string; mfe_coverage_count?: number; mae_coverage_count?: number;
  max_drawdown: string; average_r: string | null; average_mfe_r?: string | null; average_mae_r?: string | null;
  risk_coverage_count?: number; risk_coverage_percent?: string; average_risk_amount?: string | null; maximum_risk_amount?: string | null;
  average_holding_seconds?: number | null; median_holding_seconds?: number | null; maximum_win_streak?: number; maximum_loss_streak?: number; recovery_factor?: string | null; risk_distribution?: {minimum:string|null;q1:string|null;median:string|null;q3:string|null;maximum:string|null;sample_count:number};
  average_mfe_capture_percent?: string | null; execution_coverage_count?: number;
  trade_metrics?: Array<{trade_id:string;symbol:string;direction:"long"|"short";session?:string|null;setup?:string;opened_at:string;closed_at:string;net_pnl:string;risk_amount:string|null;realized_r:string|null;mfe_r:string|null;mae_r:string|null;mfe_source:string|null;mae_source:string|null;mfe_precision:string|null;mae_precision:string|null;holding_seconds:number;mfe_capture_percent:string|null;profit_surrendered_r:string|null;stop_loss_recorded:boolean;take_profit_recorded:boolean;entry_price:string;exit_price:string|null;setup_valid:boolean|null;rules_followed:boolean|null;emotional_trade:boolean|null;mistake:boolean|null;discipline_score:number|null;psychology:{emotion_before:string|null;emotion_during:string|null;emotion_after:string|null;confidence:number|null;fear:number|null;fomo:number|null;frustration:number|null;revenge_intensity:number|null;boredom:number|null}}>;
  setup_valid_count?: number; rules_followed_count?: number; emotional_trade_count?: number; mistake_count?: number; setup_valid_percent?: string | null; rules_followed_percent?: string | null; average_discipline_score?: string | null;
  equity_curve: Array<{ trade_id: string; closed_at: string; net_pnl: string; equity: string; drawdown: string }>;
  by_symbol: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_session: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_setup?: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_weekday?: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_hour_utc?: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_hour_local?: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_day?: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  by_month?: Array<{ key: string; trades: number; net_pnl: string; win_rate_percent: string; expectancy: string }>;
  notice?: string;
};

export type JournalPsychology = {
  emotion_before?: string | null; emotion_during?: string | null; emotion_after?: string | null;
  confidence?: number | null; fear?: number | null; fomo?: number | null; frustration?: number | null;
  revenge_intensity?: number | null; boredom?: number | null; notes?: string | null;
};

export type JournalAttachment = { id:string; attachment_type:string; storage_provider:string; storage_key:string; original_filename?:string|null; content_type?:string|null; byte_size?:number|null; captured_at?:string|null; metadata:Record<string,unknown> };

export type JournalIntelligence = {
  trade_count: number; wins: number; losses: number; breakeven: number;
  win_rate_percent: string | null;
  win_rate_confidence_95: { lower_percent: number; upper_percent: number } | null;
  sample_status: "insufficient_sample" | "early_sample" | "more_stable_sample";
  minimum_sample_recommendation: number;
  rule_adherence_percent: number | null; rule_adherence_known_count: number;
  valid_setup_percent: number | null; valid_setup_known_count: number;
  emotional_trade_count: number; mistake_count: number; average_discipline_score: number | null;
  psychology_record_count?: number; average_confidence?: number | null; average_fear?: number | null; average_fomo?: number | null; average_frustration?: number | null; average_revenge_intensity?: number | null; average_boredom?: number | null;
  emotion_before_record_count?: number; emotion_during_record_count?: number; emotion_after_record_count?: number;
  process_outcomes: { good_process_win: number; good_process_loss: number; poor_process_win: number; poor_process_loss: number };
  insights: Array<{ type: string; severity: "info" | "warning"; title: string; message: string }>;
  notice: string;
};
