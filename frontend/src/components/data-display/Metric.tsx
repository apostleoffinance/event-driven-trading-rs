import { formatPct } from "@/lib/format";
import { formatPerformanceValue, usePerformanceDisplay } from "@/features/performance/PerformanceDisplayProvider";
import { InfoTooltip } from "@/components/data-display/InfoTooltip";

export function Metric({
  label,
  value,
  sub,
  signed,
  pct,
  help,
  className,
  signValue,
}: {
  label: string;
  value: string;
  sub?: string;
  signed?: boolean;
  pct?: number;
  help?: string;
  className?: string;
  /** Raw numeric value used for sign styling when value is already formatted. */
  signValue?: number;
}) {
  const { mode } = usePerformanceDisplay();
  const display = Number.isFinite(Number(value)) ? formatPerformanceValue(value,"USD",mode) : value;
  const numericSign = signValue ?? Number(value);
  const cls =
    signed && Number.isFinite(numericSign) && numericSign !== 0
      ? numericSign > 0
        ? "pos"
        : "neg"
      : undefined;

  return (
    <div className={["metric panel", className].filter(Boolean).join(" ")}>
      <div className="metric-label">
        {label}
        {help ? <InfoTooltip label={label} content={help} /> : null}
      </div>
      <div className={`metric-value ${cls ?? ""}`}>{display}</div>
      {sub ? <div className="metric-sub">{sub}</div> : null}
      {pct !== undefined ? (
        <div className={`metric-sub ${pct >= 0 ? "pos" : "neg"}`}>
          {formatPct(pct)} today
        </div>
      ) : null}
    </div>
  );
}
