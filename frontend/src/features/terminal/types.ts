/** Versioned, user-scoped domain contracts for the modular EdgeNest terminal. */
export const TERMINAL_SCHEMA_VERSION = 1 as const;

export type TerminalModuleKind =
  | "advanced-chart" | "market-overview" | "watchlist" | "economic-calendar"
  | "market-intelligence" | "market-screener" | "market-heatmap" | "price-alerts"
  | "open-positions" | "portfolio-risk" | "trading-journal" | "research-ideas";

export type TerminalChartType = "candles" | "bars" | "line" | "area" | "heikin-ashi";
export type TerminalFeedClass = "demo" | "live" | "delayed" | "synthetic" | "unavailable";

export interface TerminalGridPosition {
  /** Zero-based grid coordinates; validated by the workspace API. */
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface TerminalModuleInstance {
  id: string;
  kind: TerminalModuleKind;
  title?: string;
  position: TerminalGridPosition;
  config: Record<string, unknown>;
}

export interface TerminalIndicatorConfig {
  id: string;
  kind: "sma" | "ema" | "rsi" | "macd" | "bollinger-bands" | "atr" | "vwap" | "volume";
  enabled: boolean;
  parameters: Record<string, number | string | boolean>;
  style?: Record<string, string | number>;
}

export interface TerminalDrawingObject {
  id: string;
  kind: "horizontal-line" | "vertical-line" | "trendline" | "ray" | "rectangle" | "fibonacci" | "channel" | "text";
  instrument: string;
  timeframe: string;
  points: Array<{ time: number; price: string }>;
  style: Record<string, string | number | boolean>;
  locked: boolean;
  visible: boolean;
  updatedAt: string;
}

export interface TerminalChartLayout {
  id: string;
  instrument: string;
  timeframe: string;
  provider: string;
  chartType: TerminalChartType;
  indicators: TerminalIndicatorConfig[];
  drawings: TerminalDrawingObject[];
  showVolume: boolean;
}

export interface TerminalWorkspace {
  id: string;
  schemaVersion: typeof TERMINAL_SCHEMA_VERSION;
  /** Server-derived identity; never trusted from an untrusted client payload. */
  ownerId: string;
  organizationId: string;
  name: string;
  isDefault: boolean;
  modules: TerminalModuleInstance[];
  chartLayouts: TerminalChartLayout[];
  revision: number;
  createdAt: string;
  updatedAt: string;
}

export interface TerminalWorkspaceMutation {
  schemaVersion: typeof TERMINAL_SCHEMA_VERSION;
  expectedRevision: number;
  name?: string;
  modules?: TerminalModuleInstance[];
  chartLayouts?: TerminalChartLayout[];
}

/** Local drafts are caches only. Durable ownership and revision come from the API. */
export interface TerminalWorkspaceDraft {
  workspaceId: string;
  baseRevision: number;
  savedAt: string;
  workspace: Omit<TerminalWorkspace, "ownerId" | "organizationId" | "revision" | "createdAt" | "updatedAt">;
}
