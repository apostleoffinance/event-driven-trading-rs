import type { TerminalModuleKind } from "./types";

export interface TerminalModuleDefinition {
  kind: TerminalModuleKind;
  title: string;
  description: string;
  category: "charts" | "markets" | "research" | "portfolio";
  defaultSize: { w: number; h: number };
  /** Read-only until a separately reviewed capability is introduced. */
  access: "read-only";
}

export const TERMINAL_MODULE_CATALOG: readonly TerminalModuleDefinition[] = [
  { kind: "advanced-chart", title: "Advanced chart", description: "Interactive price charts and technical analysis.", category: "charts", defaultSize: { w: 8, h: 6 }, access: "read-only" },
  { kind: "market-overview", title: "Market overview", description: "Market prices, sessions and feed health.", category: "markets", defaultSize: { w: 4, h: 3 }, access: "read-only" },
  { kind: "watchlist", title: "Watchlist", description: "Monitor preferred instruments.", category: "markets", defaultSize: { w: 4, h: 4 }, access: "read-only" },
  { kind: "economic-calendar", title: "Economic calendar", description: "Scheduled macroeconomic events.", category: "research", defaultSize: { w: 4, h: 4 }, access: "read-only" },
  { kind: "market-intelligence", title: "Market intelligence", description: "News and contextual research.", category: "research", defaultSize: { w: 4, h: 5 }, access: "read-only" },
  { kind: "market-screener", title: "Market screener", description: "Filter instruments by market conditions.", category: "markets", defaultSize: { w: 6, h: 4 }, access: "read-only" },
  { kind: "market-heatmap", title: "Market heatmap", description: "Compare market performance visually.", category: "markets", defaultSize: { w: 4, h: 4 }, access: "read-only" },
  { kind: "price-alerts", title: "Price alerts", description: "View configured price conditions.", category: "research", defaultSize: { w: 3, h: 3 }, access: "read-only" },
  { kind: "open-positions", title: "Open positions", description: "Read-only connected-account positions.", category: "portfolio", defaultSize: { w: 6, h: 4 }, access: "read-only" },
  { kind: "portfolio-risk", title: "Portfolio & risk", description: "Account equity, exposure and risk summaries.", category: "portfolio", defaultSize: { w: 4, h: 4 }, access: "read-only" },
  { kind: "trading-journal", title: "Trading journal", description: "Review recorded trades and notes.", category: "portfolio", defaultSize: { w: 4, h: 4 }, access: "read-only" },
  { kind: "research-ideas", title: "Research ideas", description: "Saved analysis and trade hypotheses.", category: "research", defaultSize: { w: 4, h: 4 }, access: "read-only" },
] as const;
