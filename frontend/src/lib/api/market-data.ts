import { apiRequest, requireApiMode } from "@/lib/api/client";

export type MarketDataProvider = { id: string; status?: unknown; name?: string; [key: string]: unknown };

export function isProviderSelectable(provider: MarketDataProvider): boolean {
  if (!provider.status || typeof provider.status !== "object") return true;
  const state = String((provider.status as { state?: unknown }).state ?? "").toLowerCase();
  return !["disabled", "not_implemented", "unavailable"].includes(state);
}

export function providerStatusLabel(provider: MarketDataProvider): string {
  if (!provider.status || typeof provider.status !== "object") return "Status unavailable";
  const status = provider.status as { state?: unknown; reason?: unknown };
  const state = String(status.state ?? "unknown").toLowerCase();
  const labels: Record<string, string> = {
    available: "Available",
    demo: "Demo data",
    disabled: "Disabled",
    not_implemented: "Not supported yet",
    unavailable: "Unavailable",
  };
  const label = labels[state] ?? "Status unavailable";
  return typeof status.reason === "string" && status.reason.length ? `${label} — ${status.reason}` : label;
}
export type MarketInstrument = { id: string; symbol?: string; name?: string; [key: string]: unknown };
export type FxConversionResponse = {
  from:string; to:string; amount:string; converted_amount:string; rate:string; source:string; method:string;
  freshness:string; age_seconds:number|null; timestamp:string|null; assumed:boolean; stale_allowed:boolean; disclaimer:string;
};
export type Candle = { timestamp_ms: number; open: number; high: number; low: number; close: number; volume?: number };
export type CTraderFeedHealth = { provider: string; state: "available" | "stale" | "disconnected"; environment: "demo"; last_event_at_ms: number | null; age_ms: number | null; stale_after_ms: number; detail?: string | null };
export type CandleResponse = { candles: Candle[]; count?: number; classification?: string; last_updated_at?: string; freshness?: unknown; [key: string]: unknown };

export const marketDataApi = {
  async providers() { requireApiMode(); return (await apiRequest<{ providers: MarketDataProvider[] }>("/api/v1/market-data/providers", { auth: false, service: "market-data" })).providers; },
  async instruments() { requireApiMode(); return (await apiRequest<{ instruments: MarketInstrument[] }>("/api/v1/market-data/instruments", { auth: false, service: "market-data" })).instruments; },
  async candles(input: { instrument: string; timeframe: string; limit?: number; provider?: string; from?: string; to?: string }) {
    requireApiMode();
    const params = new URLSearchParams({ instrument: input.instrument, timeframe: input.timeframe });
    if (input.limit !== undefined) params.set("limit", String(input.limit));
    if (input.provider) params.set("provider", input.provider);
    if (input.from) params.set("from", input.from);
    if (input.to) params.set("to", input.to);
    return apiRequest<CandleResponse>(`/api/v1/market-data/candles?${params.toString()}`, { auth: false, service: "market-data" });
  },
  async fxConvert(input:{from:string;to:string;amount?:number;allow_stale?:boolean}) {
    requireApiMode();
    const params=new URLSearchParams({from:input.from,to:input.to});
    if(input.amount!==undefined)params.set("amount",String(input.amount));
    if(input.allow_stale)params.set("allow_stale","true");
    return apiRequest<FxConversionResponse>(`/api/v1/market-data/fx/convert?${params.toString()}`,{auth:false,service:"market-data"});
  },
  async ctraderHealth() { requireApiMode(); return apiRequest<CTraderFeedHealth>("/api/v1/market-data/ctrader/health", { auth: false, service: "market-data" }); },
  async mt5Latest() { requireApiMode(); return apiRequest<unknown>("/api/v1/market-data/mt5/latest", { auth: false, service: "market-data" }); },
};
