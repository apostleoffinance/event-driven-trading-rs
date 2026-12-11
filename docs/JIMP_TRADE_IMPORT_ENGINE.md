# JIMP-001 to JIMP-004 — Trade Import Engine

## Scope implemented in this branch

- Shared canonical import contracts for platforms, trades, executions, timestamps, account metadata, report totals and validation issues.
- File inspection and SHA-256 fingerprinting.
- XLSX reader using Calamine, with ZIP entry-count and total uncompressed-size limits, workbook sheet/dimension limits, and malformed-file rejection.
- CSV reader with quoted-field, escaped-quote, CRLF and embedded-newline handling.
- HTML table reader for supported exported report tables.
- Structural report detection and a platform adapter registry.
- First adapter: TenTrade MT5 Trade History XLSX profile (Positions, Orders, Deals, optional Results).

## MT5 extraction semantics

The Positions table is the source of the canonical position/trade summary. Its Position ticket is the stable Journal source trade ID. Deals are preserved as execution facts. The opening deal is associated by its Order ticket matching the position ticket. Closing deals are assigned only when symbol, opposing side, time window, remaining volume and close-time preference identify one position. Multiple candidates produce a warning and remain unlinked; the engine does not guess.

The adapter extracts account number, currency, broker server, account environment, margin mode, report date, positions, deals, orders, SL/TP, prices, quantity, commission, swap, fee and source P&L. Raw source rows and IDs are retained in provenance.

Net P&L is populated only when the source provides gross P&L, commission, swap and complete linked deal fee information. It is gross P&L + commission + swap + other fees. Missing fees are not silently defaulted to zero. Report-level Results.Total Net Profit is compared with the sum of position net P&L only when all closed positions are comparable.

## Timestamp policy

The inspected TenTrade XLSX reports contain server-local timestamps without an explicit UTC offset. The adapter preserves the original text and parsed naive local datetime, leaves timezone and UTC unset, and emits server_timezone_unconfirmed. It does not reuse the unverified UTC+2/UTC+3 assumption from an earlier CSV transformation.

## Boundaries

This crate does not write to the Journal database, create OMS orders/fills, or perform live trading. Authenticated upload staging, preview lifecycle, confirmation, persistence and CSV export remain later integration tasks (JIMP-010 to JIMP-012). MT4 and cTrader adapters are intentionally not included in this milestone.

## Validation status

The source was added through the GitHub repository API. Rust formatting, compilation, unit tests, and staging verification have not been run in this environment. The new Calamine/ZIP dependencies also require Cargo.lock regeneration with the repository's Rust toolchain before any --locked build can pass. Do not merge or deploy until the lockfile is regenerated and cargo fmt --check, cargo check --workspace --all-targets, and the MT5 fixture regression tests pass.