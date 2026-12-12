"use client";

import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { journalApi, type JournalAccount } from "@/lib/api/journal";

export function JournalCashLedger({ accounts }: { accounts: JournalAccount[] }) {
  const qc = useQueryClient();
  const activeAccounts = useMemo(() => accounts.filter(account => !account.archived), [accounts]);
  const [accountId, setAccountId] = useState("");
  const selectedId = activeAccounts.some(account => account.id === accountId) ? accountId : activeAccounts[0]?.id ?? "";
  const selected = activeAccounts.find(account => account.id === selectedId);
  const [entryType, setEntryType] = useState<"deposit"|"withdrawal"|"adjustment">("deposit");
  const [direction, setDirection] = useState<"in"|"out">("in");
  const [amount, setAmount] = useState("");
  const [description, setDescription] = useState("");
  const entries = useQuery({ queryKey:["journal","cash-entries",selectedId], queryFn:()=>journalApi.listCashEntries(selectedId), enabled:Boolean(selectedId) });
  const create = useMutation({
    mutationFn:()=>journalApi.createCashEntry(selectedId,{entry_type:entryType,amount,currency:selected!.currency,...(entryType==="adjustment"?{direction}:{}),description:description.trim()||undefined,idempotency_key:crypto.randomUUID()}),
    onSuccess:()=>{setAmount("");setDescription("");void qc.invalidateQueries({queryKey:["journal","cash-entries",selectedId]});void qc.invalidateQueries({queryKey:["journal","portfolio"]});}
  });
  const reverse = useMutation({
    mutationFn:(entryId:string)=>journalApi.reverseCashEntry(selectedId,entryId,{idempotency_key:crypto.randomUUID(),description:"Reversal recorded from Journal"}),
    onSuccess:()=>{void qc.invalidateQueries({queryKey:["journal","cash-entries",selectedId]});void qc.invalidateQueries({queryKey:["journal","portfolio"]});}
  });
  return <section className="panel" style={{marginTop:14}}>
    <div className="journal-section-heading"><div><h2 className="panel-title">ACCOUNT CASH LEDGER</h2><p className="metric-sub">Record deposits, withdrawals and corrections. Entries are append-only; mistakes are corrected by reversal.</p></div></div>
    {!activeAccounts.length?<p className="metric-sub">Create a Journal account to start its cash ledger.</p>:<>
      <label className="journal-field"><span>Journal account</span><select value={selectedId} onChange={event=>setAccountId(event.target.value)}>{activeAccounts.map(account=><option key={account.id} value={account.id}>{account.name} · {account.currency}</option>)}</select></label>
      <div className="journal-form-grid" style={{marginTop:12}}>
        <label className="journal-field"><span>Entry type</span><select value={entryType} onChange={event=>setEntryType(event.target.value as typeof entryType)}><option value="deposit">Deposit</option><option value="withdrawal">Withdrawal</option><option value="adjustment">Balance adjustment</option></select></label>
        {entryType==="adjustment"?<label className="journal-field"><span>Adjustment direction</span><select value={direction} onChange={event=>setDirection(event.target.value as typeof direction)}><option value="in">Increase balance</option><option value="out">Decrease balance</option></select></label>:null}
        <label className="journal-field"><span>Amount ({selected?.currency})</span><input type="number" min="0.00000001" step="any" value={amount} onChange={event=>setAmount(event.target.value)} placeholder="0.00"/></label>
        <label className="journal-field"><span>Description</span><input maxLength={1000} value={description} onChange={event=>setDescription(event.target.value)} placeholder="Optional note"/></label>
      </div>
      <button className="btn primary" disabled={!amount||!Number.isFinite(Number(amount))||Number(amount)<=0||create.isPending} onClick={()=>create.mutate()}>{create.isPending?"Saving…":"Record cash movement"}</button>
      {create.error?<p className="error" role="alert">{create.error.message}</p>:null}
      {entries.isLoading?<p className="metric-sub">Loading ledger…</p>:entries.error?<p className="error" role="alert">{entries.error.message}</p>:<div className="data-table-wrap" style={{marginTop:12}}><table className="data-table"><thead><tr><th>Date</th><th>Type</th><th>Amount</th><th>Description</th><th>Action</th></tr></thead><tbody>{entries.data?.map(entry=><tr key={entry.id}><td>{new Date(entry.created_at).toLocaleString()}</td><td>{entry.entry_type}</td><td>{entry.signed_amount} {entry.currency}</td><td>{entry.description||"—"}</td><td>{entry.entry_type!=="reversal"&&!entry.reverses_entry_id?<button className="btn" disabled={reverse.isPending} onClick={()=>{if(confirm("Append a reversing entry? The original record will remain in the audit history."))reverse.mutate(entry.id);}}>Reverse</button>: "—"}</td></tr>)}</tbody></table>{!entries.data?.length?<p className="metric-sub">No cash movements recorded.</p>:null}</div>}
      {reverse.error?<p className="error" role="alert">{reverse.error.message}</p>:null}
    </>}
  </section>;
}
