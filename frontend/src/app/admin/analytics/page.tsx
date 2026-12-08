"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { Activity, BarChart3, Database, RefreshCw, Users, Layers3, Image as ImageIcon } from "lucide-react";
import { apiRequest, ApiError } from "@/lib/api/client";

type Breakdown = { label: string; count: number };
type ProductAnalytics = {
  summary: {
    journal_accounts: number; active_journal_accounts: number; journal_users: number;
    total_trades: number; closed_trades: number; active_traders: number;
    organizations: number; active_workspaces: number; import_batches: number; screenshots: number;
  };
  trade_trend: { date: string; trades_created: number; active_traders: number }[];
  trade_sources: Breakdown[];
  asset_classes: Breakdown[];
  account_types: Breakdown[];
  period_days: number;
  generated_at: string;
  definitions: Record<string, string>;
};
type Response = { data: ProductAnalytics };
const number = (value: number) => new Intl.NumberFormat().format(value);
const dateTime = (value: string) => new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(new Date(value));

function BreakdownList({ title, description, rows }: { title: string; description: string; rows: Breakdown[] }) {
  const max = Math.max(1, ...rows.map(row => row.count));
  return <section className="panel platform-product-breakdown">
    <div className="platform-admin-section-heading"><div><h2>{title}</h2><p className="muted">{description}</p></div></div>
    {rows.length ? rows.map(row => <div className="platform-product-breakdown-row" key={row.label}>
      <div><span>{row.label.replaceAll("_", " ")}</span><strong>{number(row.count)}</strong></div>
      <div className="platform-product-breakdown-track"><span style={{ width: `${Math.max(2, row.count / max * 100)}%` }} /></div>
    </div>) : <p className="muted">No records available yet.</p>}
  </section>;
}

export default function PlatformProductAnalyticsPage() {
  const [data, setData] = useState<ProductAnalytics | null>(null);
  const [days, setDays] = useState(30);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    setLoading(true); setError(null);
    try {
      const result = await apiRequest<Response>(`/api/v1/platform-admin/product-analytics?days=${days}`, { service: "journal" });
      setData(result.data);
    } catch (cause) {
      setError(cause instanceof ApiError && cause.status === 403
        ? "Your account does not have an active EdgeNest platform-administrator grant."
        : cause instanceof Error ? cause.message : "Unable to load product analytics.");
    } finally { setLoading(false); }
  }, [days]);
  useEffect(() => { void load(); }, [load]);
  const maxTrades = useMemo(() => Math.max(1, ...(data?.trade_trend.map(point => point.trades_created) ?? [0])), [data]);
  const summary = data?.summary;

  return <div className="platform-admin">
    <header className="page-header platform-admin-header">
      <div><span className="analytics-eyebrow">PLATFORM / PRODUCT ANALYTICS</span><h1>Product analytics</h1><p>Understand how traders and organizations are adopting EdgeNest Journal and its core workflows.</p></div>
      <div className="platform-admin-header-actions">
        {data && <span className="muted platform-admin-updated">Updated {dateTime(data.generated_at)}</span>}
        <select aria-label="Product analytics period" value={days} onChange={event => setDays(Number(event.target.value))}>
          <option value={7}>7 days</option><option value={30}>30 days</option><option value={90}>90 days</option>
        </select>
        <button className="btn" onClick={() => void load()} disabled={loading}><RefreshCw size={14} className={loading ? "platform-admin-spin" : ""}/> Refresh</button>
      </div>
    </header>
    {error && <div className="error platform-admin-alert" role="alert"><strong>Product analytics unavailable</strong><span>{error}</span><button className="btn" onClick={() => void load()}>Try again</button></div>}

    <section className="grid grid-kpi platform-admin-kpis platform-product-kpis" aria-label="Product adoption metrics">
      <article className="panel metric"><span className="metric-label"><Users size={13}/> JOURNAL USERS</span><strong className="metric-value">{loading ? "—" : number(summary?.journal_users ?? 0)}</strong><span className="metric-sub">Owners with active Journal accounts</span></article>
      <article className="panel metric"><span className="metric-label"><Database size={13}/> JOURNAL ACCOUNTS</span><strong className="metric-value">{loading ? "—" : number(summary?.active_journal_accounts ?? 0)}</strong><span className="metric-sub">{number(summary?.journal_accounts ?? 0)} total, including archived</span></article>
      <article className="panel metric"><span className="metric-label"><Activity size={13}/> ACTIVE TRADERS</span><strong className="metric-value">{loading ? "—" : number(summary?.active_traders ?? 0)}</strong><span className="metric-sub">Traded in selected period</span></article>
      <article className="panel metric"><span className="metric-label"><BarChart3 size={13}/> JOURNAL TRADES</span><strong className="metric-value">{loading ? "—" : number(summary?.total_trades ?? 0)}</strong><span className="metric-sub">{number(summary?.closed_trades ?? 0)} closed trades</span></article>
    </section>

    <section className="grid grid-kpi platform-admin-kpis platform-product-secondary-kpis" aria-label="Platform adoption context">
      <article className="panel metric"><span className="metric-label"><Layers3 size={13}/> ORGANIZATIONS</span><strong className="metric-value">{loading ? "—" : number(summary?.organizations ?? 0)}</strong><span className="metric-sub">Active organizations</span></article>
      <article className="panel metric"><span className="metric-label">ACTIVE WORKSPACES</span><strong className="metric-value">{loading ? "—" : number(summary?.active_workspaces ?? 0)}</strong><span className="metric-sub">Across active organizations</span></article>
      <article className="panel metric"><span className="metric-label">IMPORT BATCHES</span><strong className="metric-value">{loading ? "—" : number(summary?.import_batches ?? 0)}</strong><span className="metric-sub">Journal import history</span></article>
      <article className="panel metric"><span className="metric-label"><ImageIcon size={13}/> ATTACHMENTS</span><strong className="metric-value">{loading ? "—" : number(summary?.screenshots ?? 0)}</strong><span className="metric-sub">Stored Journal screenshots</span></article>
    </section>

    <section className="panel platform-admin-chart-panel platform-product-trend">
      <div className="platform-admin-section-heading"><div><h2>Journal activity</h2><p className="muted">Daily trade records created and distinct traders active</p></div><span className="badge info">{days} days</span></div>
      {loading ? <div className="loading">Loading product activity…</div> : data?.trade_trend.length ? <div className="platform-admin-bar-chart" role="img" aria-label={`Daily Journal trade creation over the last ${days} days`}>
        {data.trade_trend.map(point => <div className="platform-admin-bar-column" key={point.date} title={`${point.date}: ${point.trades_created} trades, ${point.active_traders} active traders`}>
          <span className="platform-admin-bar-value">{point.trades_created || ""}</span><div className="platform-admin-bar-track"><span style={{ height: `${Math.max(3, point.trades_created / maxTrades * 100)}%` }}/></div><small>{point.date.slice(5)}</small>
        </div>)}
      </div> : <div className="empty platform-admin-empty"><BarChart3 size={22}/><strong>No product activity yet</strong><span>Journal trade activity will appear when users begin recording trades.</span></div>}
    </section>

    <div className="grid platform-product-breakdown-grid">
      <BreakdownList title="Trade sources" description="How Journal records enter EdgeNest" rows={data?.trade_sources ?? []}/>
      <BreakdownList title="Asset classes" description="Recorded Journal trade distribution" rows={data?.asset_classes ?? []}/>
      <BreakdownList title="Account types" description="Active Journal account categories" rows={data?.account_types ?? []}/>
    </div>
    <footer className="platform-admin-footnote"><span>These are aggregate Journal and organization records. Trade counts are not OMS execution counts. This view intentionally excludes individual P&amp;L, account balances, trade details and personally identifiable trader data.</span></footer>
  </div>;
}
