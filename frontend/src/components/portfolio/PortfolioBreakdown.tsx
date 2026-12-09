"use client";

import dynamic from "next/dynamic";
import { useMemo, useState } from "react";
import { Activity, BarChart3, Layers3, Scale, Target } from "lucide-react";
import { formatPerformanceValue, usePerformanceDisplay } from "@/features/performance/PerformanceDisplayProvider";

const ReactECharts = dynamic(() => import("echarts-for-react"), { ssr: false });
const instrumentColors = ["#084360", "#98590C", "#315570", "#081F32", "#6f9bb7"];
type BreakdownRow = { key: string; pnl: string };

function shortLabel(value: string) {
  if (value === "Unclassified") return value;
  if (/^[0-9a-f]{8}-[0-9a-f-]{20,}$/i.test(value)) return value.slice(0, 8) + "…" + value.slice(-6);
  return value;
}
function amount(value: string) {
  const n = Number(value);
  return Number.isFinite(n) ? n : 0;
}

export function PortfolioBreakdown({
  strategies, instruments, currency, exposureAvailable, openPositions, brokerOpenPositions, journalOpenPositions, grossExposure, netExposure, exposurePct,
}: {
  strategies: BreakdownRow[];
  instruments: BreakdownRow[];
  currency: string;
  exposureAvailable: boolean;
  openPositions: number;
  brokerOpenPositions: number;
  journalOpenPositions: number;
  grossExposure: string;
  netExposure: string;
  exposurePct: number;
}) {
  const { mode } = usePerformanceDisplay();
  const [strategyFilter, setStrategyFilter] = useState("all");
  const [instrumentFilter, setInstrumentFilter] = useState("all");

  const strategyRows = useMemo(() => strategies.filter(row => strategyFilter === "all" || row.key === strategyFilter), [strategies, strategyFilter]);
  const instrumentRows = useMemo(() => instruments.filter(row => instrumentFilter === "all" || row.key === instrumentFilter), [instruments, instrumentFilter]);
  const strategyTotal = strategyRows.reduce((sum, row) => sum + amount(row.pnl), 0);
  const strategyWins = strategyRows.filter(row => amount(row.pnl) > 0).length;
  const strategyLosses = strategyRows.filter(row => amount(row.pnl) < 0).length;
  const strategyMax = Math.max(1, ...strategyRows.map(row => Math.abs(amount(row.pnl))));
  const instrumentTotal = instrumentRows.reduce((sum, row) => sum + amount(row.pnl), 0);
  const donutOption = useMemo(() => ({
    backgroundColor: "transparent",
    tooltip: { trigger: "item", formatter: (item: {name:string;value:number;percent:number}) => `${item.name}<br/>${formatPerformanceValue(item.value.toFixed(2), currency, mode)} · ${item.percent.toFixed(1)}%` },
    series: [{
      type: "pie", radius: ["56%", "78%"], center: ["50%", "50%"], avoidLabelOverlap: true,
      itemStyle: { borderColor: "#091724", borderWidth: 3, borderRadius: 5 },
      label: { show: false }, emphasis: { scale: true, scaleSize: 7 },
      data: instrumentRows.map((row, index) => ({ name: shortLabel(row.key), value: Math.abs(amount(row.pnl)), itemStyle: { color: instrumentColors[index % instrumentColors.length] } })),
    }],
  }), [instrumentRows, currency, mode]);
  const barOption = useMemo(() => ({
    backgroundColor: "transparent",
    grid: { left: 48, right: 16, top: 12, bottom: 36 },
    tooltip: { trigger: "axis", axisPointer: { type: "shadow" }, formatter: (items: Array<{name:string;value:number}>) => `${items[0]?.name}<br/>${formatPerformanceValue(Number(items[0]?.value ?? 0).toFixed(2), currency, mode)}` },
    xAxis: { type: "category", data: instrumentRows.map(row => shortLabel(row.key)), axisLabel: { color: "#a7b6c7", fontSize: 11, interval: 0 }, axisLine: { lineStyle: { color: "#294154" } }, axisTick: { show: false } },
    yAxis: { type: "value", axisLabel: { color: "#8294a7", fontSize: 10, formatter: (v:number) => formatPerformanceValue(Number(v).toFixed(0), currency, mode) }, splitLine: { lineStyle: { color: "rgba(95,130,155,.16)" } } },
    series: [{ type: "bar", barMaxWidth: 42, data: instrumentRows.map((row) => ({ value: amount(row.pnl), itemStyle: { color: amount(row.pnl) >= 0 ? "#08b981" : "#ef5350", borderRadius: amount(row.pnl) >= 0 ? [5,5,0,0] : [0,0,5,5] } })) }],
  }), [instrumentRows, currency, mode]);

  return (
    <>
      <section className="portfolio-exposure-banner">
        <div className="portfolio-exposure-intro">
          <span className="portfolio-exposure-mark"><Layers3 size={30}/></span>
          <div><span className="portfolio-eyebrow">EXPOSURE</span><h2>Portfolio Exposure</h2><p>Open positions combine Journal activity and connected broker positions; monetary exposure uses broker valuations.</p></div>
          <div className="portfolio-exposure-note"><Activity size={18}/><span><b>{exposureAvailable ? "Journal + broker view" : "Journal-ledger view"}</b><small>{exposureAvailable ? "Journal is the canonical position ledger; unmatched live broker positions are added once. Monetary exposure uses broker-reported valuations." : "Open Journal trades are counted; broker-valued monetary exposure is unavailable."}</small></span></div>
        </div>
        <div className="portfolio-exposure-metrics">
          <div><span><Layers3 size={19}/> Open positions</span><strong>{openPositions}</strong><small>{journalOpenPositions} Journal · {brokerOpenPositions} broker-only</small></div>
          <div><span><BarChart3 size={19}/> Gross exposure</span><strong>{exposureAvailable ? formatPerformanceValue(grossExposure,currency,mode) : "—"}</strong></div>
          <div><span><Scale size={19}/> Net exposure</span><strong>{exposureAvailable ? formatPerformanceValue(netExposure,currency,mode) : "—"}</strong></div>
          <small>{exposureAvailable ? `Broker-valued exposure · ${exposurePct.toFixed(1)}% of equity` : journalOpenPositions > 0 ? "Journal open trades are counted; monetary exposure needs broker valuation or instrument contract specifications." : "No broker valuation available. Journal open trades are included in the position count."}</small>
        </div>
      </section>
    <div className="portfolio-insights-grid">
      <section className="portfolio-insight-card portfolio-strategy-card">
        <header className="portfolio-insight-header">
          <div className="portfolio-insight-heading">
            <span className="portfolio-insight-icon portfolio-insight-icon--blue"><Target size={21}/></span>
            <div><h2>P&L by Strategy / Setup</h2><p>Performance across your trading strategies and setups.</p></div>
          </div>
          <label className="portfolio-filter"><span className="sr-only">Filter strategies</span><select value={strategyFilter} onChange={e=>setStrategyFilter(e.target.value)}><option value="all">All strategies</option>{strategies.map(row=><option key={row.key} value={row.key}>{shortLabel(row.key)}</option>)}</select></label>
        </header>
        <div className="portfolio-strategy-summary">
          <div><span>Total P&L</span><strong className={strategyTotal >= 0 ? "pos" : "neg"}>{formatPerformanceValue(strategyTotal.toFixed(2),currency,mode)}</strong></div>
          <div className="portfolio-strategy-stats">
            <span><i className="portfolio-dot portfolio-dot--green"/> Winning setups <b>{strategyWins}</b></span>
            <span><i className="portfolio-dot portfolio-dot--red"/> Losing setups <b>{strategyLosses}</b></span>
            <span>Win rate <b>{strategyRows.length ? ((strategyWins / strategyRows.length)*100).toFixed(1) : "0.0"}%</b></span>
          </div>
        </div>
        <div className="portfolio-breakdown-head"><span>Strategy / Setup</span><span>Relative P&L</span><span>P&L</span></div>
        {strategyRows.length ? <div className="portfolio-breakdown-list">{strategyRows.map(row=>{const pnl=amount(row.pnl);return <div className="portfolio-breakdown-row" key={row.key}><span className="portfolio-breakdown-name"><Layers3 size={16}/><span title={row.key}>{shortLabel(row.key)}</span></span><span className="portfolio-bar-track"><i className={pnl>=0?"positive":"negative"} style={{width:`${Math.max(3,Math.abs(pnl)/strategyMax*100)}%`}}/></span><strong className={pnl>=0?"pos":"neg"}>{formatPerformanceValue(row.pnl,currency,mode)}</strong></div>})}</div> : <p className="metric-sub">No strategy/setup P&L data available.</p>}
      </section>

      <section className="portfolio-insight-card portfolio-instrument-card">
        <header className="portfolio-insight-header">
          <div className="portfolio-insight-heading">
            <span className="portfolio-insight-icon portfolio-insight-icon--blue"><BarChart3 size={21}/></span>
            <div><h2>P&L by Instrument</h2><p>Trading performance by instrument.</p></div>
          </div>
          <label className="portfolio-filter"><span className="sr-only">Filter instruments</span><select value={instrumentFilter} onChange={e=>setInstrumentFilter(e.target.value)}><option value="all">All instruments</option>{instruments.map(row=><option key={row.key} value={row.key}>{row.key}</option>)}</select></label>
        </header>
        {instrumentRows.length ? <>
          <div className="portfolio-instrument-visual">
            <div className="portfolio-donut-wrap"><ReactECharts option={donutOption} style={{height:220,width:"100%"}} opts={{renderer:"canvas"}} notMerge/><div className="portfolio-donut-center"><strong>{formatPerformanceValue(instrumentTotal.toFixed(2),currency,mode)}</strong><span>Total P&L</span></div></div>
            <div className="portfolio-instrument-legend">{instrumentRows.map((row,index)=>{const pnl=amount(row.pnl);const share=instrumentTotal!==0?pnl/instrumentTotal*100:0;return <div className="portfolio-instrument-legend-row" key={row.key}><i style={{background:instrumentColors[index%instrumentColors.length]}}/><b>{row.key}</b><strong className={pnl>=0?"pos":"neg"}>{formatPerformanceValue(row.pnl,currency,mode)}</strong><span>{share.toFixed(1)}%</span></div>})}</div>
          </div>
          <div className="portfolio-instrument-bars"><ReactECharts option={barOption} style={{height:205,width:"100%"}} opts={{renderer:"canvas"}} notMerge/></div>
        </> : <p className="metric-sub">No instrument P&L data available.</p>}
      </section>


    </div>
    </>
  );
}
