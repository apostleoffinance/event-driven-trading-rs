"use client";
import { useMemo, useState } from "react";
import { BarChart3, CalendarDays, ChevronLeft, ChevronRight, Download } from "lucide-react";
import type { JournalTrade } from "@/lib/api/journal";
import { EDGENEST_LOGO_SRC } from "@/lib/brand-assets";

type Period = "daily" | "monthly" | "yearly";
type DisplayMode = "currency" | "percentage";
type Props = { trades: JournalTrade[]; currency: string; initialBalance: number };
const keyOf = (d: Date) => d.getFullYear()+"-"+String(d.getMonth()+1).padStart(2,"0")+"-"+String(d.getDate()).padStart(2,"0");
const fromKey = (s: string) => { const p=s.split("-").map(Number); return new Date(p[0],p[1]-1,p[2]); };
const money = (n:number,c:string) => new Intl.NumberFormat(undefined,{style:"currency",currency:c,maximumFractionDigits:2}).format(n);

export function TradingPerformanceReport({trades,currency,initialBalance}:Props) {
 const [period,setPeriod]=useState<Period>("monthly");
 const [displayMode,setDisplayMode]=useState<DisplayMode>("currency");
 const formatValue=(n:number)=>displayMode==="currency"?money(n,currency):(initialBalance>0?(n/initialBalance*100).toFixed(2)+"%":"—");
 const [anchor,setAnchor]=useState(()=>new Date());
 const [day,setDay]=useState(()=>keyOf(new Date()));
 const closed=useMemo(()=>trades.filter(t=>t.status.toLowerCase()==="closed"&&t.closed_at&&t.net_pnl!=null&&(t.pnl_currency||currency).toUpperCase()===currency.toUpperCase()).map(t=>({...t,pnl:Number(t.net_pnl)})).filter(t=>Number.isFinite(t.pnl)),[trades,currency]);
 const selected=useMemo(()=>closed.filter(t=>{const d=new Date(t.closed_at!);return period==="daily"?keyOf(d)===day:period==="monthly"?d.getFullYear()===anchor.getFullYear()&&d.getMonth()===anchor.getMonth():d.getFullYear()===anchor.getFullYear();}).sort((a,b)=>new Date(a.closed_at!).getTime()-new Date(b.closed_at!).getTime()),[closed,period,anchor,day]);
 const stats=useMemo(()=>{const wins=selected.filter(t=>t.pnl>0),losses=selected.filter(t=>t.pnl<0);const gp=wins.reduce((s,t)=>s+t.pnl,0),gl=Math.abs(losses.reduce((s,t)=>s+t.pnl,0)),net=gp-gl;const periodStart=period==="daily"?fromKey(day):period==="monthly"?new Date(anchor.getFullYear(),anchor.getMonth(),1):new Date(anchor.getFullYear(),0,1);let run=initialBalance+closed.filter(t=>new Date(t.closed_at!)<periodStart).reduce((s,t)=>s+t.pnl,0),peak=run,dd=0;const curve=[run,...selected.map(t=>{run+=t.pnl;peak=Math.max(peak,run);dd=Math.max(dd,peak>0?(peak-run)/peak*100:0);return run;})];return {wins:wins.length,losses:losses.length,count:selected.length,gp,gl,net,winRate:selected.length?wins.length/selected.length*100:0,pf:gl?gp/gl:gp?null:0,dd,curve};},[selected,closed,period,day,anchor,initialBalance]);
 const days=useMemo(()=>{const m=new Map<string,{pnl:number;count:number}>();closed.forEach(t=>{const k=keyOf(new Date(t.closed_at!)),v=m.get(k)||{pnl:0,count:0};v.pnl+=t.pnl;v.count++;m.set(k,v);});return m;},[closed]);
 const title=period==="daily"?fromKey(day).toLocaleDateString(undefined,{dateStyle:"full"}):period==="monthly"?anchor.toLocaleDateString(undefined,{month:"long",year:"numeric"}):String(anchor.getFullYear());
 const move=(n:number)=>{if(period==="daily"){const d=fromKey(day);d.setDate(d.getDate()+n);setDay(keyOf(d));}else{const d=new Date(anchor);d.setFullYear(d.getFullYear()+(period==="yearly"?n:0),d.getMonth()+(period==="monthly"?n:0),1);setAnchor(d);}};
 const changePeriod=(p:Period)=>{setPeriod(p);if(p==="daily")setDay(keyOf(anchor));};
 const exportImage=async (format:"png"|"jpeg")=>{
  const canvas=document.createElement("canvas");
  const width=1200,height=900,scale=2;
  canvas.width=width*scale;canvas.height=height*scale;
  const ctx=canvas.getContext("2d");if(!ctx)return;
  ctx.scale(scale,scale);
  ctx.fillStyle="#06111c";ctx.fillRect(0,0,width,height);
  const rounded=(x:number,y:number,w:number,h:number,color:string,r=14)=>{ctx.fillStyle=color;ctx.beginPath();ctx.roundRect(x,y,w,h,r);ctx.fill();};
  const text=(value:string,x:number,y:number,size:number,color:string,weight="500",align:CanvasTextAlign="left",maxWidth?:number)=>{
    ctx.fillStyle=color;ctx.font=`${weight} ${size}px Inter, Arial, sans-serif`;ctx.textAlign=align;
    let output=value;
    if(maxWidth){while(output.length>1&&ctx.measureText(output).width>maxWidth)output=output.slice(0,-2)+"…";}
    ctx.fillText(output,x,y,maxWidth);
  };
  const line=(x1:number,y1:number,x2:number,y2:number,color:string,w=1)=>{ctx.strokeStyle=color;ctx.lineWidth=w;ctx.beginPath();ctx.moveTo(x1,y1);ctx.lineTo(x2,y2);ctx.stroke();};
  text("TRADING PERFORMANCE REPORT",600,48,24,"#eaf2fa","700","center",520);
  text(title,40,82,16,"#9db0c0");
  const logo=new Image();logo.src=EDGENEST_LOGO_SRC;
  try{await logo.decode();const maxW=148,maxH=46,ratio=Math.min(maxW/logo.naturalWidth,maxH/logo.naturalHeight);const logoW=logo.naturalWidth*ratio,logoH=logo.naturalHeight*ratio;ctx.drawImage(logo,40,20+(46-logoH)/2,logoW,logoH);}catch{/* Logo is optional; report content remains exportable. */}
  rounded(40,108,1120,112,"#084360",14);
  text("NET PROFIT",68,145,14,"#dce8ff","700");
  text(formatValue(stats.net),68,194,42,stats.net>=0?"#18c58b":"#f07176","700");
  const kpis=[["WIN RATE",stats.winRate.toFixed(1)+"%"],["PROFIT FACTOR",stats.pf===null?"∞":stats.pf.toFixed(2)],["MAX DRAWDOWN",stats.dd.toFixed(2)+"%"],["TOTAL TRADES",String(stats.count)]];
  const kpiGap=14,kpiWidth=(1120-kpiGap*3)/4;
  kpis.forEach((item,index)=>{const x=40+index*(kpiWidth+kpiGap);rounded(x,236,kpiWidth,82,"#0b2233",10);text(item[0],x+18,264,12,"#9db0c0","600");text(item[1],x+18,299,26,"#eaf2fa","700");});
  rounded(40,336,700,492,"#0b2233",12);
  text(period==="monthly"?"PERFORMANCE CALENDAR":period==="yearly"?"MONTHLY PERFORMANCE":"DAILY PERFORMANCE",64,370,17,"#eaf2fa","700");
  if(period==="monthly"){
    const firstDay=(new Date(anchor.getFullYear(),anchor.getMonth(),1).getDay()+6)%7;
    const daysInMonth=new Date(anchor.getFullYear(),anchor.getMonth()+1,0).getDate();
    const cellW=88,cellH=53,gap=4,startX=62,startY=404;
    ["MON","TUE","WED","THU","FRI","SAT","SUN"].forEach((dayName,index)=>text(dayName,startX+index*(cellW+gap)+cellW/2,startY+15,10,"#9db0c0","700","center"));
    for(let dayNumber=1;dayNumber<=daysInMonth;dayNumber++){
      const position=firstDay+dayNumber-1,col=position%7,row=Math.floor(position/7);
      const x=startX+col*(cellW+gap),y=startY+23+row*(cellH+gap);
      const value=days.get(keyOf(new Date(anchor.getFullYear(),anchor.getMonth(),dayNumber)));
      rounded(x,y,cellW,cellH,value?(value.pnl>=0?"#12352d":"#351f25"):"#10283a",7);
      text(String(dayNumber),x+9,y+18,11,"#eaf2fa","700");
      if(value){text((value.pnl>=0?"+":"")+formatValue(value.pnl),x+9,y+36,10,value.pnl>=0?"#18c58b":"#f07176","700","left",cellW-16);text(value.count+" trades",x+9,y+48,9,"#9db0c0","400");}
      else text("—",x+9,y+40,11,"#8293a5");
    }
    const legendY=795;
    [["#18c58b","Profitable"],["#f07176","Losing"],["#8293a5","No trades"]].forEach((item,index)=>{const x=64+index*150;rounded(x,legendY-8,9,9,item[0],3);text(item[1],x+16,legendY,10,"#9db0c0");});
  }else if(period==="yearly"){
    const gap=12,w=200,h=90;
    monthly.forEach((value,index)=>{const col=index%3,row=Math.floor(index/3),x=64+col*(w+gap),y=404+row*(h+gap);rounded(x,y,w,h,value>0?"#12352d":value<0?"#351f25":"#10283a",9);text(new Date(anchor.getFullYear(),index,1).toLocaleDateString(undefined,{month:"long"}),x+14,y+27,13,"#eaf2fa","600");text(formatValue(value),x+14,y+62,18,value>=0?"#18c58b":"#f07176","700");});
  }else{
    text(formatValue(dayTrades.reduce((sum,trade)=>sum+Number(trade.net_pnl),0)),66,440,32,"#18c58b","700");
    text(dayTrades.length+" closed trades",66,472,13,"#9db0c0");
    dayTrades.slice(0,12).forEach((trade,index)=>{const y=510+index*23;text(trade.symbol+" · "+trade.direction.toUpperCase(),66,y,11,"#cbd8e5","500","left",360);text(formatValue(Number(trade.net_pnl)),690,y,11,Number(trade.net_pnl)>=0?"#18c58b":"#f07176","700","right",180);});
  }
  rounded(760,336,400,492,"#0b2233",12);
  text("TRADING SUMMARY",784,370,17,"#eaf2fa","700");
  const centerX=858,centerY=468,radius=62,lineWidth=16,winAngle=stats.count?stats.wins/stats.count*Math.PI*2:0;
  ctx.lineWidth=lineWidth;ctx.strokeStyle="#263747";ctx.beginPath();ctx.arc(centerX,centerY,radius,0,Math.PI*2);ctx.stroke();
  if(stats.count){ctx.strokeStyle="#18c58b";ctx.beginPath();ctx.arc(centerX,centerY,radius,-Math.PI/2,-Math.PI/2+winAngle);ctx.stroke();if(stats.losses){ctx.strokeStyle="#f07176";ctx.beginPath();ctx.arc(centerX,centerY,radius,-Math.PI/2+winAngle,Math.PI*1.5);ctx.stroke();}}
  text(stats.count?Math.round(stats.wins/stats.count*100)+"%":"—",centerX,centerY+7,23,"#eaf2fa","700","center");
  text("WIN RATE",centerX,centerY+28,10,"#9db0c0","500","center");
  const legendX=958;
  [["#18c58b","Winning trades",String(stats.wins)],["#f07176","Losing trades",String(stats.losses)],["#8293a5","Breakeven",String(Math.max(0,stats.count-stats.wins-stats.losses))]].forEach((item,index)=>{const y=430+index*35;rounded(legendX,y-9,9,9,item[0],3);text(item[1],legendX+17,y,11,"#aebdcb","500","left",125);text(item[2],1126,y,12,"#eaf2fa","700","right");});
  line(784,566,1136,566,"#20384a",1);
  const grossTotal=stats.gp+stats.gl;
  const profitRows=[{label:"GROSS PROFIT",value:formatValue(stats.gp),ratio:grossTotal?stats.gp/grossTotal:0,color:"#18c58b",track:"#19382f"},{label:"GROSS LOSS",value:formatValue(-stats.gl),ratio:grossTotal?stats.gl/grossTotal:0,color:"#f07176",track:"#3a2429"}];
  profitRows.forEach((row,index)=>{const y=600+index*92;text(row.label,784,y,11,"#9db0c0","700");text(row.value,1136,y,16,row.color,"700","right");rounded(784,y+15,352,10,row.track,5);rounded(784,y+15,352*Math.max(0,Math.min(1,row.ratio)),10,row.color,5);});
  line(784,784,1136,784,"#20384a",1);
  text("NET PROFIT",784,810,12,"#aebdcb","700");
  text(formatValue(stats.net),1136,810,18,stats.net>=0?"#18c58b":"#f07176","700","right");
  text("EdgeNest Journal · Based on recorded closed trades",40,866,11,"#9db0c0");
  const link=document.createElement("a");link.download="edgenest-performance-"+period+"."+format;link.href=canvas.toDataURL(format==="png"?"image/png":"image/jpeg",.94);link.click();
 };
 const monthStart=new Date(anchor.getFullYear(),anchor.getMonth(),1),count=new Date(anchor.getFullYear(),anchor.getMonth()+1,0).getDate(),offset=(monthStart.getDay()+6)%7,calendar=Array.from({length:offset+count},(_,i)=>i<offset?null:i-offset+1);
 const monthly=Array.from({length:12},(_,m)=>closed.filter(t=>{const d=new Date(t.closed_at!);return d.getFullYear()===anchor.getFullYear()&&d.getMonth()===m;}).reduce((s,t)=>s+t.pnl,0));
 const dayTrades=closed.filter(t=>keyOf(new Date(t.closed_at!))===day);
 return <section className="performance-report" aria-label="Trading performance report">
  <header className="performance-report-header"><div className="performance-report-brand"><img src={EDGENEST_LOGO_SRC} alt="EdgeNest" /></div><h2 className="performance-report-heading">Trading Performance Report</h2><div className="performance-report-export"><div className="performance-report-value-toggle" role="group" aria-label="Performance value format"><button type="button" className={displayMode==="currency"?"active":""} aria-pressed={displayMode==="currency"} onClick={()=>setDisplayMode("currency")}>Currency</button><button type="button" className={displayMode==="percentage"?"active":""} aria-pressed={displayMode==="percentage"} onClick={()=>setDisplayMode("percentage")}>Percentage</button></div><button onClick={()=>exportImage("png")}><Download size={14}/> PNG</button><button onClick={()=>exportImage("jpeg")}><Download size={14}/> JPEG</button></div></header>
  <div className="performance-report-toolbar"><div className="performance-report-period"><span>Report period</span><button onClick={()=>move(-1)} aria-label="Previous period"><ChevronLeft size={16}/></button><strong>{title}</strong><button onClick={()=>move(1)} aria-label="Next period"><ChevronRight size={16}/></button></div><div className="performance-report-tabs">{(["daily","monthly","yearly"] as Period[]).map(p=><button key={p} className={period===p?"active":""} onClick={()=>changePeriod(p)}>{p}</button>)}</div><label className="performance-report-date"><CalendarDays size={15}/><input aria-label="Choose report date" type={period==="daily"?"date":period==="monthly"?"month":"number"} value={period==="daily"?day:period==="monthly"?anchor.getFullYear()+"-"+String(anchor.getMonth()+1).padStart(2,"0"):String(anchor.getFullYear())} onChange={e=>{if(period==="daily")setDay(e.target.value);else if(period==="monthly"){const p=e.target.value.split("-").map(Number);setAnchor(new Date(p[0],p[1]-1,1));}else setAnchor(new Date(Number(e.target.value),0,1));}}/></label></div>
  <div className="performance-report-kpis"><article className="performance-report-total"><span>Net profit</span><strong>{formatValue(stats.net)}</strong><small>{displayMode==="currency"?(initialBalance>0?(stats.net/initialBalance*100).toFixed(2)+"% return on initial balance":"Return unavailable"):"Return on initial balance"}</small></article><article><span>Win rate</span><strong>{stats.winRate.toFixed(1)}%</strong></article><article><span>Profit factor</span><strong>{stats.pf===null?"∞":stats.pf.toFixed(2)}</strong></article><article><span>Max drawdown</span><strong>{stats.dd.toFixed(2)}%</strong></article><article><span>Total trades</span><strong>{stats.count}</strong></article></div>
  <div className="performance-report-grid"><section className="performance-report-calendar"><div className="performance-report-section-title"><CalendarDays size={18}/><h3>{period==="daily"?"Daily performance":period==="yearly"?"Monthly performance":"Performance calendar"} — {title}</h3></div>
   {period==="monthly"&&<><div className="performance-report-weekdays">{["Mon","Tue","Wed","Thu","Fri","Sat","Sun"].map(v=><span key={v}>{v}</span>)}</div><div className="performance-report-days">{calendar.map((d,i)=>{if(!d)return <span key={"blank"+i}/>;const k=keyOf(new Date(anchor.getFullYear(),anchor.getMonth(),d)),v=days.get(k);return <button key={k} className={v?(v.pnl>=0?"positive":"negative"):"empty"} onClick={()=>{setDay(k);setPeriod("daily");}}><b>{d}</b><strong>{v?(v.pnl>=0?"+":"")+formatValue(v.pnl):"—"}</strong><small>{v?v.count+" trades":"No trades"}</small></button>;})}</div></>}
   {period==="yearly"&&<div className="performance-report-months">{monthly.map((v,i)=><button key={i} className={v>0?"positive":v<0?"negative":"empty"} onClick={()=>{setAnchor(new Date(anchor.getFullYear(),i,1));setPeriod("monthly");}}><b>{new Date(anchor.getFullYear(),i,1).toLocaleDateString(undefined,{month:"long"})}</b><strong>{formatValue(v)}</strong></button>)}</div>}
   {period==="daily"&&<div className="performance-report-day-detail"><strong>{formatValue(dayTrades.reduce((s,t)=>s+Number(t.net_pnl),0))}</strong><span>{dayTrades.length} closed trades · {title}</span>{dayTrades.map(t=><p key={t.id}><span>{t.symbol} · {t.direction.toUpperCase()}</span><b className={Number(t.net_pnl)>=0?"positive-text":"negative-text"}>{formatValue(Number(t.net_pnl))}</b></p>)}</div>}
   <footer className="performance-report-calendar-footer"><span><i/> Profitable days</span><span><i className="loss"/> Losing days</span><span><i className="none"/> No trades</span></footer>
  </section><div className="performance-report-side"><section className="performance-report-equity"><div className="performance-report-section-title"><h3>Equity curve</h3></div>{stats.curve.length>1?<svg className="performance-report-equity-chart" viewBox="0 0 600 260" role="img" aria-label={displayMode==="currency"?"Account equity curve in "+currency:"Cumulative return percentage relative to initial balance"}><defs><linearGradient id="report-equity-fill" x1="0" x2="0" y1="0" y2="1"><stop offset="0%" stopColor="#FF9600" stopOpacity=".22"/><stop offset="100%" stopColor="#FF9600" stopOpacity="0"/></linearGradient></defs>{(()=>{const values=displayMode==="currency"?stats.curve:stats.curve.map(v=>initialBalance>0?(v-initialBalance)/initialBalance*100:0);const rawMin=Math.min(...values),rawMax=Math.max(...values),spread=Math.max(rawMax-rawMin,Math.abs(rawMax)*.02,1),pad=spread*.14,min=rawMin-pad,max=rawMax+pad,y=(v:number)=>218-(v-min)/(max-min)*174,x=(i:number)=>30+i*540/Math.max(1,values.length-1),pts=values.map((v,i)=>x(i)+","+y(v)).join(" "),baseline=displayMode==="currency"?(initialBalance>=min&&initialBalance<=max?initialBalance:rawMin):0,baselineY=y(baseline);return <><line x1="30" y1={baselineY} x2="570" y2={baselineY} stroke="#8293a5" strokeDasharray="5 5" opacity=".65"/><polygon points={x(0)+",236 "+pts+" "+x(values.length-1)+",236"} fill="url(#report-equity-fill)"/><polyline points={pts} fill="none" stroke="#FF9600" strokeWidth="3.5" strokeLinecap="round" strokeLinejoin="round"/><circle cx={x(values.length-1)} cy={y(values[values.length-1])} r="4.5" fill="#FF9600"/><text x="30" y="14" fill="#9db0c0" fontSize="11">{displayMode==="currency"?money(values[0],currency):values[0].toFixed(2)+"%"}</text><text x="570" y="14" textAnchor="end" fill="#eaf2fa" fontSize="11" fontWeight="700">{displayMode==="currency"?money(values[values.length-1],currency):values[values.length-1].toFixed(2)+"%"}</text><text x="30" y="253" fill="#8293a5" fontSize="9">Opening</text><text x="570" y="253" textAnchor="end" fill="#8293a5" fontSize="9">Latest close</text></>;})()}</svg>:<p className="performance-report-empty">No closed-trade equity data for this period.</p>}</section>
   <section className="performance-report-summary"><div className="performance-report-section-title"><BarChart3 size={18}/><h3>Trading summary</h3></div><div className="performance-report-outcomes"><div className="performance-report-donut" style={{background:stats.count?`conic-gradient(#18c58b 0 ${stats.wins/stats.count*100}%, #f07176 ${stats.wins/stats.count*100}% 100%)`:"#8293a5"}}><div><strong>{stats.count?Math.round(stats.wins/stats.count*100):0}%</strong><span>win rate</span></div></div><div className="performance-report-outcome-legend"><span><i className="win"/>Winning <b>{stats.wins}</b></span><span><i className="loss"/>Losing <b>{stats.losses}</b></span><span><i className="none"/>Breakeven <b>{Math.max(0,stats.count-stats.wins-stats.losses)}</b></span></div></div><div className="performance-report-profit-bars"><div><span>Gross profit</span><b className="positive-text">{formatValue(stats.gp)}</b></div><i><span style={{width:`${stats.gp+stats.gl>0?stats.gp/(stats.gp+stats.gl)*100:0}%`}}/></i><div><span>Gross loss</span><b className="negative-text">{formatValue(-stats.gl)}</b></div><i className="loss"><span style={{width:`${stats.gp+stats.gl>0?stats.gl/(stats.gp+stats.gl)*100:0}%`}}/></i></div><div className="performance-report-summary-row"><span>Net profit</span><b className={stats.net>=0?"positive-text":"negative-text"}>{formatValue(stats.net)}</b></div></section></div></div>
  <p className="performance-report-footnote">EdgeNest Journal · {displayMode==="currency"?`Currency values in ${currency}`:"Percentage values are measured against initial balance"}. Calculated from recorded closed trades. Open-trade P&amp;L is excluded. {closed.length>=10000?"Report is capped at the 10,000 most recently loaded trades.":""}</p>
 </section>;
}
