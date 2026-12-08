"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { Activity, Clock3, RefreshCw, ShieldCheck, TrendingUp, Users } from "lucide-react";
import { apiRequest, ApiError } from "@/lib/api/client";

type Overview = {
  summary: {
    total_users: number;
    active_users: number;
    new_users: number;
    active_sessions: number;
    platform_admins: number;
    total_applications: number;
    pending_applications: number;
    approved_applications: number;
    rejected_applications: number;
  };
  registration_trend: { date: string; registrations: number }[];
  period_days: number;
  generated_at: string;
};

type OverviewResponse = { data: Overview };

const number = (value: number) => new Intl.NumberFormat().format(value);
const dateTime = (value: string) => new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(new Date(value));

export default function PlatformAdminOverviewPage() {
  const [data, setData] = useState<Overview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [days, setDays] = useState(30);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await apiRequest<OverviewResponse>(`/api/v1/platform-admin/overview?days=${days}`, { service: "identity" });
      setData(result.data);
    } catch (cause) {
      setError(cause instanceof ApiError && cause.status === 403
        ? "Your account does not have an active EdgeNest platform-administrator grant."
        : cause instanceof Error ? cause.message : "Unable to load platform metrics.");
    } finally {
      setLoading(false);
    }
  }, [days]);

  useEffect(() => { void load(); }, [load]);

  const maxRegistrations = useMemo(() => Math.max(1, ...(data?.registration_trend.map(point => point.registrations) ?? [0])), [data]);
  const summary = data?.summary;

  return (
    <div className="platform-admin">
      <header className="page-header platform-admin-header">
        <div>
          <span className="analytics-eyebrow">PLATFORM / OVERVIEW</span>
          <h1>Platform overview</h1>
          <p>Monitor EdgeNest user growth, account activity and early-access applications.</p>
        </div>
        <div className="platform-admin-header-actions">
          {data && <span className="muted platform-admin-updated">Updated {dateTime(data.generated_at)}</span>}
          <button type="button" className="btn" onClick={() => void load()} disabled={loading}>
            <RefreshCw size={14} className={loading ? "platform-admin-spin" : ""} /> Refresh
          </button>
        </div>
      </header>

      {error && <div className="error platform-admin-alert" role="alert"><strong>Overview unavailable</strong><span>{error}</span><button className="btn" onClick={() => void load()}>Try again</button></div>}

      <section className="grid grid-kpi platform-admin-kpis platform-admin-overview-kpis" aria-label="Platform metrics">
        <article className="panel metric">
          <span className="metric-label"><Users size={13} /> REGISTERED USERS</span>
          <strong className="metric-value">{loading ? "—" : number(summary?.total_users ?? 0)}</strong>
          <span className="metric-sub">{number(summary?.active_users ?? 0)} active accounts</span>
        </article>
        <article className="panel metric">
          <span className="metric-label"><TrendingUp size={13} /> NEW USERS · {days} DAYS</span>
          <strong className="metric-value platform-admin-approved">{loading ? "—" : number(summary?.new_users ?? 0)}</strong>
          <span className="metric-sub">New registrations in period</span>
        </article>
        <article className="panel metric">
          <span className="metric-label"><Activity size={13} /> ACTIVE SESSIONS</span>
          <strong className="metric-value">{loading ? "—" : number(summary?.active_sessions ?? 0)}</strong>
          <span className="metric-sub">Valid, non-expired sessions</span>
        </article>
        <article className="panel metric">
          <span className="metric-label"><ShieldCheck size={13} /> PLATFORM ADMINS</span>
          <strong className="metric-value">{loading ? "—" : number(summary?.platform_admins ?? 0)}</strong>
          <span className="metric-sub">Active platform grants</span>
        </article>
      </section>

      <div className="grid platform-admin-overview-grid">
        <section className="panel platform-admin-chart-panel">
          <div className="platform-admin-section-heading">
            <div><h2>Registration activity</h2><p className="muted">Daily new EdgeNest accounts</p></div>
            <select aria-label="Registration period" value={days} onChange={event => setDays(Number(event.target.value))}>
              <option value={7}>7 days</option><option value={30}>30 days</option><option value={90}>90 days</option>
            </select>
          </div>
          {loading ? <div className="loading">Loading registration history…</div> : data?.registration_trend.length ? (
            <div className="platform-admin-bar-chart" role="img" aria-label={`Daily user registrations over the last ${days} days`}>
              {data.registration_trend.map(point => (
                <div className="platform-admin-bar-column" key={point.date} title={`${point.date}: ${point.registrations} registrations`}>
                  <span className="platform-admin-bar-value">{point.registrations || ""}</span>
                  <div className="platform-admin-bar-track"><span style={{ height: `${Math.max(3, (point.registrations / maxRegistrations) * 100)}%` }} /></div>
                  <small>{point.date.slice(5)}</small>
                </div>
              ))}
            </div>
          ) : <div className="empty platform-admin-empty"><TrendingUp size={22}/><strong>No registration history yet</strong><span>New user registrations will appear here.</span></div>}
        </section>

        <section className="panel platform-admin-waitlist-summary">
          <div className="platform-admin-section-heading"><div><h2>Early access</h2><p className="muted">Waitlist application status</p></div><a className="btn" href="/admin/waitlist">Manage waitlist</a></div>
          <strong className="platform-admin-waitlist-total">{loading ? "—" : number(summary?.total_applications ?? 0)}</strong>
          <span className="muted">Total applications</span>
          <div className="platform-admin-status-row"><span><i className="platform-admin-status-dot pending" />Pending</span><strong>{loading ? "—" : number(summary?.pending_applications ?? 0)}</strong></div>
          <div className="platform-admin-status-row"><span><i className="platform-admin-status-dot approved" />Approved</span><strong>{loading ? "—" : number(summary?.approved_applications ?? 0)}</strong></div>
          <div className="platform-admin-status-row"><span><i className="platform-admin-status-dot rejected" />Rejected</span><strong>{loading ? "—" : number(summary?.rejected_applications ?? 0)}</strong></div>
        </section>
      </div>

      <footer className="platform-admin-footnote"><Clock3 size={15}/><span>Metrics are read from persisted identity, session and waitlist records. Trading-product adoption and infrastructure health will be added in their dedicated admin releases.</span></footer>
    </div>
  );
}
