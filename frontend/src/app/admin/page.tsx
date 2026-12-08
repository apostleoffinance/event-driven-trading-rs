"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { Search, RefreshCw, Check, X, Clock3, Users, ShieldCheck } from "lucide-react";
import { apiRequest, ApiError } from "@/lib/api/client";

type Application = {
  id: string;
  full_name: string;
  email: string;
  phone: string | null;
  telegram_id: string | null;
  country: string | null;
  primary_market: string | null;
  referral_code: string | null;
  status: "PENDING" | "APPROVED" | "REJECTED";
  created_at: string;
  reviewed_at: string | null;
  decision_reason: string | null;
};

type ListResponse = { data: Application[]; pagination: { limit: number; offset: number } };
type StatusFilter = "ALL" | "PENDING" | "APPROVED" | "REJECTED";

const dateTime = (value: string) => new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
}).format(new Date(value));

export default function PlatformAdminPage() {
  const [items, setItems] = useState<Application[]>([]);
  const [filter, setFilter] = useState<StatusFilter>("PENDING");
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [lastUpdated, setLastUpdated] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await apiRequest<ListResponse>(
        "/api/v1/platform-admin/waitlist?status=ALL&limit=100&offset=0",
        { service: "identity" },
      );
      setItems(result.data ?? []);
      setLastUpdated(new Date().toISOString());
    } catch (cause) {
      setItems([]);
      setError(cause instanceof ApiError && cause.status === 403
        ? "Your account is signed in but does not have an EdgeNest platform-administrator grant."
        : cause instanceof ApiError && cause.status === 404
          ? "The platform waitlist endpoint is not available through the API gateway yet. Confirm the latest gateway deployment is running."
          : cause instanceof Error ? cause.message : "Unable to load waitlist applications.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { void load(); }, [load]);

  const counts = useMemo(() => ({
    ALL: items.length,
    PENDING: items.filter(item => item.status === "PENDING").length,
    APPROVED: items.filter(item => item.status === "APPROVED").length,
    REJECTED: items.filter(item => item.status === "REJECTED").length,
  }), [items]);

  const visibleItems = useMemo(() => {
    const needle = search.trim().toLowerCase();
    return items.filter(item => {
      const statusMatch = filter === "ALL" || item.status === filter;
      const searchMatch = !needle || [
        item.full_name, item.email, item.country ?? "", item.primary_market ?? "",
        item.telegram_id ?? "", item.referral_code ?? "",
      ].some(value => value.toLowerCase().includes(needle));
      return statusMatch && searchMatch;
    });
  }, [filter, items, search]);

  async function decide(application: Application, decision: "APPROVED" | "REJECTED") {
    const action = decision === "APPROVED" ? "Approve" : "Reject";
    if (!window.confirm(`${action} the early-access application from ${application.full_name}?`)) return;
    const reason = window.prompt("Optional decision note (up to 500 characters):", "") ?? "";
    setBusyId(application.id);
    setError(null);
    setNotice(null);
    try {
      await apiRequest(`/api/v1/platform-admin/waitlist/${application.id}/decision`, {
        service: "identity",
        method: "POST",
        body: JSON.stringify({ status: decision, reason: reason.trim() || undefined }),
      });
      setNotice(`${application.full_name}'s application was ${decision.toLowerCase()}.`);
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The decision could not be saved.");
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div className="platform-admin">
      <header className="page-header platform-admin-header">
        <div>
          <span className="analytics-eyebrow">PLATFORM / ACCESS MANAGEMENT</span>
          <h1>Waitlist management</h1>
          <p>Review early-access applications and manage who can join EdgeNest.</p>
        </div>
        <div className="platform-admin-header-actions">
          {lastUpdated && <span className="muted platform-admin-updated">Updated {dateTime(lastUpdated)}</span>}
          <button type="button" className="btn" onClick={() => void load()} disabled={loading}>
            <RefreshCw size={14} className={loading ? "platform-admin-spin" : ""} />
            Refresh
          </button>
        </div>
      </header>

      <section className="grid grid-kpi platform-admin-kpis" aria-label="Waitlist summary">
        <article className="panel metric">
          <span className="metric-label"><Users size={13} /> TOTAL APPLICATIONS</span>
          <strong className="metric-value">{loading ? "—" : counts.ALL}</strong>
          <span className="metric-sub">Applications received</span>
        </article>
        <article className="panel metric">
          <span className="metric-label"><Clock3 size={13} /> PENDING REVIEW</span>
          <strong className="metric-value platform-admin-pending">{loading ? "—" : counts.PENDING}</strong>
          <span className="metric-sub">Awaiting a decision</span>
        </article>
        <article className="panel metric">
          <span className="metric-label"><Check size={13} /> APPROVED</span>
          <strong className="metric-value platform-admin-approved">{loading ? "—" : counts.APPROVED}</strong>
          <span className="metric-sub">Approved applications</span>
        </article>
        <article className="panel metric">
          <span className="metric-label"><ShieldCheck size={13} /> REJECTED</span>
          <strong className="metric-value">{loading ? "—" : counts.REJECTED}</strong>
          <span className="metric-sub">Declined applications</span>
        </article>
      </section>

      {error && <div className="error platform-admin-alert" role="alert"><strong>Unable to load waitlist</strong><span>{error}</span><button className="btn" onClick={() => void load()}>Try again</button></div>}
      {notice && <div className="platform-admin-notice" role="status">{notice}</div>}

      <section className="panel platform-admin-list-panel">
        <div className="platform-admin-list-heading">
          <div>
            <h2>Applications</h2>
            <p className="muted">{loading ? "Retrieving applications…" : `${visibleItems.length} of ${items.length} applications`}</p>
          </div>
          <label className="platform-admin-search">
            <Search size={15} aria-hidden="true" />
            <input value={search} onChange={event => setSearch(event.target.value)} placeholder="Search name, email, country…" aria-label="Search applications" />
          </label>
        </div>

        <div className="tabs platform-admin-tabs" role="tablist" aria-label="Filter applications">
          {(["PENDING", "APPROVED", "REJECTED", "ALL"] as StatusFilter[]).map(status => (
            <button key={status} type="button" role="tab" aria-selected={filter === status} className={`tab${filter === status ? " active" : ""}`} onClick={() => setFilter(status)}>
              {status === "ALL" ? "All" : status.charAt(0) + status.slice(1).toLowerCase()}
              <span className="platform-admin-tab-count">{loading ? "—" : counts[status]}</span>
            </button>
          ))}
        </div>

        {loading ? (
          <div className="loading" role="status">Loading waitlist applications…</div>
        ) : error ? null : visibleItems.length === 0 ? (
          <div className="empty platform-admin-empty">
            <Users size={24} />
            <strong>{search ? "No matching applications" : filter === "PENDING" ? "You're all caught up" : "No applications in this view"}</strong>
            <span>{search ? "Try a different search term." : filter === "PENDING" ? "There are no applications awaiting review." : "Applications will appear here when they are submitted."}</span>
          </div>
        ) : (
          <div className="data-table-wrap">
            <table className="data-table platform-admin-table">
              <thead><tr><th>APPLICANT</th><th>COUNTRY</th><th>MARKET</th><th>SUBMITTED</th><th>STATUS</th><th><span className="sr-only">Actions</span></th></tr></thead>
              <tbody>
                {visibleItems.map(item => (
                  <tr key={item.id}>
                    <td>
                      <div className="platform-admin-applicant"><strong>{item.full_name}</strong><a href={`mailto:${item.email}`}>{item.email}</a></div>
                      <details className="platform-admin-details">
                        <summary>Application details</summary>
                        <dl>
                          <div><dt>Phone</dt><dd>{item.phone || "—"}</dd></div>
                          <div><dt>Telegram</dt><dd>{item.telegram_id || "—"}</dd></div>
                          <div><dt>Referral code</dt><dd>{item.referral_code || "—"}</dd></div>
                          {item.reviewed_at && <div><dt>Reviewed</dt><dd>{dateTime(item.reviewed_at)}</dd></div>}
                          {item.decision_reason && <div><dt>Decision note</dt><dd>{item.decision_reason}</dd></div>}
                        </dl>
                      </details>
                    </td>
                    <td>{item.country || "—"}</td>
                    <td>{item.primary_market || "—"}</td>
                    <td>{dateTime(item.created_at)}</td>
                    <td><span className={`badge ${item.status === "APPROVED" ? "ok" : item.status === "REJECTED" ? "bad" : "warn"}`}>{item.status}</span></td>
                    <td>
                      {item.status === "PENDING" ? (
                        <div className="platform-admin-actions">
                          <button type="button" className="btn platform-admin-reject" onClick={() => void decide(item, "REJECTED")} disabled={busyId === item.id} aria-label={`Reject ${item.full_name}`}><X size={14} /> Reject</button>
                          <button type="button" className="btn primary platform-admin-approve" onClick={() => void decide(item, "APPROVED")} disabled={busyId === item.id} aria-label={`Approve ${item.full_name}`}>{busyId === item.id ? "Saving…" : <><Check size={14} /> Approve</>}</button>
                        </div>
                      ) : <span className="muted">Reviewed</span>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <footer className="platform-admin-footnote">
        <ShieldCheck size={15} />
        <span>Platform administration is separate from organisation OWNER and ADMIN roles. Decisions are recorded in the platform audit trail. Approval enforcement and invitation activation remain separate release milestones.</span>
      </footer>
    </div>
  );
}
