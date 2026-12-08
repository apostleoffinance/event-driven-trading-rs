"use client";
import { useCallback, useEffect, useState } from "react";
import { Search, RefreshCw, ChevronLeft, ChevronRight, Users, ShieldCheck, Clock3 } from "lucide-react";
import { apiRequest, ApiError } from "@/lib/api/client";
type User = { id:string; email:string; display_name:string; is_active:boolean; created_at:string; updated_at:string; last_activity_at:string|null; active_sessions:number; is_platform_admin:boolean };
type Result = { data:User[]; pagination:{total:number;limit:number;offset:number;has_more:boolean} };
const fmt=(v:string|null)=>v?new Intl.DateTimeFormat(undefined,{dateStyle:"medium"}).format(new Date(v)):"No activity recorded";
const num=(v:number)=>new Intl.NumberFormat().format(v);
export default function PlatformUsersPage(){
 const [data,setData]=useState<Result|null>(null),[query,setQuery]=useState(""),[status,setStatus]=useState("ALL"),[offset,setOffset]=useState(0),[loading,setLoading]=useState(true),[error,setError]=useState<string|null>(null);
 const limit=25;
 const load=useCallback(async()=>{setLoading(true);setError(null);try{const p=new URLSearchParams({limit:String(limit),offset:String(offset),status});if(query.trim())p.set("q",query.trim());setData(await apiRequest<Result>("/api/v1/platform-admin/users?"+p.toString(),{service:"identity"}));}catch(e){setError(e instanceof ApiError&&e.status===403?"Your account does not have an active platform-administrator grant.":e instanceof Error?e.message:"Unable to load users.");}finally{setLoading(false);}},[offset,query,status]);
 useEffect(()=>{void load();},[load]);
 const pages=Math.max(1,Math.ceil((data?.pagination.total??0)/limit));
 return <div className="platform-admin">
  <header className="page-header platform-admin-header"><div><span className="analytics-eyebrow">PLATFORM / USERS</span><h1>User management</h1><p>Inspect EdgeNest accounts, account status and session activity.</p></div><div className="platform-admin-header-actions"><span className="muted platform-admin-updated">{data?num(data.pagination.total)+" accounts":""}</span><button className="btn" onClick={()=>void load()} disabled={loading}><RefreshCw size={14}/> Refresh</button></div></header>
  {error&&<div className="error platform-admin-alert" role="alert"><strong>Unable to load users</strong><span>{error}</span><button className="btn" onClick={()=>void load()}>Try again</button></div>}
  <section className="grid grid-kpi platform-admin-kpis platform-user-kpis">
   <article className="panel metric"><span className="metric-label"><Users size={13}/> DIRECTORY RESULTS</span><strong className="metric-value">{loading?"—":num(data?.pagination.total??0)}</strong><span className="metric-sub">Matching accounts</span></article>
   <article className="panel metric"><span className="metric-label"><ShieldCheck size={13}/> ACTIVE ACCOUNTS</span><strong className="metric-value">{loading?"—":num(data?.data.filter(u=>u.is_active).length??0)}</strong><span className="metric-sub">On this page</span></article>
   <article className="panel metric"><span className="metric-label"><Clock3 size={13}/> ACTIVE SESSIONS</span><strong className="metric-value">{loading?"—":num(data?.data.reduce((n,u)=>n+u.active_sessions,0)??0)}</strong><span className="metric-sub">Across listed accounts</span></article>
  </section>
  <section className="panel platform-admin-list-panel">
   <div className="platform-admin-list-heading"><div><h2>Accounts</h2><p className="muted">{loading?"Retrieving accounts…":"Showing "+(data?.data.length??0)+" of "+num(data?.pagination.total??0)+" matching accounts"}</p></div><label className="platform-admin-search"><Search size={15}/><input value={query} onChange={e=>{setOffset(0);setQuery(e.target.value);}} placeholder="Search name, email or user ID…" aria-label="Search users"/></label></div>
   <div className="tabs platform-admin-tabs" role="tablist" aria-label="Filter users">{["ALL","ACTIVE","SUSPENDED"].map(v=><button key={v} type="button" role="tab" aria-selected={status===v} className={"tab"+(status===v?" active":"")} onClick={()=>{setOffset(0);setStatus(v);}}>{v==="ALL"?"All users":v==="ACTIVE"?"Active":"Suspended"}</button>)}</div>
   {loading?<div className="loading">Loading user directory…</div>:data?.data.length?<div className="table-wrap"><table className="table platform-admin-table platform-users-table"><thead><tr><th>User</th><th>Account</th><th>Created</th><th>Last activity</th><th>Sessions</th><th></th></tr></thead><tbody>{data.data.map(u=><tr key={u.id}><td><div className="platform-admin-applicant"><strong>{u.display_name}</strong><a href={"/admin/users/"+encodeURIComponent(u.id)}>{u.email}</a><small className="muted">{u.id}</small></div></td><td><span className={"platform-user-status "+(u.is_active?"active":"suspended")}>{u.is_active?"Active":"Suspended"}</span>{u.is_platform_admin&&<span className="platform-user-admin-tag">Platform admin</span>}</td><td>{fmt(u.created_at)}</td><td>{fmt(u.last_activity_at)}</td><td>{num(u.active_sessions)}</td><td><a className="btn platform-user-view" href={"/admin/users/"+encodeURIComponent(u.id)}>View profile</a></td></tr>)}</tbody></table></div>:<div className="empty platform-admin-empty"><Users size={24}/><strong>No users found</strong><span>Try a different search or status filter.</span></div>}
   <footer className="platform-user-pagination"><span className="muted">Page {Math.floor(offset/limit)+1} of {pages}</span><div><button className="btn" disabled={offset===0||loading} onClick={()=>setOffset(Math.max(0,offset-limit))}><ChevronLeft size={14}/> Previous</button><button className="btn" disabled={!data?.pagination.has_more||loading} onClick={()=>setOffset(offset+limit)}>Next <ChevronRight size={14}/></button></div></footer>
  </section>
  <p className="platform-admin-footnote">This directory is read-only in this release. Account suspension, access changes and administrative audit workflows will be implemented under the dedicated governance stage.</p>
 </div>;
}