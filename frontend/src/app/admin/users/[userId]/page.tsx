"use client";
import { useCallback, useEffect, useState } from "react";
import { useParams } from "next/navigation";
import Link from "next/link";
import { ArrowLeft, RefreshCw, ShieldCheck, Clock3, Activity, UserRound } from "lucide-react";
import { apiRequest, ApiError } from "@/lib/api/client";
type Session={status:string;issued_at:string;last_used_at:string;expires_at:string;revoked_at:string|null;revocation_reason:string|null};
type Profile={id:string;email:string;display_name:string;is_active:boolean;created_at:string;updated_at:string;last_activity_at:string|null;active_sessions:number;total_sessions:number;is_platform_admin:boolean;platform_admin_granted_at:string|null};
type Payload={data:{user:Profile;recent_sessions:Session[]}};
const dt=(v:string|null)=>v?new Intl.DateTimeFormat(undefined,{dateStyle:"medium",timeStyle:"short"}).format(new Date(v)):"—";
const num=(v:number)=>new Intl.NumberFormat().format(v);
export default function PlatformUserDetailPage(){
 const params=useParams<{userId:string}>(),userId=decodeURIComponent(params.userId);
 const [data,setData]=useState<Payload["data"]|null>(null),[loading,setLoading]=useState(true),[error,setError]=useState<string|null>(null);
 const load=useCallback(async()=>{setLoading(true);setError(null);try{const r=await apiRequest<Payload>("/api/v1/platform-admin/users/"+encodeURIComponent(userId),{service:"identity"});setData(r.data);}catch(e){setError(e instanceof ApiError&&e.status===403?"Your account does not have an active platform-administrator grant.":e instanceof Error?e.message:"Unable to load this profile.");}finally{setLoading(false);}},[userId]);
 useEffect(()=>{void load();},[load]);
 const u=data?.user;
 return <div className="platform-admin">
  <div className="platform-user-breadcrumb"><Link href="/admin/users"><ArrowLeft size={14}/> Back to users</Link></div>
  <header className="page-header platform-admin-header"><div><span className="analytics-eyebrow">PLATFORM / USERS / PROFILE</span><h1>{u?.display_name??"User profile"}</h1><p>Identity record and account session history.</p></div><button className="btn" onClick={()=>void load()} disabled={loading}><RefreshCw size={14}/> Refresh</button></header>
  {error&&<div className="error platform-admin-alert" role="alert"><strong>Unable to load profile</strong><span>{error}</span><button className="btn" onClick={()=>void load()}>Try again</button></div>}
  {loading?<div className="loading">Loading user profile…</div>:u?<>
   <section className="panel platform-user-profile-card"><div className="platform-user-avatar"><UserRound size={24}/></div><div className="platform-user-identity"><h2>{u.display_name}</h2><a href={"mailto:"+u.email}>{u.email}</a><small>{u.id}</small></div><div className="platform-user-profile-badges"><span className={"platform-user-status "+(u.is_active?"active":"suspended")}>{u.is_active?"Active":"Suspended"}</span>{u.is_platform_admin&&<span className="platform-user-admin-tag"><ShieldCheck size={12}/> Platform administrator</span>}</div></section>
   <section className="grid grid-kpi platform-admin-kpis platform-user-profile-kpis"><article className="panel metric"><span className="metric-label"><Activity size={13}/> ACTIVE SESSIONS</span><strong className="metric-value">{num(u.active_sessions)}</strong><span className="metric-sub">Currently valid sessions</span></article><article className="panel metric"><span className="metric-label"><Clock3 size={13}/> TOTAL SESSIONS</span><strong className="metric-value">{num(u.total_sessions)}</strong><span className="metric-sub">Recorded session history</span></article><article className="panel metric"><span className="metric-label"><ShieldCheck size={13}/> PLATFORM ACCESS</span><strong className="metric-value">{u.is_platform_admin?"Granted":"Standard"}</strong><span className="metric-sub">{dt(u.platform_admin_granted_at)}</span></article></section>
   <section className="panel platform-user-detail-panel"><h2>Account information</h2><dl className="platform-user-facts"><div><dt>Account status</dt><dd>{u.is_active?"Active":"Suspended"}</dd></div><div><dt>Registered</dt><dd>{dt(u.created_at)}</dd></div><div><dt>Last updated</dt><dd>{dt(u.updated_at)}</dd></div><div><dt>Last activity</dt><dd>{dt(u.last_activity_at)}</dd></div></dl></section>
   <section className="panel platform-user-detail-panel"><div className="platform-admin-section-heading"><div><h2>Recent sessions</h2><p className="muted">Most recent 10 session records</p></div></div>{data?.recent_sessions.length?<div className="table-wrap"><table className="table platform-admin-table"><thead><tr><th>Status</th><th>Started</th><th>Last activity</th><th>Expires</th><th>Revocation</th></tr></thead><tbody>{data.recent_sessions.map((s,i)=><tr key={s.issued_at+"-"+i}><td><span className={"platform-user-status "+s.status.toLowerCase()}>{s.status}</span></td><td>{dt(s.issued_at)}</td><td>{dt(s.last_used_at)}</td><td>{dt(s.expires_at)}</td><td>{s.revocation_reason??(s.revoked_at?"Revoked":"—")}</td></tr>)}</tbody></table></div>:<div className="empty platform-admin-empty"><Clock3 size={22}/><strong>No session history</strong><span>Session records will appear here after authentication.</span></div>}</section>
  </>:null}
 </div>;
}