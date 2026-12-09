"use client";

import dynamic from "next/dynamic";
import { useMemo } from "react";
import { formatMoney, formatNumber, moneyToNumber } from "@/lib/format";
import type { EquityPoint } from "@/types/domain";
import { usePerformanceDisplay } from "@/features/performance/PerformanceDisplayProvider";

const ReactECharts = dynamic(() => import("echarts-for-react"), { ssr: false });

function readCssVar(name: string, fallback: string): string {
  if (typeof window === "undefined") return fallback;
  const value = getComputedStyle(document.documentElement)
    .getPropertyValue(name)
    .trim();
  return value || fallback;
}

export function EquityChart({ series }: { series: EquityPoint[] }) {
  const { mode } = usePerformanceDisplay();

  const option = useMemo(() => {
    const muted = readCssVar("--chart-muted", "#a8b3c2");
    const dim = readCssVar("--chart-dim", "#7d8a9a");
    const grid = readCssVar("--chart-grid", "#1e2530");
    const axis = readCssVar("--chart-axis", "#2a3340");
    const line = readCssVar("--chart-line", "#4b93ff");
    const dd = readCssVar("--chart-dd", "#ef6b78");
    const area = readCssVar("--chart-area", "rgba(8,67,96,0.18)");

    const base = series.length ? moneyToNumber(series[0].equity) : 0;
    const equityValues = series.map(point => moneyToNumber(point.equity));
    const displayEquity = (value:number) => mode==="hidden"||mode==="r" ? "••••" : mode==="percentage" ? (base>0?Number(value).toFixed(2)+"%":"—") : formatMoney(value);
    return {
      backgroundColor: "transparent",
      textStyle: {
        fontFamily: '"Inter", -apple-system, "Segoe UI", sans-serif',
        fontSize: 12,
      },
      grid: { left: 52, right: 20, top: 28, bottom: 36 },
      tooltip: {
        trigger: "axis",
        formatter: (items: Array<{ seriesName: string; value: number; axisValue: string }>) =>
          [items[0]?.axisValue ?? "", ...items.map((item) => item.seriesName + ": " + (item.seriesName === "Equity" ? displayEquity(item.value) : formatNumber(item.value, 2) + "%"))].join("<br/>"),
      },
      legend: {
        data: [mode==="percentage" ? "Return %" : "Equity"],
        textStyle: { color: muted, fontSize: 12 },
        top: 0,
      },
      xAxis: {
        type: "category",
        data: series.map((p) => p.time),
        axisLabel: { color: dim, fontSize: 12, formatter: (value: number) => formatNumber(value, 2) },
        axisLine: { lineStyle: { color: axis } },
      },
      yAxis: {
        {
          type: "value",
          scale: true,
          axisLabel: { color: dim, fontSize: 12, formatter: (value:number) => mode==="percentage" ? (base>0?Number(value).toFixed(1)+"%":"—") : mode==="hidden"||mode==="r" ? "••••" : formatMoney(value) },
          splitLine: { lineStyle: { color: grid } },
        },
      series: [
        {
          name: mode==="percentage" ? "Return %" : "Equity",
          type: "line",
          smooth: true,
          showSymbol: false,
          data: mode==="percentage" ? equityValues.map(value=>base>0?((value-base)/base)*100:null) : equityValues,
          lineStyle: { color: line, width: 2 },
          areaStyle: {
            color: area,
          },
        },
      ],
    };
  }, [series, mode]);

  return (
    <ReactECharts
      option={option}
      style={{ height: 300, width: "100%" }}
      opts={{ renderer: "canvas" }}
      notMerge
    />
  );
}


export function DrawdownChart({ series }: { series: EquityPoint[] }) {
  const option = useMemo(() => {
    const dim = readCssVar("--chart-dim", "#7d8a9a");
    const grid = readCssVar("--chart-grid", "#1e2530");
    const axis = readCssVar("--chart-axis", "#2a3340");
    const dd = readCssVar("--chart-dd", "#ef6b78");
    return {
      backgroundColor: "transparent",
      grid: { left: 52, right: 20, top: 18, bottom: 36 },
      tooltip: { trigger: "axis", formatter: (items: Array<{value:number;axisValue:string}>) => [items[0]?.axisValue ?? "", "Drawdown: " + Number(items[0]?.value ?? 0).toFixed(2) + "%"].join("<br/>") },
      xAxis: { type: "category", data: series.map(point => point.time), axisLabel: { color: dim, fontSize: 12 }, axisLine: { lineStyle: { color: axis } } },
      yAxis: { type: "value", min: 0, max: (value: {max:number}) => Math.max(1, Math.ceil(value.max / 5) * 5), axisLabel: { color: dim, fontSize: 12, formatter: (value:number) => Number(value).toFixed(1) + "%" }, splitLine: { lineStyle: { color: grid } } },
      series: [{ name: "Drawdown", type: "line", smooth: true, showSymbol: false, data: series.map(point => Math.max(0, point.drawdownPct)), lineStyle: { color: dd, width: 2 }, areaStyle: { color: "rgba(225,110,117,0.12)" } }],
    };
  }, [series]);
  return <ReactECharts option={option} style={{height:220,width:"100%"}} opts={{renderer:"canvas"}} notMerge />;
}
