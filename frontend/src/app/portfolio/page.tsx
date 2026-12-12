"use client";

import { useEffect, useMemo, useState } from "react";
import { DrawdownChart, EquityChart } from "@/components/charts/EquityChart";
import { Metric } from "@/components/data-display/Metric";
import { InfoTooltip } from "@/components/data-display/InfoTooltip";
import { GradientAccountCard } from "@/components/data-display/GradientAccountCard";
import { PageHeader } from "@/components/layout/PageHeader";
import { PortfolioBreakdown } from "@/components/portfolio/PortfolioBreakdown";

import { formatPerformanceValue, usePerformanceDisplay } from "@/features/performance/PerformanceDisplayProvider";
import { getRepositories } from "@/lib/repositories";
import type { EquityPoint, PortfolioSnapshot, Position } from "@/types/domain";
import { journalApi, type JournalTrade, type JournalExposureReport } from "@/lib/api/journal";

type JournalPortfolioAccount = {
  account_id: string;
  name: string;
  currency: string;
  initial_balance: string;
  realized_net_pnl: string | null;
  net_cash_movements: string;
  journal_equity: string | null;
  unconverted_trade_count: number;
  trade_count: number;
  linked_trading_account_id: string | null;
};

const emptyPortfolio: PortfolioSnapshot = {
  totalEquity: "0", balance: "0", availableCapital: "0", dailyPnl: "0",
  unrealizedPnl: "0", realizedPnl: null, cumulativeReturnPct: 0, drawdownPct: 0,
  maxDrawdownPct: null, grossExposure: "0", netExposure: "0", exposurePct: 0,
  equitySeries: [], pnlByStrategy: [], pnlByInstrument: [],
};

const amount = (value: string | null | undefined) => {
  const parsed = Number(value ?? 0);
  return Number.isFinite(parsed) ? parsed : 0;
};

export default function PortfolioPage() {
  const { mode: performanceMode } = usePerformanceDisplay();
  const [brokerPortfolio, setBrokerPortfolio] = useState<PortfolioSnapshot | null>(null);
  const [brokerPositions, setBrokerPositions] = useState<Position[]>([]);
  const [brokerError, setBrokerError] = useState<string | null>(null);
  const [journalAccounts, setJournalAccounts] = useState<JournalPortfolioAccount[]>([]);
  const [journalTrades, setJournalTrades] = useState<JournalTrade[]>([]);
  const [journalExposure, setJournalExposure] = useState<JournalExposureReport | null>(null);
  const [journalError, setJournalError] = useState<string | null>(null);
  const [brokerLoading, setBrokerLoading] = useState(true);
  const [journalLoading, setJournalLoading] = useState(true);

  useEffect(() => {
    let active = true;
    Promise.all([getRepositories().portfolio.getSnapshot(), getRepositories().positions.listPositions()])
      .then(([snapshot, positions]) => { if (active) { setBrokerPortfolio(snapshot); setBrokerPositions(positions); } })
      .catch((error: unknown) => { if (active) setBrokerError(error instanceof Error ? error.message : "Trading portfolio is unavailable."); })
      .finally(() => { if (active) setBrokerLoading(false); });

    const loadAllJournalTrades = async () => {
      const all: JournalTrade[] = [];
      const pageSize = 500;
      const maxTrades = 10000;
      while (all.length < maxTrades) {
        const page = await journalApi.listTrades({ limit: pageSize, offset: all.length });
        all.push(...page.data);
        if (page.data.length < pageSize) break;
      }
      return all;
    };

    journalApi.journalExposure().then(report => { if (active) setJournalExposure(report); }).catch(() => { /* Exposure remains unavailable until the Journal API is upgraded. */ });

    Promise.all([journalApi.journalPortfolio(), loadAllJournalTrades()])
      .then(([accounts, trades]) => {
        if (!active) return;
        setJournalAccounts(accounts);
        setJournalTrades(trades);
      })
      .catch((error: unknown) => {
        if (active) setJournalError(error instanceof Error ? error.message : "Unable to load Journal portfolio data.");
      })
      .finally(() => { if (active) setJournalLoading(false); });

    return () => { active = false; };
  }, []);

  const currencies = useMemo(() => Array.from(new Set(journalAccounts.map((account) => account.currency.toUpperCase()))), [journalAccounts]);
  const singleCurrency = currencies.length === 1;
  const journalInitial = useMemo(() => journalAccounts.reduce((sum, account) => sum + amount(account.initial_balance), 0), [journalAccounts]);
  const journalCurrencyComplete = journalAccounts.every(account => account.unconverted_trade_count === 0);
  const journalRealized = useMemo(() => journalCurrencyComplete ? journalAccounts.reduce((sum, account) => sum + amount(account.realized_net_pnl), 0) : null, [journalAccounts, journalCurrencyComplete]);
  const journalEquity = useMemo(() => journalCurrencyComplete && journalAccounts.every(account => account.journal_equity !== null) ? journalAccounts.reduce((sum, account) => sum + amount(account.journal_equity), 0) : null, [journalAccounts, journalCurrencyComplete]);

  const closedTrades = useMemo(() => journalTrades
    .filter((trade) => trade.status.toLowerCase() === "closed" && trade.closed_at && trade.net_pnl !== null && trade.net_pnl !== undefined)
    .sort((a, b) => new Date(a.closed_at!).getTime() - new Date(b.closed_at!).getTime()), [journalTrades]);

  const journalCurve = useMemo<EquityPoint[]>(() => {
    if (!singleCurrency || journalAccounts.length === 0 || journalEquity === null || journalAccounts.some(account => amount(account.net_cash_movements) !== 0)) return [];
    let equity = journalInitial;
    let peak = equity;
    let maxDrawdown = 0;
    const points: EquityPoint[] = [{
      time: "Starting balance", equity: equity.toFixed(2), realizedPnl: "0", drawdownPct: 0,
    }];
    for (const trade of closedTrades) {
      equity += amount(trade.net_pnl);
      peak = Math.max(peak, equity);
      const drawdownPct = peak > 0 ? ((peak - equity) / peak) * 100 : 0;
      maxDrawdown = Math.max(maxDrawdown, drawdownPct);
      points.push({
        time: new Date(trade.closed_at!).toLocaleDateString(),
        equity: equity.toFixed(2),
        realizedPnl: amount(trade.net_pnl).toFixed(2),
        drawdownPct,
      });
    }
    return points;
  }, [singleCurrency, journalAccounts, journalInitial, journalEquity, closedTrades]);

  const journalByInstrument = useMemo(() => {
    const totals = new Map<string, number>();
    for (const trade of closedTrades) totals.set(trade.symbol, (totals.get(trade.symbol) ?? 0) + amount(trade.net_pnl));
    return Array.from(totals, ([instrumentId, pnl]) => ({ instrumentId, pnl: pnl.toFixed(2) }));
  }, [closedTrades]);

  const journalBySetup = useMemo(() => {
    const totals = new Map<string, number>();
    for (const trade of closedTrades) {
      const key = trade.setup_id || "Unclassified";
      totals.set(key, (totals.get(key) ?? 0) + amount(trade.net_pnl));
    }
    return Array.from(totals, ([strategyId, pnl]) => ({ strategyId, pnl: pnl.toFixed(2) }));
  }, [closedTrades]);

  const journalOpenTrades = useMemo(() => journalTrades.filter(trade => trade.status.toLowerCase() === "open"), [journalTrades]);
  const linkedTradingAccounts = useMemo(() => new Map(journalAccounts.filter(account => account.linked_trading_account_id).map(account => [account.linked_trading_account_id!, account.account_id])), [journalAccounts]);
  // Journal is the canonical activity ledger. Count every open Journal trade, then add only broker positions that do not match a linked Journal trade.
  const brokerOnlyPositions = useMemo(() => brokerPositions.filter(position => {
    const journalAccountId = linkedTradingAccounts.get(position.accountId);
    if (!journalAccountId) return true;
    return !journalOpenTrades.some(trade => {
      if (trade.journal_account_id !== journalAccountId) return false;
      const sameSourceId = Boolean(trade.source_trade_id && trade.source_trade_id === position.id);
      const samePosition = trade.symbol.trim().toUpperCase() === position.instrumentId.trim().toUpperCase()
        && trade.direction.toLowerCase() === position.side.toLowerCase()
        && Math.abs(amount(trade.quantity) - amount(position.quantity)) < 0.00000001
        && Math.abs(amount(trade.entry_price) - amount(position.entryPrice)) < 0.00000001;
      return sameSourceId || samePosition;
    });
  }), [brokerPositions, journalOpenTrades, linkedTradingAccounts]);
  const brokerOpenPositions = brokerOnlyPositions.length;
  const totalOpenPositions = brokerOpenPositions + journalOpenTrades.length;
  const journalPositionsCovered = journalOpenTrades.every(trade => {
    const linkedBrokerAccount = journalAccounts.find(account => account.account_id === trade.journal_account_id)?.linked_trading_account_id;
    if (!linkedBrokerAccount) return false;
    return brokerPositions.some(position => {
      if (position.accountId !== linkedBrokerAccount) return false;
      const sameSourceId = Boolean(trade.source_trade_id && trade.source_trade_id === position.id);
      const samePosition = trade.symbol.trim().toUpperCase() === position.instrumentId.trim().toUpperCase()
        && trade.direction.toLowerCase() === String(position.side).toLowerCase()
        && Math.abs(amount(trade.quantity) - amount(position.quantity)) < 0.00000001
        && Math.abs(amount(trade.entry_price) - amount(position.entryPrice)) < 0.00000001;
      return sameSourceId || samePosition;
    });
  });
  const hasBrokerEquity = brokerPortfolio !== null;
  const useJournalFallback = !hasBrokerEquity && journalAccounts.length > 0 && singleCurrency && journalCurrencyComplete && journalEquity !== null;
  const p = brokerPortfolio ?? emptyPortfolio;
  const currency = singleCurrency ? currencies[0] : undefined;
  const realizedPnl = useJournalFallback && journalRealized !== null ? journalRealized.toFixed(2) : p.realizedPnl;
  const cumulativeReturn = useJournalFallback && journalInitial > 0 && journalRealized !== null ? (journalRealized / journalInitial) * 100 : p.cumulativeReturnPct;
  const drawdown = useJournalFallback && journalCurve.length > 0 ? Math.max(...journalCurve.map((point) => point.drawdownPct)) : p.drawdownPct;
  const equitySeries = useJournalFallback ? journalCurve : p.equitySeries;
  const pnlByStrategy = useJournalFallback ? journalBySetup : p.pnlByStrategy;
  const pnlByInstrument = useJournalFallback ? journalByInstrument : p.pnlByInstrument;
  const isLoading = brokerLoading && journalLoading;

  if (isLoading) return <div className="loading">Loading portfolio…</div>;

  return (
    <div className="portfolio-workspace">
      <PageHeader
        title="Portfolio"
        description="Account → Positions → Exposure → P&L. Analytical view only — no rebalancing."
      />
      {useJournalFallback ? (
        <p className="metric-sub" role="status">Showing Journal-ledger portfolio metrics because broker-reported equity is unavailable. Linked accounts are counted once; Journal and broker figures are never added together.</p>
      ) : null}
      {!singleCurrency && journalAccounts.length > 0 ? (
        <p className="metric-sub" role="status">Journal accounts use multiple currencies ({currencies.join(", ")}). Their balances are shown separately below and are not combined without an FX conversion source.</p>
      ) : null}
      {brokerError && !useJournalFallback ? <div className="error" role="alert">Trading portfolio unavailable: {brokerError}</div> : null}
      {journalExposure ? (
        <section className="panel" style={{marginBottom:12}} aria-live="polite">
          <h2 className="panel-title">JOURNAL OPEN EXPOSURE</h2>
          <p className="metric-sub">{journalExposure.valued_positions} valued · {journalExposure.unvalued_positions} unvalued · reporting currency {journalExposure.reporting_currency}</p>
          {journalExposure.coverage_complete ? <p>Net exposure: {journalExposure.signed_net_exposure} {journalExposure.reporting_currency} · Gross exposure: {journalExposure.gross_exposure} {journalExposure.reporting_currency}</p> : <p className="metric-sub">Complete monetary totals are withheld because at least one position has no verified mark or conversion rate. Journal-only exposure will not be estimated from chart candles.</p>}
        </section>
      ) : null}
      <div className="grid grid-kpi" style={{ marginBottom: 12 }}>
        <GradientAccountCard eyebrow="CONNECTED BROKER" title="Broker equity">
          <div className="portfolio-equity-value">{hasBrokerEquity ? formatPerformanceValue(p.totalEquity,currency ?? "USD",performanceMode) : "Unavailable"}</div>
          <div className="portfolio-equity-caption">{hasBrokerEquity ? "Broker-reported equity · independent of Journal balances" : "No broker equity snapshot is available"}</div>
        </GradientAccountCard>
        <Metric label="JOURNAL EQUITY" value={!singleCurrency ? "Multiple currencies" : journalEquity === null ? "Incomplete" : formatPerformanceValue(journalEquity.toFixed(2),currency ?? "USD",performanceMode)} className="portfolio-brand-card" sub={!singleCurrency ? "Journal balances remain separate by account currency" : journalEquity === null ? "At least one closed trade has missing P&L or a different P&L currency; reconcile it before account equity can be reported." : "Manual Journal ledger · opening balance + cash movements + realized trade P&L"} />
        <Metric label="REALIZED P&L" value={realizedPnl === null ? "Unknown" : formatPerformanceValue(realizedPnl,currency ?? "USD",performanceMode,{percentage:journalRealized !== null && journalInitial>0?(journalRealized/journalInitial)*100:null})} signed signValue={realizedPnl === null ? undefined : amount(realizedPnl)} className="portfolio-brand-card portfolio-brand-card--realized" help="The profit or loss from trades that have been closed. It does not include the changing result of open trades." />
        <Metric label="UNREALIZED P&L" value={formatPerformanceValue(useJournalFallback ? "0" : p.unrealizedPnl,currency ?? "USD",performanceMode)} signed signValue={amount(useJournalFallback ? "0" : p.unrealizedPnl)} className="portfolio-brand-card portfolio-brand-card--unrealized" help={useJournalFallback ? "Displayed as $0.00 because broker-valued open-position P&L is not available in Journal-ledger mode; this is a placeholder, not a verified zero P&L." : "The current profit or loss on trades that are still open. This amount can change as market prices move."} />
        <div className="metric panel portfolio-brand-card portfolio-brand-card--return">
          <div className="metric-label">CUMULATIVE RETURN <InfoTooltip label="Cumulative return" content="The percentage gain or loss compared with the starting balance over the selected period." /></div>
          <div className={`metric-value ${cumulativeReturn >= 0 ? "pos" : "neg"}`}>{cumulativeReturn.toFixed(2)}%</div>
          <div className="metric-sub">{drawdown.toFixed(2)}% max drawdown</div>
        </div>
      </div>
      <div className="panel portfolio-journal-panel" style={{ marginBottom: 12 }}>
        <div className="panel-title">JOURNAL ACCOUNT PERFORMANCE</div>
        <p className="metric-sub">Journal account performance is shown separately from broker-reported equity, including linked accounts. Values use initial balance plus recorded closed-trade net P&L; deposits, withdrawals and unrealized P&L are excluded.</p>
        {journalLoading ? <div className="loading">Loading Journal accounts…</div> : journalError ? <div className="error" role="alert">{journalError}</div> : journalAccounts.length === 0 ? <p className="metric-sub">No Journal accounts found.</p> : (
          <div style={{ overflowX: "auto" }}>
            <table className="data-table">
              <thead><tr><th>Account</th><th>Currency</th><th>Initial balance</th><th>Realized net P&L</th><th>Journal equity</th><th>Linked trading account</th><th>Trades</th></tr></thead>
              <tbody>{journalAccounts.map((account) => (
                <tr key={account.account_id}>
                  <td>{account.name}</td><td>{account.currency}</td>
                  <td className="num">{formatPerformanceValue(account.initial_balance,account.currency,performanceMode)}</td>
                  <td className={`num ${account.realized_net_pnl === null ? "" : amount(account.realized_net_pnl) >= 0 ? "pos" : "neg"}`}>{account.realized_net_pnl === null ? "Unconverted P&L" : formatPerformanceValue(account.realized_net_pnl,account.currency,performanceMode,{percentage:Number(account.initial_balance)>0?(Number(account.realized_net_pnl)/Number(account.initial_balance))*100:null})}</td>
                  <td className="num">{account.journal_equity === null ? "Incomplete" : formatPerformanceValue(account.journal_equity,account.currency,performanceMode)}</td>
                  <td>{account.linked_trading_account_id || "Journal only"}</td><td className="num">{account.trade_count}</td>
                </tr>
              ))}</tbody>
            </table>
          </div>
        )}
      </div>
      <PortfolioBreakdown
        strategies={pnlByStrategy.map(row => ({ key: row.strategyId, pnl: row.pnl }))}
        instruments={pnlByInstrument.map(row => ({ key: row.instrumentId, pnl: row.pnl }))}
        currency={currency ?? "USD"}
        exposureAvailable={brokerPortfolio !== null && journalPositionsCovered}
        openPositions={totalOpenPositions}
        brokerOpenPositions={brokerOpenPositions}
        journalOpenPositions={journalOpenTrades.length}
        grossExposure={p.grossExposure}
        netExposure={p.netExposure}
        exposurePct={p.exposurePct}
      />
      <div className="panel portfolio-equity-panel" style={{ marginTop: 12 }}>
        <div className="panel-title">EQUITY CURVE</div>
        {equitySeries.length > 0 ? <EquityChart series={equitySeries} /> : <p className="metric-sub">No historical equity series is available yet.</p>}
      </div>
      <div className="panel portfolio-equity-panel portfolio-drawdown-panel" style={{ marginTop: 12 }}>
        <div className="panel-title">DRAWDOWN</div>
        {equitySeries.length > 0 ? <DrawdownChart series={equitySeries} /> : <p className="metric-sub">No historical drawdown series is available yet.</p>}
      </div>
      {journalAccounts.length > 0 && singleCurrency && useJournalFallback && journalRealized !== null && journalEquity !== null ? (
        <p className="metric-sub">Journal portfolio: {formatPerformanceValue(journalInitial.toFixed(2),currency!,performanceMode)} starting balance · {formatPerformanceValue(journalRealized.toFixed(2),currency!,performanceMode,{percentage:journalInitial>0?(journalRealized/journalInitial)*100:null})} realized P&L · {closedTrades.length} closed trades included in the equity curve.</p>
      ) : null}
    </div>
  );
}
