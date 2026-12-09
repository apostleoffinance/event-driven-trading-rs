"use client";

import { useState } from "react";
import { useQueryClient, useMutation } from "@tanstack/react-query";
import { apiRequest } from "@/lib/api/client";
import { useQuery } from "@tanstack/react-query";

import { GradientAccountCard } from "@/components/data-display/GradientAccountCard";
import { MetricCard } from "@/components/data-display/MetricCard";
import { Archive, ChevronDown, Pencil, Trash2 } from "lucide-react";
import { PageHeader } from "@/components/layout/PageHeader";
import { formatPct } from "@/lib/format";
import { formatPerformanceValue, usePerformanceDisplay } from "@/features/performance/PerformanceDisplayProvider";
import { getRepositories } from "@/lib/repositories";
import { journalApi } from "@/lib/api/journal";

export default function AccountsPage() {
  const { mode: performanceMode } = usePerformanceDisplay();
  const queryClient = useQueryClient();
  const [createOpen, setCreateOpen] = useState(false);
  const [editOpen, setEditOpen] = useState(false);
  const [editName, setEditName] = useState("");
  const [editCapital, setEditCapital] = useState("");
  const [editEquity, setEditEquity] = useState("");
  const [editError, setEditError] = useState<string | null>(null);
  const [accountName, setAccountName] = useState("My Paper Account");
  const [initialCapital, setInitialCapital] = useState("10000");
  const [initialEquity, setInitialEquity] = useState("10000");
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState<string | null>(null);
  const [selectedExecutionAccountId, setSelectedExecutionAccountId] = useState("");
  const [selectedJournalAccountId, setSelectedJournalAccountId] = useState("");
  const [journalEditOpen, setJournalEditOpen] = useState(false);
  const [journalEditName, setJournalEditName] = useState("");
  const [journalEditBroker, setJournalEditBroker] = useState("");
  const [journalEditType, setJournalEditType] = useState("personal");
  const [journalEditCurrency, setJournalEditCurrency] = useState("USD");
  const [journalEditBalance, setJournalEditBalance] = useState("");
  const [journalEditError, setJournalEditError] = useState<string | null>(null);
  const { data: journalAccounts = [], isLoading: journalLoading } = useQuery({ queryKey: ["journal","accounts"], queryFn: journalApi.listAccounts });
  const journalEditMutation = useMutation({
    mutationFn: (input:{id:string;name:string;broker:string;account_type:string;currency:string;initial_balance:string}) => journalApi.updateAccount(input.id,{name:input.name,broker:input.broker || null,account_type:input.account_type,currency:input.currency,initial_balance:input.initial_balance}),
    onSuccess: async () => {
      await Promise.all([
        queryClient.invalidateQueries({queryKey:["journal","accounts"]}),
        queryClient.invalidateQueries({queryKey:["journal","portfolio"]}),
        queryClient.invalidateQueries({queryKey:["journal","trades"]}),
        queryClient.invalidateQueries({queryKey:["journal","analytics"]}),
      ]);
      setJournalEditOpen(false); setJournalEditError(null);
    },
    onError: error => setJournalEditError(error instanceof Error ? error.message : "Journal account update failed."),
  });
  const linkMutation = useMutation({ mutationFn: ({id, linkedId}:{id:string;linkedId:string|null}) => journalApi.linkTradingAccount(id, linkedId), onSuccess: async () => { await queryClient.invalidateQueries({queryKey:["journal","accounts"]}); await queryClient.invalidateQueries({queryKey:["journal","portfolio"]}); } });
  const archiveMutation = useMutation({ mutationFn: (id:string) => journalApi.archiveAccount(id), onSuccess: async () => { await queryClient.invalidateQueries({queryKey:["journal","accounts"]}); await queryClient.invalidateQueries({queryKey:["journal","portfolio"]}); await queryClient.invalidateQueries({queryKey:["journal","trades"]}); setSelectedJournalAccountId(""); } });
  const permanentDeleteMutation = useMutation({
    mutationFn: ({id,confirmationName,reason}:{id:string;confirmationName:string;reason:string}) => journalApi.permanentlyDeleteAccount(id,confirmationName,reason),
    onSuccess: async () => { await queryClient.invalidateQueries({queryKey:["journal","accounts"]}); await queryClient.invalidateQueries({queryKey:["journal","portfolio"]}); await queryClient.invalidateQueries({queryKey:["journal","trades"]}); setSelectedJournalAccountId(""); }
  });
  const { data = [], isLoading, isError, error } = useQuery({
    queryKey: ["accounts"],
    queryFn: () => getRepositories().accounts.listAccounts(),
  });

  const featuredAccount = data.find((account)=>account.id===selectedExecutionAccountId) ?? data[0];
  const editMutation = useMutation({
    mutationFn: (input: {id:string;name:string;capital:string;equity:string}) => apiRequest(`/api/v1/trading/accounts/${encodeURIComponent(input.id)}`, { method:"PUT", body:JSON.stringify({name:input.name,capital:input.capital,equity:input.equity}) }),
    onSuccess: async () => {
      await queryClient.invalidateQueries({queryKey:["accounts"]});
      await queryClient.invalidateQueries({queryKey:["portfolio"]});
      await queryClient.invalidateQueries({queryKey:["risk","overview"]});
      setEditOpen(false);
      setEditError(null);
    },
    onError: (error) => setEditError(error instanceof Error ? error.message : "Account update failed.")
  });
  const openJournalAccountEditor = (account: (typeof journalAccounts)[number]) => {
    setJournalEditName(account.name); setJournalEditBroker(account.broker ?? "");
    setJournalEditType(account.account_type); setJournalEditCurrency(account.currency);
    setJournalEditBalance(account.initial_balance); setJournalEditError(null); setJournalEditOpen(true);
  };
  const openAccountEditor = () => {
    if (!featuredAccount || featuredAccount.environment !== "PAPER" || featuredAccount.type !== "Simulated") return;
    setEditName(featuredAccount.name);
    setEditCapital(String(featuredAccount.startingCapital ?? featuredAccount.balance));
    setEditEquity(String(featuredAccount.equity));
    setEditError(null);
    setEditOpen(true);
  };
  const decommissionMutation = useMutation({
    mutationFn: (input: {id:string;confirmationName:string;reason:string}) => apiRequest<void>(`/api/v1/trading/accounts/${encodeURIComponent(input.id)}/decommission`, { method:'DELETE', body:JSON.stringify({confirmation_name:input.confirmationName,reason:input.reason}) }),
    onSuccess: async () => { await queryClient.invalidateQueries({queryKey:['accounts']}); await queryClient.invalidateQueries({queryKey:['portfolio']}); await queryClient.invalidateQueries({queryKey:['positions']}); await queryClient.invalidateQueries({queryKey:['orders']}); setSelectedExecutionAccountId(''); }
  });
  const confirmExecutionAccountRemoval = () => {
    if (!featuredAccount) return;
    const confirmationName = window.prompt('Type the exact account name to remove it from this workspace. Open positions, pending orders, active strategies and broker links must be cleared first. History is retained.\n\n' + featuredAccount.name);
    if (confirmationName === null) return;
    if (confirmationName !== featuredAccount.name) { window.alert('Account name did not match. Nothing was changed.'); return; }
    const reason = window.prompt('Reason for removing this trading account:');
    if (reason === null) return;
    decommissionMutation.mutate({id:featuredAccount.id,confirmationName,reason});
  };

  return (
    <div className="accounts-workspace">
      <PageHeader
        title="Accounts"
        description="Manage accounts, balances and equity."
      />
      {featuredAccount ? (
        <section className="accounts-featured-grid" aria-label="Account snapshot">
          <GradientAccountCard eyebrow={featuredAccount.environment + " ACCOUNT"} title={featuredAccount.name}>
            <div className="account-featured-meta">{featuredAccount.type} · {featuredAccount.venueName} · {featuredAccount.status}</div>
            <div className="account-featured-equity-label">Account equity</div>
            <div className="account-featured-equity">{formatPerformanceValue(featuredAccount.equity,"USD",performanceMode)}</div>
            <div className="account-featured-footer"><span>Account capital <strong>{formatPerformanceValue(featuredAccount.startingCapital ?? featuredAccount.balance,"USD",performanceMode)}</strong></span><span>Account balance <strong>{formatPerformanceValue(featuredAccount.balance,"USD",performanceMode)}</strong></span><span>Available capital <strong>{formatPerformanceValue(featuredAccount.availableCapital,"USD",performanceMode)}</strong></span></div>
          </GradientAccountCard>
          <div className="account-featured-metrics">
            <MetricCard label="DAILY P&L" value={formatPerformanceValue(featuredAccount.dailyPnl,"USD",performanceMode)} tone={Number(featuredAccount.dailyPnl) >= 0 ? "positive" : "negative"} sub="Reported account value" help="The account’s profit or loss for the current day, based on the value reported by the connected account." />
            <MetricCard label="UNREALIZED P&L" value={formatPerformanceValue(featuredAccount.unrealizedPnl, "USD", performanceMode)} tone={Number(featuredAccount.unrealizedPnl) >= 0 ? "positive" : "negative"} sub="Current open-position P&L" help="The profit or loss on trades that are still open. It can change until those trades are closed." />
            <MetricCard label="DRAWDOWN" value={formatPct(featuredAccount.drawdownPct)} sub="Reported account drawdown" help="How far the account has fallen from its previous high, shown as a percentage." />
            <MetricCard label="OPEN POSITIONS" value={String(featuredAccount.openPositionCount)} sub="Current account positions" help="The number of trades that are currently open in this account." />
          </div>
        </section>
      ) : null}
      <section className="panel accounts-picker-panel" aria-label="Execution account selector">
        <div className="accounts-picker-heading"><div><span className="metric-label">EXECUTION ACCOUNTS</span><p className="metric-sub">Choose an account to view its snapshot above.</p></div><div className="accounts-execution-actions"><label className="accounts-select-wrap"><span className="sr-only">Select execution account</span><select className="input accounts-select" value={featuredAccount?.id ?? ""} disabled={!data.length} onChange={(event)=>setSelectedExecutionAccountId(event.target.value)}><option value="" disabled>Select an account</option>{data.map((account)=><option key={account.id} value={account.id}>{account.name} · {account.venueName}</option>)}</select><ChevronDown size={15} aria-hidden="true"/></label><button type="button" className="icon-button" title="Edit selected Paper Account" aria-label="Edit selected Paper Account" disabled={!featuredAccount || featuredAccount.environment !== "PAPER" || featuredAccount.type !== "Simulated"} onClick={openAccountEditor}><Pencil size={16}/></button><button type="button" className="icon-button danger-icon-button" title="Remove selected trading account" aria-label="Remove selected trading account" disabled={!featuredAccount || decommissionMutation.isPending} onClick={confirmExecutionAccountRemoval}><Trash2 size={16}/></button></div></div>
        {decommissionMutation.isError ? <p className="error" role="alert">{(decommissionMutation.error as Error).message}</p> : null}
        {decommissionMutation.isSuccess ? <p className="metric-sub" role="status">Trading account removed from this workspace. Historical records have been preserved.</p> : null}
        {isLoading ? <div className="loading">Loading trading accounts…</div> : isError ? <div className="error" role="alert">{(error as Error).message ?? "Failed to load trading accounts."}</div> : data.length===0 ? <p className="metric-sub">No execution accounts are available in this workspace yet. You can create a Paper Account, or ask your organization owner to check whether an existing account has been assigned to this workspace.</p> : <div className="accounts-picker-meta"><span>{data.length} account{data.length===1?"":"s"} available</span><span>{featuredAccount?.environment ?? "—"} environment</span><span>{featuredAccount?.status ?? "—"}</span></div>}
      </section>
      <section className="panel accounts-journal-panel" style={{ marginTop: 14 }}>
        <div className="accounts-picker-heading"><div><div className="panel-title">JOURNAL ACCOUNTS</div><p className="metric-sub">Select an account to manage its ledger and trading-account link. Archiving preserves its historical records.</p></div>
          <label className="accounts-select-wrap"><span className="sr-only">Select Journal account</span><select className="input accounts-select" value={selectedJournalAccountId || journalAccounts.find((a)=>!a.archived)?.id || ""} onChange={(event)=>setSelectedJournalAccountId(event.target.value)} disabled={journalLoading || journalAccounts.filter((a)=>!a.archived).length===0}><option value="" disabled>Select a Journal account</option>{journalAccounts.filter((a)=>!a.archived).map((account)=><option key={account.id} value={account.id}>{account.name} · {account.account_type}</option>)}</select><ChevronDown size={15} aria-hidden="true"/></label>
        </div>
        {journalLoading ? <div className="loading">Loading Journal accounts…</div> : (() => { const activeJournalAccounts=journalAccounts.filter((a)=>!a.archived); const account=activeJournalAccounts.find((a)=>a.id===selectedJournalAccountId) ?? activeJournalAccounts[0]; return !account ? <p className="metric-sub">No active Journal accounts found.</p> : <div className="journal-account-detail">
          <div className="journal-account-detail-main"><div><span className="metric-label">SELECTED JOURNAL ACCOUNT</span><h3>{account.name}</h3><p className="metric-sub">{account.account_type} · {account.broker || "No broker specified"} · {account.currency}</p></div><div className="journal-account-balance"><span className="metric-label">INITIAL BALANCE</span><strong>{formatPerformanceValue(account.initial_balance,account.currency,performanceMode)}</strong></div></div>
          <div className="journal-account-detail-footer"><label className="journal-account-link-field"><span className="metric-label">LINKED TRADING ACCOUNT</span><select aria-label={`Trading account for ${account.name}`} className="input" value={account.linked_trading_account_id || ""} disabled={linkMutation.isPending} onChange={(event)=>linkMutation.mutate({id:account.id,linkedId:event.target.value || null})}><option value="">Journal only — not linked</option>{data.map((trading)=><option key={trading.id} value={trading.id}>{trading.name} · {trading.venueName}</option>)}</select></label><div className="journal-account-actions">
            <button type="button" className="icon-button" title={`Edit ${account.name}`} aria-label={`Edit Journal account ${account.name}`} disabled={journalEditMutation.isPending} onClick={()=>openJournalAccountEditor(account)}><Pencil size={16}/></button>
            <button type="button" className="icon-button danger-icon-button" title={`Archive ${account.name}`} aria-label={`Archive Journal account ${account.name}`} disabled={archiveMutation.isPending || permanentDeleteMutation.isPending} onClick={()=>{if(window.confirm(`Archive “${account.name}”? Its trades, screenshots and historical records will be preserved. You can no longer add trades to this account.`))archiveMutation.mutate(account.id);}}><Archive size={16}/></button>
            <button type="button" className="icon-button danger-icon-button" title={`Permanently delete ${account.name}`} aria-label={`Permanently delete Journal account ${account.name}`} disabled={archiveMutation.isPending || permanentDeleteMutation.isPending} onClick={()=>{
              const confirmationName=window.prompt(`Permanent deletion is only allowed for an empty, unlinked Journal account. Type the exact account name to continue:\\n\\n${account.name}`);
              if(confirmationName===null)return;
              if(confirmationName!==account.name){window.alert("The account name did not match. Nothing was deleted.");return;}
              const reason=window.prompt("Why are you permanently deleting this empty Journal account?");
              if(reason===null)return;
              permanentDeleteMutation.mutate({id:account.id,confirmationName,reason});
            }}><Trash2 size={16}/></button>
          </div></div>
        </div>; })()}
        {linkMutation.isError ? <p className="error" role="alert">{(linkMutation.error as Error).message}</p> : null}
        {archiveMutation.isError ? <p className="error" role="alert">{(archiveMutation.error as Error).message}</p> : null}
        {permanentDeleteMutation.isError ? <p className="error" role="alert">{(permanentDeleteMutation.error as Error).message}</p> : null}
        {linkMutation.isSuccess ? <p className="metric-sub" role="status">Account link updated.</p> : null}
        {archiveMutation.isSuccess ? <p className="metric-sub" role="status">Journal account archived. Its historical records remain preserved.</p> : null}
        {permanentDeleteMutation.isSuccess ? <p className="metric-sub" role="status">Empty Journal account permanently deleted.</p> : null}
      </section>

      {journalEditOpen ? (
        <>
          <button type="button" className="drawer-backdrop" aria-label="Close Journal account editor" onClick={()=>setJournalEditOpen(false)} />
          <aside className="drawer" role="dialog" aria-modal="true" aria-label="Edit Journal account">
            <h2 style={{marginTop:0,fontSize:16,fontWeight:500}}>Edit Journal Account</h2>
            <p className="metric-sub">Update the account profile or correct its opening capital. Existing trades and linked trading-account history are preserved.</p>
            <form onSubmit={event=>{event.preventDefault();const account=journalAccounts.find(a=>a.id===(selectedJournalAccountId || journalAccounts.find(a=>!a.archived)?.id));if(!account)return;journalEditMutation.mutate({id:account.id,name:journalEditName.trim(),broker:journalEditBroker.trim(),account_type:journalEditType,currency:journalEditCurrency.trim().toUpperCase(),initial_balance:journalEditBalance});}}>
              <label className="metric-label" htmlFor="journal-edit-name">Account name</label>
              <input id="journal-edit-name" className="input" style={{width:"100%",padding:8,marginBottom:10}} value={journalEditName} maxLength={100} onChange={e=>setJournalEditName(e.target.value)} required />
              <label className="metric-label" htmlFor="journal-edit-broker">Broker / firm</label>
              <input id="journal-edit-broker" className="input" style={{width:"100%",padding:8,marginBottom:10}} value={journalEditBroker} maxLength={100} onChange={e=>setJournalEditBroker(e.target.value)} placeholder="Broker or prop firm" />
              <label className="metric-label" htmlFor="journal-edit-type">Account type</label>
              <select id="journal-edit-type" className="input" style={{width:"100%",padding:8,marginBottom:10}} value={journalEditType} onChange={e=>setJournalEditType(e.target.value)}>{["personal","prop","challenge","funded","demo"].map(v=><option key={v} value={v}>{v.charAt(0).toUpperCase()+v.slice(1)}</option>)}</select>
              <label className="metric-label" htmlFor="journal-edit-currency">Currency</label>
              <input id="journal-edit-currency" className="input" style={{width:"100%",padding:8,marginBottom:10}} value={journalEditCurrency} maxLength={3} onChange={e=>setJournalEditCurrency(e.target.value.toUpperCase())} pattern="[A-Za-z]{3}" required />
              <label className="metric-label" htmlFor="journal-edit-balance">Initial balance / capital</label>
              <input id="journal-edit-balance" className="input num" style={{width:"100%",padding:8,marginBottom:6}} type="number" min="0" step="0.01" value={journalEditBalance} onChange={e=>setJournalEditBalance(e.target.value)} required />
              <small className="metric-sub">Changing initial balance updates the Journal account's opening capital; it does not rewrite trade records.</small>
              {journalEditError ? <p className="error" role="alert">{journalEditError}</p> : null}
              <div style={{display:"flex",gap:8,marginTop:16}}>
                <button className="btn primary" type="submit" disabled={journalEditMutation.isPending || !journalEditName.trim() || !/^[A-Za-z]{3}$/.test(journalEditCurrency) || Number(journalEditBalance)<0}>{journalEditMutation.isPending?"Saving…":"Save changes"}</button>
                <button className="btn" type="button" disabled={journalEditMutation.isPending} onClick={()=>setJournalEditOpen(false)}>Cancel</button>
              </div>
            </form>
          </aside>
        </>
      ) : null}
      {editOpen && featuredAccount ? (
        <>
          <button type="button" className="drawer-backdrop" aria-label="Close account editor" onClick={() => setEditOpen(false)} />
          <aside className="drawer" role="dialog" aria-modal="true" aria-label="Edit paper account">
            <h2 style={{ marginTop: 0, fontSize: 16, fontWeight: 500 }}>Edit Paper Account</h2>
            <p className="metric-sub">Update account capital after a top-up, or correct the current equity. This is for manually managed Paper Accounts only.</p>
            <form onSubmit={(event) => { event.preventDefault(); editMutation.mutate({id:featuredAccount.id,name:editName.trim(),capital:editCapital,equity:editEquity}); }}>
              <label className="metric-label" htmlFor="edit-paper-account-name">Account name</label>
              <input id="edit-paper-account-name" className="input" style={{ width:"100%",padding:8,marginBottom:10 }} value={editName} maxLength={80} onChange={(event)=>setEditName(event.target.value)} required />
              <label className="metric-label" htmlFor="edit-paper-account-capital">Account capital / balance</label>
              <input id="edit-paper-account-capital" className="input num" style={{ width:"100%",padding:8,marginBottom:10 }} type="number" min="0.01" step="0.01" value={editCapital} onChange={(event)=>setEditCapital(event.target.value)} required />
              <label className="metric-label" htmlFor="edit-paper-account-equity">Current equity</label>
              <input id="edit-paper-account-equity" className="input num" style={{ width:"100%",padding:8,marginBottom:6 }} type="number" min="0.01" step="0.01" value={editEquity} onChange={(event)=>setEditEquity(event.target.value)} required />
              <small className="metric-sub">Capital updates the account&apos;s recorded balance and capital base. Equity is updated independently. Peak equity will not be reduced by an edit.</small>
              {editError ? <div className="error" role="alert">{editError}</div> : null}
              <div style={{display:"flex",gap:8,marginTop:16}}>
                <button className="btn primary" type="submit" disabled={editMutation.isPending}>{editMutation.isPending ? "Saving…" : "Save changes"}</button>
                <button className="btn" type="button" disabled={editMutation.isPending} onClick={()=>setEditOpen(false)}>Cancel</button>
              </div>
            </form>
          </aside>
        </>
      ) : null}
      {createOpen ? (
        <>
          <button type="button" className="drawer-backdrop" aria-label="Close account creation" onClick={() => setCreateOpen(false)} />
          <aside className="drawer" role="dialog" aria-label="Create paper account">
            <h2 style={{ marginTop: 0, fontSize: 16, fontWeight: 500 }}>Create Paper Account</h2>
            <p className="metric-sub">This creates a PAPER-only simulated account. It does not connect a broker or enable live execution.</p>
            <form onSubmit={async (event) => {
              event.preventDefault();
              setCreating(true);
              setCreateError(null);
              try {
                await apiRequest("/api/v1/trading/accounts", {
                  method: "POST",
                  body: JSON.stringify({ name: accountName, initial_capital: initialCapital, initial_equity: initialEquity, environment: "PAPER" }),
                });
                await queryClient.invalidateQueries({ queryKey: ["accounts"] });
                await queryClient.invalidateQueries({ queryKey: ["risk", "overview"] });
                await queryClient.invalidateQueries({ queryKey: ["portfolio"] });
                setCreateOpen(false);
              } catch (e) {
                setCreateError(e instanceof Error ? e.message : "Account creation failed.");
              } finally {
                setCreating(false);
              }
            }}>
              <label className="metric-label" htmlFor="paper-account-name">Account name</label>
              <input id="paper-account-name" className="input" style={{ width: "100%", padding: 8, border: "1px solid var(--border)", background: "var(--panel)", borderRadius: 6, marginBottom: 8 }} value={accountName} maxLength={80} onChange={(e) => setAccountName(e.target.value)} required />
              <label className="metric-label" htmlFor="paper-account-capital" style={{ marginTop: 12 }}>Starting capital (account currency)</label>
              <input id="paper-account-capital" className="input num" style={{ width: "100%", padding: 8, border: "1px solid var(--border)", background: "var(--panel)", borderRadius: 6, marginBottom: 8 }} type="number" min="0.01" step="0.01" value={initialCapital} onChange={(e) => { const value=e.target.value; setInitialCapital(value); if(initialEquity===initialCapital)setInitialEquity(value); }} required />
              <label className="metric-label" htmlFor="paper-account-equity" style={{ marginTop: 12 }}>Current equity (account currency)</label>
              <input id="paper-account-equity" className="input num" style={{ width: "100%", padding: 8, border: "1px solid var(--border)", background: "var(--panel)", borderRadius: 6, marginBottom: 4 }} type="number" min="0.01" step="0.01" value={initialEquity} onChange={(e) => setInitialEquity(e.target.value)} required />
              <small className="metric-sub">Set this to the account&apos;s current equity. It defaults to starting capital for a new account.</small>
              {createError ? <div className="error" role="alert">{createError}</div> : null}
              <div style={{ display: "flex", gap: 8, marginTop: 16 }}>
                <button className="btn primary" type="submit" disabled={creating}>{creating ? "Creating…" : "Create account"}</button>
                <button className="btn" type="button" disabled={creating} onClick={() => setCreateOpen(false)}>Cancel</button>
              </div>
            </form>
          </aside>
        </>
      ) : null}
    </div>
  );
}
