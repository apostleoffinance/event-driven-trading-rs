"use client";

import Link from "next/link";
import { useEffect, useMemo, useState } from "react";
import { useQueries, useQuery } from "@tanstack/react-query";
import { journalApi, type JournalAnalytics } from "@/lib/api/journal";
import { hasSession } from "@/lib/auth/session";
import { JournalEquityCurve } from "@/components/dashboard/JournalEquityCurve";
import { EventStreamList } from "@/components/events/EventStreamList";
import { StatusBadge, orderTone, riskToneClass } from "@/components/data-display/StatusBadge";
import { formatPrice, formatQuantity } from "@/lib/format";
import { formatPerformanceValue, usePerformanceDisplay } from "@/features/performance/PerformanceDisplayProvider";
import type { Account, Order, PortfolioSnapshot, Position, RiskOverview, TradingEvent } from "@/types/domain";

type Period = "7d" | "30d" | "90d" | "ytd" | "all";
type WidgetKey = "performance" | "risk" | "execution" | "positions" | "activity" | "orders";
type SavedLayout = { id: string; name: string; accountId: string; period: Period; visible: WidgetKey[] };
const WIDGETS: { key: WidgetKey; label: string }[] = [
  { key: "performance", label: "Performance" }, { key: "risk", label: "Risk overview" }, { key: "execution", label: "Broker portfolio" },
  { key: "positions", label: "Open positions" },
  { key: "activity", label: "Recent activity" }, { key: "orders", label: "Recent orders" },
];
const DEFAULT_VISIBLE: WidgetKey[] = ["performance", "risk", "execution", "positions", "activity", "orders"];
const LAYOUTS_KEY = "edgenest.dashboard.layouts.v1";
const ALLOCATION_COLORS = ["#38A8D9","#18B77A","#F59E0B","#8B7CF6","#E46F76","#4F9D91"];

function dateRange(period: Period): { from?: string; to?: string } {
  const to = new Date();
  const from = new Date(to);
  if (period === "7d") from.setUTCDate(from.getUTCDate() - 7);
  else if (period === "30d") from.setUTCDate(from.getUTCDate() - 30);
  else if (period === "90d") from.setUTCDate(from.getUTCDate() - 90);
  else if (period === "ytd") { from.setUTCMonth(0, 1); from.setUTCHours(0, 0, 0, 0); }
  else return {};
  // The Rust analytics API deserializes these query parameters as DateTime<Utc>.
  // Date-only strings (YYYY-MM-DD) fail deserialization and make every account
  // analytics query return 400, which the dashboard displays as "Unavailable".
  // Send explicit UTC instants and include the full final day in the selected period.
  const fromDate = from.toISOString().slice(0, 10);
  const toDate = to.toISOString().slice(0, 10);
  return {
    from: `${fromDate}T00:00:00.000Z`,
    to: `${toDate}T23:59:59.999Z`,
  };
}
function finite(value: string | number | null | undefined) { const n = Number(value); return Number.isFinite(n) ? n : 0; }
function isSavedLayout(value: unknown): value is SavedLayout {
  if (!value || typeof value !== "object") return false;
  const item = value as Record<string, unknown>;
  return typeof item.id === "string" && typeof item.name === "string" && typeof item.accountId === "string" && Array.isArray(item.visible);
}

export function DashboardWorkspace({
  executionAccounts, portfolio, positions, orders, risk, events, loading, error, onRetry, canCreateWorkspace, onCreateWorkspace,
}: {
  executionAccounts: Account[]; portfolio: PortfolioSnapshot | null; positions: Position[];
  orders: Order[]; risk: RiskOverview | null; events: TradingEvent[]; loading: boolean; error: string | null;
  onRetry?: () => void; canCreateWorkspace?: boolean; onCreateWorkspace?: (name: string) => Promise<void>;
}) {
  const { mode: performanceMode } = usePerformanceDisplay();
  const [authenticated, setAuthenticated] = useState(false);
  const [selectedAccount, setSelectedAccount] = useState("all");
  const [selectedPortfolioAccount, setSelectedPortfolioAccount] = useState("all");
  const [period, setPeriod] = useState<Period>("30d");
  const [visible, setVisible] = useState<WidgetKey[]>(DEFAULT_VISIBLE);
  const [customizing, setCustomizing] = useState(false);
  const [layouts, setLayouts] = useState<SavedLayout[]>([]);
  const [layoutName, setLayoutName] = useState("");
  const [selectedLayout, setSelectedLayout] = useState("");
  const [layoutMessage, setLayoutMessage] = useState("");
  const [workspaceName, setWorkspaceName] = useState("");
  const [workspaceCreating, setWorkspaceCreating] = useState(false);
  const [workspaceCreateError, setWorkspaceCreateError] = useState<string | null>(null);

  useEffect(() => { setAuthenticated(hasSession()); }, []);
  useEffect(() => {
    try { const raw = window.localStorage.getItem(LAYOUTS_KEY); if (raw) { const parsed: unknown = JSON.parse(raw); if (Array.isArray(parsed)) setLayouts(parsed.filter(isSavedLayout)); } } catch { /* ignore invalid local layout data */ }
  }, []);

  const accountsQuery = useQuery({
    queryKey: ["journal", "accounts"], queryFn: journalApi.listAccounts, enabled: authenticated,
    staleTime: 30_000, refetchOnWindowFocus: true, retry: 1,
  });
  const journalPortfolioQuery = useQuery({
    queryKey: ["journal", "portfolio"], queryFn: journalApi.journalPortfolio, enabled: authenticated,
    staleTime: 20_000, refetchOnWindowFocus: true, retry: 1,
  });
  const journalAccounts = useMemo(() => (accountsQuery.data ?? []).filter(a => !a.archived), [accountsQuery.data]);
  const range = useMemo(() => dateRange(period), [period]);
  const activeAccounts = useMemo(() => selectedAccount === "all" ? journalAccounts : journalAccounts.filter(a => a.id === selectedAccount), [journalAccounts, selectedAccount]);
  const analyticsQueries = useQueries({ queries: journalAccounts.map(account => ({
    queryKey: ["journal", "analytics", account.id, "dashboard", period],
    queryFn: () => journalApi.analyticsSummary({ journal_account_id: account.id, ...range }),
    enabled: authenticated, staleTime: 20_000, refetchOnWindowFocus: true, retry: 1,
  })) });
  const activeQueryResults = activeAccounts.map(account => analyticsQueries[journalAccounts.findIndex(item => item.id === account.id)]);
  const recentTradeQueries = useQueries({ queries: activeAccounts.map(account => ({
    queryKey: ["journal", "trades", "dashboard-recent", account.id],
    queryFn: () => journalApi.listTrades({ journal_account_id: account.id, limit: 8, offset: 0 }),
    enabled: authenticated, staleTime: 20_000, refetchOnWindowFocus: true, retry: 1,
  })) });
  const recentClosedTrades = useMemo(() => activeAccounts.flatMap((account, index) =>
    (recentTradeQueries[index]?.data?.data ?? [])
      .filter(trade => trade.status === "closed" && Boolean(trade.closed_at))
      .map(trade => ({ ...trade, accountName: account.name, accountCurrency: account.currency }))
  ).sort((a, b) => (b.closed_at ?? "").localeCompare(a.closed_at ?? "")).slice(0, 6),
  [activeAccounts, recentTradeQueries]);
  const ready = activeQueryResults.filter(q => q?.data).map(q => q!.data as JournalAnalytics);
  const currencies = [...new Set(activeAccounts.map(a => a.currency))];
  const commonCurrency = currencies.length === 1 ? currencies[0] : null;
  const performanceBaseline = activeAccounts.reduce((sum,account)=>sum+finite(account.initial_balance),0);
  const showMoney = (value:string|number|null|undefined,currency="USD") => formatPerformanceValue(value,currency,performanceMode,{percentage:performanceBaseline>0&&value!=null?Number(value)/performanceBaseline*100:null});
  const totals = (() => {
    const complete = !accountsQuery.isLoading && !accountsQuery.error && activeQueryResults.length === activeAccounts.length && activeQueryResults.every(q => Boolean(q?.data));
    const sum = (key: "trade_count" | "wins" | "losses" | "breakeven") => ready.reduce((n, x) => n + x[key], 0);
    const grossProfit = ready.reduce((n, x) => n + finite(x.gross_profit), 0);
    const grossLoss = ready.reduce((n, x) => n + Math.abs(finite(x.gross_loss)), 0);
    const netProfit = ready.reduce((n, x) => n + finite(x.net_profit), 0);
    const trades = sum("trade_count"), wins = sum("wins");
    return { complete, trades, wins, losses: sum("losses"), breakeven: sum("breakeven"),
      winRate: complete && trades ? wins / trades * 100 : null,
      netProfit: complete && commonCurrency && trades > 0 ? netProfit : null,
      profitFactor: complete && commonCurrency ? (grossLoss > 0 ? grossProfit / grossLoss : grossProfit > 0 ? null : null) : null,
      grossProfit, grossLoss,
      maxDrawdown: complete && commonCurrency && trades > 0 ? Math.max(0, ...ready.map(x => Math.abs(finite(x.max_drawdown)))) : null };
  })();
  const selectedAccountData = activeAccounts.length === 1 ? activeQueryResults[0]?.data : null;
  const aggregateCurves = useMemo(() => {
    const groups = new Map<string, { accounts: { id: string; balance: number; analytics: JournalAnalytics }[] }>();
    activeAccounts.forEach((account, index) => {
      const analytics = activeQueryResults[index]?.data as JournalAnalytics | undefined;
      if (!analytics) return;
      const currency = account.currency.toUpperCase();
      const group = groups.get(currency) ?? { accounts: [] };
      group.accounts.push({ id: account.id, balance: finite(account.initial_balance), analytics });
      groups.set(currency, group);
    });

    return [...groups.entries()].map(([currency, group]) => {
      const latestEquity = new Map(group.accounts.map(account => [account.id, account.balance]));
      const startingBalance = group.accounts.reduce((sum, account) => sum + account.balance, 0);
      const events = group.accounts.flatMap(account => account.analytics.equity_curve.map(point => ({
        accountId: account.id,
        closed_at: point.closed_at,
        trade_id: point.trade_id,
        realizedPnl: finite(point.net_pnl),
      }))).sort((a,b) => a.closed_at.localeCompare(b.closed_at));

      let cumulativePnl = 0;
      let peakPnl = 0;
      const equity_curve = events.map(event => {
        const nextEquity = (latestEquity.get(event.accountId) ?? 0) + event.realizedPnl;
        latestEquity.set(event.accountId, nextEquity);
        const combinedEquity = [...latestEquity.values()].reduce((sum,value)=>sum+value,0);
        cumulativePnl = combinedEquity - startingBalance;
        peakPnl = Math.max(peakPnl, cumulativePnl);
        return {
          trade_id: event.trade_id,
          closed_at: event.closed_at,
          net_pnl: String(event.realizedPnl),
          equity: String(cumulativePnl),
          drawdown: String(Math.max(0, peakPnl - cumulativePnl)),
        };
      });

      const openingPoint = {
        trade_id: "aggregate-opening",
        closed_at: "0000-01-01T00:00:00.000Z",
        net_pnl: "0",
        equity: "0",
        drawdown: "0",
      };
      return {
        currency,
        startingBalance,
        analytics: { ...group.accounts[0].analytics, equity_curve: [openingPoint, ...equity_curve] } as JournalAnalytics,
      };
    });
  }, [activeAccounts, activeQueryResults]);
  const isVisible = (key: WidgetKey) => visible.includes(key);
  const toggleWidget = (key: WidgetKey) => setVisible(current => current.includes(key) ? current.filter(x => x !== key) : [...current, key]);
  const persistLayouts = (next: SavedLayout[]) => { setLayouts(next); try { window.localStorage.setItem(LAYOUTS_KEY, JSON.stringify(next)); } catch { setLayoutMessage("Could not save layouts in this browser."); } };
  const saveLayout = () => {
    const name = layoutName.trim();
    if (!name) { setLayoutMessage("Enter a name for this layout."); return; }
    const item: SavedLayout = { id: crypto.randomUUID(), name, accountId: selectedAccount, period, visible };
    persistLayouts([...layouts, item]); setLayoutName(""); setSelectedLayout(item.id); setLayoutMessage("Layout saved on this device.");
  };
  const loadLayout = (id: string) => {
    const item = layouts.find(x => x.id === id); if (!item) return;
    setSelectedLayout(id); setSelectedAccount(item.accountId); setPeriod(item.period); setVisible(item.visible); setLayoutMessage("Layout loaded.");
  };
  const deleteLayout = () => { if (!selectedLayout) return; persistLayouts(layouts.filter(x => x.id !== selectedLayout)); setSelectedLayout(""); setLayoutMessage("Layout deleted."); };
  const executionConnected = executionAccounts.length > 0;
  const selectedExecutionAccount = selectedPortfolioAccount === "all" ? null : executionAccounts.find(account => account.id === selectedPortfolioAccount) ?? null;
  const allocationAccounts = selectedExecutionAccount ? [selectedExecutionAccount] : executionAccounts;
  const allocationTotal = allocationAccounts.reduce((sum,account)=>sum+Math.max(0,finite(account.equity)),0);
  const journalPortfolioAccounts = (journalPortfolioQuery.data ?? []).filter(account => selectedAccount === "all" || account.account_id === selectedAccount);
  const selectedJournalAccount = selectedExecutionAccount
    ? journalPortfolioAccounts.find(account => account.linked_trading_account_id === selectedExecutionAccount.id) ?? null
    : selectedAccount !== "all" ? journalPortfolioAccounts.find(account => account.account_id === selectedAccount) ?? null : null;
  const journalEquityGroups = journalPortfolioAccounts.reduce((groups, account) => {
    const currency = account.currency.toUpperCase();
    const group = groups.get(currency) ?? { total: 0, complete: true };
    if (account.journal_equity === null || account.unconverted_trade_count > 0) group.complete = false;
    else group.total += finite(account.journal_equity);
    groups.set(currency, group);
    return groups;
  }, new Map<string, { total: number; complete: boolean }>());
  const journalCurrency = journalEquityGroups.size === 1 ? [...journalEquityGroups.keys()][0] : null;
  const journalEquity = journalCurrency && journalEquityGroups.get(journalCurrency)?.complete
    ? journalEquityGroups.get(journalCurrency)!.total : null;
  const brokerEquity = selectedExecutionAccount?.equity ?? (selectedPortfolioAccount === "all" ? portfolio?.totalEquity ?? null : null);
  const brokerEquityPresent = brokerEquity !== null && brokerEquity !== undefined && Number.isFinite(Number(brokerEquity));
  const hasValidBrokerEquity = executionConnected && brokerEquityPresent && (Number(brokerEquity) !== 0 || journalEquity === null || journalEquity === 0);
  const displayedPortfolioEquity = hasValidBrokerEquity ? brokerEquity
    : selectedExecutionAccount ? selectedJournalAccount?.journal_equity ?? null
    : selectedPortfolioAccount === "all" ? journalEquity : null;
  const equitySource = hasValidBrokerEquity ? "broker-reported equity"
    : selectedExecutionAccount ? selectedJournalAccount ? "Journal ledger equity" : "Equity unavailable"
    : journalEquity !== null ? "Journal ledger equity" : "Equity unavailable";
  const displayedJournalEquity = selectedJournalAccount
    ? selectedJournalAccount.journal_equity
    : selectedAccount === "all" ? journalEquity : null;
  const displayedJournalCurrency = selectedJournalAccount?.currency ?? journalCurrency;

  const dailyUtil = risk?.dailyLossLimitPct && risk.dailyLossLimitPct > 0 ? Math.min(100, Math.max(0, risk.dailyLossPct / risk.dailyLossLimitPct * 100)) : null;
  const drawdownUtil = risk?.maxDrawdownLimitPct && risk.maxDrawdownLimitPct > 0 ? Math.min(100, Math.max(0, risk.maxDrawdownPct / risk.maxDrawdownLimitPct * 100)) : null;

  if (loading) return <div className="dashboard-loading"><div className="dashboard-skeleton dashboard-skeleton-title"/><div className="dashboard-skeleton-grid">{[1,2,3,4].map(x=><div className="dashboard-skeleton" key={x}/>)}</div><div className="dashboard-skeleton dashboard-skeleton-chart"/></div>;

  return <div className="dashboard-workspace">
    <header className="dashboard-heading">
      <div><div className="dashboard-eyebrow">COMMAND CENTRE</div><h1>Trading command centre</h1><p>A unified view of performance, exposure and trading activity.</p></div>
      <div className="dashboard-toolbar">
        <label className="dashboard-filter"><span>Journal account</span><select value={selectedAccount} onChange={e=>{setSelectedAccount(e.target.value);setSelectedLayout("");}}><option value="all">All Accounts</option>{journalAccounts.map(a=><option key={a.id} value={a.id}>{a.name}</option>)}</select></label>
        <label className="dashboard-filter"><span>Portfolio</span><select aria-label="Portfolio account" value={selectedPortfolioAccount} onChange={e=>setSelectedPortfolioAccount(e.target.value)}><option value="all">All Accounts</option>{executionAccounts.map(account=><option key={account.id} value={account.id}>{account.name}</option>)}</select></label>
        <label className="dashboard-filter"><span>Period</span><select value={period} onChange={e=>{setPeriod(e.target.value as Period);setSelectedLayout("");}}><option value="7d">Last 7 days</option><option value="30d">Last 30 days</option><option value="90d">Last 90 days</option><option value="ytd">Year to date</option><option value="all">All time</option></select></label>
        <button className="btn" type="button" onClick={()=>setCustomizing(v=>!v)} aria-expanded={customizing}>{customizing ? "Done customizing" : "Customize"}</button>
      </div>
    </header>

    {customizing ? <section className="panel dashboard-customizer">
      <div><h2>Personalize your dashboard</h2><p className="muted">Choose which widgets appear on your dashboard.</p></div>
      <div className="dashboard-widget-toggles">{WIDGETS.map(w=><label key={w.key}><input type="checkbox" checked={isVisible(w.key)} onChange={()=>toggleWidget(w.key)}/>{w.label}</label>)}</div>
      <div className="dashboard-layout-actions"><input aria-label="Layout name" placeholder="Name this layout" value={layoutName} onChange={e=>setLayoutName(e.target.value)} onKeyDown={e=>{if(e.key==="Enter")saveLayout();}}/><button className="btn primary" type="button" onClick={saveLayout}>Save layout</button><select aria-label="Saved layouts" value={selectedLayout} onChange={e=>loadLayout(e.target.value)}><option value="">Load saved layout…</option>{layouts.map(l=><option key={l.id} value={l.id}>{l.name}</option>)}</select><button className="btn" type="button" disabled={!selectedLayout} onClick={deleteLayout}>Delete</button></div>
      {layoutMessage?<p className="dashboard-inline-message" role="status">{layoutMessage}</p>:null}
    </section> : null}

    {error ? canCreateWorkspace && onCreateWorkspace ? <section className="panel workspace-onboarding" aria-labelledby="workspace-onboarding-title">
      <div className="workspace-onboarding-copy">
        <span className="dashboard-eyebrow">GET STARTED</span>
        <h2 id="workspace-onboarding-title">Create your EdgeNest workspace</h2>
        <p>Your account is signed in but does not belong to an organization yet. Create a workspace to establish your organization and become its owner. You can invite teammates and configure account access afterwards.</p>
      </div>
      <form className="workspace-onboarding-form" onSubmit={async event => {
        event.preventDefault();
        if (workspaceCreating) return;
        setWorkspaceCreating(true);
        setWorkspaceCreateError(null);
        try {
          await onCreateWorkspace(workspaceName);
        } catch (cause) {
          setWorkspaceCreateError(cause instanceof Error ? cause.message : "We couldn't create your workspace. Please try again.");
        } finally {
          setWorkspaceCreating(false);
        }
      }}>
        <label htmlFor="workspace-name">Workspace name</label>
        <input id="workspace-name" name="workspaceName" autoComplete="organization" maxLength={120} minLength={1} required value={workspaceName} onChange={event=>setWorkspaceName(event.target.value)} placeholder="e.g. My Trading Workspace" disabled={workspaceCreating}/>
        <button className="btn primary" type="submit" disabled={workspaceCreating || !workspaceName.trim()}>{workspaceCreating ? "Creating workspace…" : "Create workspace"}</button>
      </form>
      {workspaceCreateError ? <p className="workspace-onboarding-error" role="alert">{workspaceCreateError}</p> : null}
    </section> : <section className="panel dashboard-alert" role="alert"><strong>Workspace access needs attention</strong><p>{error}</p><button className="btn" type="button" onClick={()=>onRetry ? onRetry() : window.location.reload()}>Refresh workspace access</button></section> : null}
    {accountsQuery.error ? <section className="panel dashboard-alert" role="alert"><strong>Journal accounts could not be loaded.</strong><button className="btn" onClick={()=>void accountsQuery.refetch()}>Retry</button></section> : null}

    <section className="dashboard-kpis" aria-label="Portfolio and Journal performance summary">
      <article className="panel dashboard-kpi"><span>PORTFOLIO EQUITY</span><strong>{displayedPortfolioEquity == null ? "—" : showMoney(displayedPortfolioEquity)}</strong><small>{selectedExecutionAccount ? selectedExecutionAccount.name + " · " + equitySource : equitySource === "broker-reported equity" ? "Combined broker-reported equity" : journalCurrency ? journalCurrency + " · Journal ledger equity" : journalEquityGroups.size > 1 ? "Multiple currencies · see Portfolio for separate balances" : journalPortfolioQuery.isLoading ? "Loading Journal ledger…" : journalPortfolioQuery.isError ? "Journal equity could not be loaded" : "No complete Journal equity available"}</small></article>
      <article className="panel dashboard-kpi"><span>JOURNAL EQUITY</span><strong>{journalPortfolioQuery.isLoading ? "…" : displayedJournalEquity == null ? (journalEquityGroups.size > 1 && selectedAccount === "all" ? "Multiple currencies" : journalPortfolioQuery.isError ? "Unavailable" : "Incomplete") : showMoney(displayedJournalEquity, displayedJournalCurrency || "USD")}</strong><small>{selectedJournalAccount ? selectedJournalAccount.name + " · opening balance + cash movements + realized P&L" : journalCurrency ? journalCurrency + " · opening balance + cash movements + realized P&L" : "Select one currency/account to view ledger equity"}</small></article>
      <article className="panel dashboard-kpi"><span>JOURNAL NET P&amp;L</span><strong className={totals.netProfit == null ? "" : totals.netProfit >= 0 ? "pos" : "neg"}>{totals.netProfit == null ? (currencies.length > 1 ? "Mixed currencies" : "—") : showMoney(totals.netProfit, commonCurrency || "USD")}</strong><small>{commonCurrency ? commonCurrency + " · realized" : "Select one currency to view monetary totals"}</small></article>
      <article className="panel dashboard-kpi"><span>CLOSED TRADES</span><strong>{totals.complete ? totals.trades.toLocaleString() : "—"}</strong><small>{totals.complete ? `${totals.wins} wins · ${totals.losses} losses · ${totals.breakeven} breakeven` : "Waiting for all selected account data"}</small></article>
      <article className="panel dashboard-kpi"><span>WIN RATE</span><strong>{totals.winRate == null ? "—" : totals.winRate.toFixed(1) + "%"}</strong><small>{totals.trades ? "Across selected Journal accounts" : "No closed trades in this period"}</small></article>
      <article className="panel dashboard-kpi"><span>PROFIT FACTOR</span><strong>{totals.profitFactor == null ? "—" : totals.profitFactor.toFixed(2)}</strong><small>{totals.profitFactor == null ? "Insufficient comparable P&amp;L data" : "Gross profit ÷ gross loss"}</small></article>
      <article className="panel dashboard-kpi"><span>MAX DRAWDOWN</span><strong>{totals.maxDrawdown == null ? "—" : showMoney(totals.maxDrawdown, commonCurrency || "USD")}</strong><small>{totals.maxDrawdown == null ? "Unavailable across mixed currencies" : "Largest reported realized drawdown"}</small></article>
      <article className="panel dashboard-kpi"><span>EXPECTANCY / TRADE</span><strong>{totals.complete && commonCurrency && totals.trades ? showMoney(ready.reduce((sum, item) => sum + finite(item.expectancy) * item.trade_count, 0) / totals.trades, commonCurrency) : "—"}</strong><small>Average realised result per closed trade</small></article>
      <article className="panel dashboard-kpi"><span>AVERAGE R</span><strong>{selectedAccountData?.average_r == null ? "—" : Number(selectedAccountData.average_r).toFixed(2) + "R"}</strong><small>{selectedAccountData ? "Selected Journal account" : "Select one account for R-multiple statistics"}</small></article>
      <article className="panel dashboard-kpi dashboard-allocation-kpi">
        <div className="dashboard-allocation-heading"><span>PORTFOLIO ALLOCATION</span><small>{allocationAccounts.length} account{allocationAccounts.length===1?"":"s"}</small></div>
        {allocationTotal > 0 ? <div className="dashboard-allocation-content">
          <div className="dashboard-allocation-donut" role="img" aria-label={allocationAccounts.map((account)=>`${account.name}: ${(finite(account.equity)/allocationTotal*100).toFixed(1)} percent`).join(", ")}>
            <svg viewBox="0 0 100 100" aria-hidden="true">
              <circle cx="50" cy="50" r="38" fill="none" stroke="var(--bg-3)" strokeWidth="12"/>
              {allocationAccounts.map((account,index)=>{
                const amount=Math.max(0,finite(account.equity));
                const segment=amount/allocationTotal*238.76;
                const offset=-allocationAccounts.slice(0,index).reduce((sum,item)=>sum+Math.max(0,finite(item.equity))/allocationTotal*238.76,0);
                return <circle key={account.id} cx="50" cy="50" r="38" fill="none" stroke={ALLOCATION_COLORS[index%ALLOCATION_COLORS.length]} strokeWidth="12" strokeDasharray={`${segment} 238.76`} strokeDashoffset={offset} transform="rotate(-90 50 50)"/>;
              })}
            </svg>
            <div><strong>{showMoney(allocationTotal)}</strong><small>Total equity</small></div>
          </div>
          <div className="dashboard-allocation-legend">{allocationAccounts.slice(0,4).map((account,index)=><div key={account.id}><i style={{background:ALLOCATION_COLORS[index%ALLOCATION_COLORS.length]}}/><span title={account.name}>{account.name}</span><strong>{(finite(account.equity)/allocationTotal*100).toFixed(1)}%</strong></div>)}{allocationAccounts.length>4?<small>+{allocationAccounts.length-4} more accounts</small>:null}</div>
        </div> : <div className="dashboard-allocation-empty">{executionConnected?"No positive equity values to allocate":"Connect or create a Paper Account to view allocation."}</div>}
      </article>
    </section>

    {isVisible("performance") ? <section className={"dashboard-main-grid"+(!isVisible("risk")?" single":"")}>
      <article className="panel dashboard-panel dashboard-performance">
        <div className="dashboard-panel-heading"><div><h2>Performance overview</h2><p>{selectedAccountData ? activeAccounts[0]?.name + " · " + (range.from ? range.from + " to " + range.to : "All time") : "All Accounts selected · choose one account above to inspect its equity curve."}</p></div><Link href="/analytics" className="dashboard-text-link">Open Analytics Lab ↗</Link></div>
        {activeQueryResults.some(q=>q?.isLoading) ? <div className="dashboard-chart-empty">Calculating Journal performance…</div> :
          selectedAccountData && selectedAccountData.equity_curve.length ? <JournalEquityCurve analytics={selectedAccountData} currency={activeAccounts[0]?.currency || "USD"} startingBalance={Number(activeAccounts[0]?.initial_balance||0)}/> :
          activeAccounts.length > 1 && activeQueryResults.every(query=>Boolean(query?.data)) && aggregateCurves.length ? <div className="dashboard-aggregate-curves">{aggregateCurves.map(group => <section key={group.currency} className="dashboard-aggregate-curve"><div className="dashboard-aggregate-curve-heading"><strong>{group.currency} · Combined account performance</strong><span>{activeAccounts.filter(account=>account.currency.toUpperCase()===group.currency).length} accounts · opening balance {showMoney(group.startingBalance,group.currency)}</span></div>{group.analytics.equity_curve.length ? <JournalEquityCurve analytics={group.analytics} currency={group.currency} startingBalance={group.startingBalance}/> : <div className="dashboard-chart-empty">No closed-trade equity history for this currency group.</div>}</section>)}</div> :
          <div className="dashboard-chart-empty dashboard-all-accounts-state">
            <span className="dashboard-insight-mark" aria-hidden="true">↗</span>
            <strong>{activeAccounts.length === 0 ? "Your trading history starts here" : "No equity history for this period"}</strong>
            <span>{activeAccounts.length === 0 ? "Create or import a Journal account to start tracking your performance." : "Record or import closed trades to build your performance history."}</span>
            {activeAccounts.length === 0 ? <Link href="/journal" className="btn primary">Create Journal account</Link> : null}
          </div>}
      </article>
      {isVisible("risk") ? <article className="panel dashboard-panel dashboard-risk">
        <div className="dashboard-panel-heading"><div><h2>Risk overview</h2><p>Execution risk controls and account health</p></div><Link href="/risk" className="dashboard-text-link">Risk Center ↗</Link></div>
        {executionConnected && risk ? <>
          <div className="dashboard-risk-status"><StatusBadge tone={riskToneClass(risk.tone)}>{risk.killSwitch ? "Trading halted" : risk.tone === "BREACH" ? "Limit breached" : risk.engineStatus === "HEALTHY" ? "Risk controls healthy" : risk.engineStatus === "NOT_CONFIGURED" ? "Limits not configured" : "Status unavailable"}</StatusBadge></div>
          <div className="dashboard-risk-row"><div><span>Daily loss utilisation</span><strong>{dailyUtil == null ? "—" : dailyUtil.toFixed(1)+"%"}</strong></div><div className="dashboard-meter"><i className={dailyUtil != null && dailyUtil >= 80 ? "danger" : dailyUtil != null && dailyUtil >= 50 ? "warning" : ""} style={{width: dailyUtil == null ? "0%" : dailyUtil+"%"}}/></div><small>{risk.dailyLossPct.toFixed(2)}% used · limit {risk.dailyLossLimitPct == null ? "not configured" : risk.dailyLossLimitPct.toFixed(2)+"%"}</small></div>
          <div className="dashboard-risk-row"><div><span>Max drawdown utilisation</span><strong>{drawdownUtil == null ? "—" : drawdownUtil.toFixed(1)+"%"}</strong></div><div className="dashboard-meter"><i style={{width: drawdownUtil == null ? "0%" : drawdownUtil+"%"}}/></div><small>{risk.maxDrawdownPct.toFixed(2)}% used · limit {risk.maxDrawdownLimitPct == null ? "not configured" : risk.maxDrawdownLimitPct.toFixed(2)+"%"}</small></div>
          <div className="dashboard-risk-facts"><div><span>Open risk</span><strong>{risk.openRiskPct == null ? "Unavailable" : risk.openRiskPct.toFixed(2)+"%"}</strong></div><div><span>Gross exposure</span><strong>{risk.exposurePct == null ? "Unavailable" : risk.exposurePct.toFixed(1)+"%"}</strong></div><div><span>Kill switch</span><strong>{risk.killSwitch ? "ON" : "OFF"}</strong></div></div>
        </> : executionConnected ? <div className="dashboard-chart-empty dashboard-risk-empty"><strong>Risk data unavailable</strong><span>An execution account exists, but the risk service has not returned a usable overview. Check the Risk Center and connection status.</span><Link href="/risk" className="btn">Open Risk Center</Link></div> : <div className="dashboard-chart-empty dashboard-risk-empty"><strong>No execution account connected</strong><span>Journal performance remains available above. Connect an execution account to populate live exposure, open risk and limit usage. If you expected an existing account here, ask your organization owner to check that it has been assigned to this workspace.</span><Link href="/accounts" className="btn primary">Connect account</Link></div>}
      </article> : null}
    </section> : null}

    {isVisible("execution") ? <section className="panel dashboard-panel dashboard-accounts">
      <div className="dashboard-panel-heading"><div><h2>Broker portfolio</h2><p>Broker-reported capital and exposure, kept separate from Journal performance.</p></div><Link href="/accounts" className="dashboard-text-link">Manage connections ↗</Link></div>
      {executionConnected ? portfolio ? <div className="dashboard-execution-totals">
        <div><small>{selectedExecutionAccount ? "Account equity" : "Portfolio equity"}</small><strong>{displayedPortfolioEquity == null ? "—" : showMoney(displayedPortfolioEquity)}</strong></div>
        <div><small>{selectedExecutionAccount ? "Account balance" : "Available capital"}</small><strong>{showMoney(selectedExecutionAccount?.balance ?? portfolio.availableCapital)}</strong></div>
        <div><small>Daily P&amp;L</small><strong className={finite(selectedExecutionAccount?.dailyPnl ?? portfolio.dailyPnl)>=0?"pos":"neg"}>{showMoney(selectedExecutionAccount?.dailyPnl ?? portfolio.dailyPnl)}</strong></div>
        <div><small>{selectedExecutionAccount ? "Unrealized P&amp;L" : "Gross exposure"}</small><strong>{showMoney(selectedExecutionAccount?.unrealizedPnl ?? portfolio.grossExposure)}</strong></div>
      </div> : <p className="muted">Broker portfolio values are currently unavailable.</p> : <div className="dashboard-empty-inline"><span>No execution account is connected. Your Journal analytics remain available independently.</span><Link href="/accounts" className="btn primary">Connect an account</Link></div>}
    </section> : null}

    <section className="dashboard-bottom-grid dashboard-insights-grid">
      <article className="panel dashboard-panel dashboard-recent-closed">
        <div className="dashboard-panel-heading"><div><h2>Recently closed</h2><p>Latest completed Journal trades across selected accounts</p></div><Link href="/journal" className="dashboard-text-link">Open Journal ↗</Link></div>
        {recentTradeQueries.some(query => query.isLoading) ? <div className="dashboard-chart-empty dashboard-recent-empty">Loading recent trades…</div> :
          recentClosedTrades.length ? <div className="dashboard-recent-list">{recentClosedTrades.map(trade => <div className="dashboard-recent-row" key={trade.id}>
            <div className="dashboard-recent-symbol"><strong>{trade.symbol}</strong><small>{trade.direction === "long" ? "Buy / Long" : "Sell / Short"} · {trade.accountName}</small></div>
            <div className="dashboard-recent-result"><strong className={finite(trade.net_pnl) >= 0 ? "pos" : "neg"}>{showMoney(trade.net_pnl, trade.accountCurrency)}</strong><small>{trade.closed_at ? new Date(trade.closed_at).toLocaleDateString() : "Closed"}</small></div>
          </div>)}</div> :
          <div className="dashboard-chart-empty dashboard-recent-empty"><strong>No recently closed trades</strong><span>Closed Journal trades will appear here when they are recorded or imported.</span><Link href="/journal" className="btn">View Journal</Link></div>}
      </article>
    </section>
    {isVisible("positions") || isVisible("activity") ? <section className="dashboard-bottom-grid">
      {isVisible("positions") ? <article className="panel dashboard-panel"><div className="dashboard-panel-heading"><div><h2>Open positions</h2><p>Live execution positions</p></div><Link href="/positions" className="dashboard-text-link">View all ↗</Link></div>
        {executionConnected ? <div className="data-table-wrap"><table className="data-table"><thead><tr><th>Instrument</th><th>Side</th><th>Quantity</th><th>Entry</th><th>Mark</th><th>Unrealized P&amp;L</th></tr></thead><tbody>{positions.length?positions.slice(0,8).map(p=><tr key={p.id}><td>{p.instrumentId}</td><td>{p.side}</td><td className="num">{formatQuantity(p.quantity)}</td><td className="num">{formatPrice(p.entryPrice)}</td><td className="num">{formatPrice(p.markPrice)}</td><td className={"num "+(finite(p.unrealizedPnl)>=0?"pos":"neg")}>{showMoney(p.unrealizedPnl)}</td></tr>):<tr><td colSpan={6} className="muted">No open execution positions.</td></tr>}</tbody></table></div> : <p className="muted">Connect an execution account to see live positions. Journal trades are available in your trade history.</p>}
      </article> : null}
      {isVisible("activity") ? <article className="panel dashboard-panel"><div className="dashboard-panel-heading"><div><h2>Recent activity</h2><p>Latest platform events</p></div><Link href="/events" className="dashboard-text-link">Activity log ↗</Link></div><EventStreamList events={events} limit={7}/></article> : null}
    </section> : null}

    {isVisible("orders") ? <section className="panel dashboard-panel dashboard-orders"><div className="dashboard-panel-heading"><div><h2>Recent orders</h2><p>Execution activity from connected accounts</p></div><Link href="/orders" className="dashboard-text-link">View all ↗</Link></div>
      {executionConnected ? <div className="data-table-wrap"><table className="data-table"><thead><tr><th>Updated</th><th>Instrument</th><th>Side</th><th>Quantity</th><th>Status</th><th>Price</th><th>Strategy</th></tr></thead><tbody>{orders.length?orders.slice(0,8).map(o=><tr key={o.id}><td className="num">{new Date(o.updatedAt).toLocaleString()}</td><td>{o.instrumentId}</td><td>{o.side}</td><td className="num">{formatQuantity(o.quantity)}</td><td><StatusBadge tone={orderTone(o.status)}>{o.status}</StatusBadge></td><td className="num">{o.price??"—"}</td><td>{o.strategyId||"—"}</td></tr>):<tr><td colSpan={7} className="muted">No execution orders recorded yet.</td></tr>}</tbody></table></div> : <div className="dashboard-empty-inline"><span>No execution account connected. Orders will appear here after a broker connection is configured.</span><Link href="/accounts" className="btn">Connect account</Link></div>}
    </section> : null}
    <footer className="dashboard-footer"><span>Journal figures are calculated from recorded closed trades. Live account balances, equity and risk require an execution connection.</span><Link href="/connections">Connection status ↗</Link></footer>
  </div>;
}
