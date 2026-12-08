"use client";

import { useCallback, useEffect, useState } from "react";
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

const panel: React.CSSProperties = { background: "var(--surface, #111827)", border: "1px solid var(--border, #263244)", borderRadius: 14, padding: 20 };
const button: React.CSSProperties = { border: "1px solid var(--border, #475569)", borderRadius: 8, padding: "9px 13px", background: "transparent", color: "inherit", cursor: "pointer" };

export default function PlatformAdminPage() {
  const [status, setStatus] = useState("PENDING");
  const [items, setItems] = useState<Application[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await apiRequest<ListResponse>(`/api/v1/platform-admin/waitlist?status=${status}&limit=100&offset=0`, { service: "identity" });
      setItems(result.data ?? []);
    } catch (cause) {
      setError(cause instanceof ApiError && cause.status === 403
        ? "This account does not have an EdgeNest platform-admin grant."
        : cause instanceof Error ? cause.message : "Unable to load applications.");
    } finally {
      setLoading(false);
    }
  }, [status]);

  useEffect(() => { void load(); }, [load]);

  async function decide(application: Application, decision: "APPROVED" | "REJECTED") {
    const confirmed = window.confirm(`${decision === "APPROVED" ? "Approve" : "Reject"} the waitlist application from ${application.full_name}?`);
    if (!confirmed) return;
    setBusyId(application.id);
    setError(null);
    setNotice(null);
    try {
      await apiRequest(`/api/v1/platform-admin/waitlist/${application.id}/decision`, {
        service: "identity",
        method: "POST",
        body: JSON.stringify({ status: decision, reason: "Reviewed by EdgeNest platform administrator." }),
      });
      setNotice(`Application ${decision.toLowerCase()}.`);
      await load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The decision could not be saved.");
    } finally {
      setBusyId(null);
    }
  }

  return (
    <main style={{ maxWidth: 1180, margin: "0 auto", padding: "32px 24px", color: "var(--foreground, #f8fafc)" }}>
      <header style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 16, flexWrap: "wrap", marginBottom: 24 }}>
        <div>
          <p style={{ color: "#F58220", fontSize: 12, fontWeight: 700, letterSpacing: "0.14em" }}>EDGENEST / INTERNAL</p>
          <h1 style={{ fontSize: 30, fontWeight: 750, margin: "6px 0" }}>Platform administration</h1>
          <p style={{ color: "var(--muted, #94a3b8)", margin: 0 }}>Review early-access applications and record platform decisions.</p>
        </div>
        <button style={button} onClick={() => void load()} disabled={loading}>Refresh</button>
      </header>

      <section style={{ ...panel, marginBottom: 18, display: "flex", gap: 12, alignItems: "center", flexWrap: "wrap" }}>
        <strong>Waitlist applications</strong>
        <span style={{ color: "var(--muted, #94a3b8)" }}>{items.length} shown</span>
        <select aria-label="Filter applications" value={status} onChange={event => setStatus(event.target.value)} style={{ ...button, marginLeft: "auto" }}>
          <option value="PENDING">Pending</option>
          <option value="APPROVED">Approved</option>
          <option value="REJECTED">Rejected</option>
          <option value="ALL">All applications</option>
        </select>
      </section>

      {error && <p role="alert" style={{ ...panel, borderColor: "#b45309", color: "#fbbf24" }}>{error}</p>}
      {notice && <p role="status" style={{ ...panel, borderColor: "#15803d", color: "#86efac" }}>{notice}</p>}
      {loading ? <p>Loading applications…</p> : items.length === 0 ? (
        <section style={panel}><h2 style={{ marginTop: 0 }}>No applications found</h2><p style={{ color: "var(--muted, #94a3b8)" }}>There are no applications in this view yet.</p></section>
      ) : (
        <div style={{ display: "grid", gap: 14 }}>
          {items.map(item => (
            <article key={item.id} style={panel}>
              <div style={{ display: "flex", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
                <div>
                  <h2 style={{ fontSize: 18, margin: "0 0 5px" }}>{item.full_name}</h2>
                  <a href={`mailto:${item.email}`} style={{ color: "#7dd3fc" }}>{item.email}</a>
                </div>
                <span style={{ fontSize: 12, fontWeight: 700, letterSpacing: "0.08em", color: item.status === "APPROVED" ? "#86efac" : item.status === "REJECTED" ? "#fca5a5" : "#fdba74" }}>{item.status}</span>
              </div>
              <dl style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit,minmax(160px,1fr))", gap: "12px 20px", margin: "18px 0" }}>
                <div><dt style={{ color: "var(--muted, #94a3b8)", fontSize: 12 }}>Country</dt><dd>{item.country || "—"}</dd></div>
                <div><dt style={{ color: "var(--muted, #94a3b8)", fontSize: 12 }}>Primary market</dt><dd>{item.primary_market || "—"}</dd></div>
                <div><dt style={{ color: "var(--muted, #94a3b8)", fontSize: 12 }}>Phone</dt><dd>{item.phone || "—"}</dd></div>
                <div><dt style={{ color: "var(--muted, #94a3b8)", fontSize: 12 }}>Telegram</dt><dd>{item.telegram_id || "—"}</dd></div>
                <div><dt style={{ color: "var(--muted, #94a3b8)", fontSize: 12 }}>Referral code</dt><dd>{item.referral_code || "—"}</dd></div>
                <div><dt style={{ color: "var(--muted, #94a3b8)", fontSize: 12 }}>Submitted</dt><dd>{new Date(item.created_at).toLocaleString()}</dd></div>
              </dl>
              {item.decision_reason && <p style={{ color: "var(--muted, #94a3b8)" }}>Decision note: {item.decision_reason}</p>}
              {item.status === "PENDING" && (
                <div style={{ display: "flex", gap: 10, justifyContent: "flex-end" }}>
                  <button style={button} disabled={busyId === item.id} onClick={() => void decide(item, "REJECTED")}>Reject</button>
                  <button style={{ ...button, background: "#F58220", borderColor: "#F58220", color: "#111827", fontWeight: 700 }} disabled={busyId === item.id} onClick={() => void decide(item, "APPROVED")}>{busyId === item.id ? "Saving…" : "Approve"}</button>
                </div>
              )}
            </article>
          ))}
        </div>
      )}
      <p style={{ color: "var(--muted, #94a3b8)", fontSize: 12, marginTop: 24 }}>Platform grants are separate from organisation OWNER and ADMIN roles. Approval decisions are audited. Workspace approval enforcement and invitation activation are a later milestone.</p>
    </main>
  );
}
