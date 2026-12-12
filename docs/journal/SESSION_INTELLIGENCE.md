# Journal Session Intelligence

## Purpose

Classify trades from the UTC entry instant rather than relying on whether an importer supplied a session label. This is analytics metadata only; it does not affect orders, fills, risk checks or broker execution.

## Time model

- `journal_trades.opened_at` remains the canonical UTC instant.
- MT5 broker-local source timestamps must first be resolved by the existing broker/server timezone-intelligence flow. Session classification must never reinterpret or shift those source timestamps.
- Each owner has a reporting/display timezone. The default is `Africa/Lagos`.
- Session windows are defined in each market's own IANA timezone. This is intentionally separate from the display timezone: changing the display timezone must not change which market session a trade belongs to.

## Default windows

| Session | IANA timezone | Open | Close |
|---|---|---:|---:|
| Asia | `Asia/Tokyo` | 09:00 | 18:00 |
| London | `Europe/London` | 08:00 | 17:00 |
| New York | `America/New_York` | 08:00 | 17:00 |
| Overlap | Calculated | London and New York are both open | |

The overlap is calculated as the intersection of the configured London and New York windows. It takes precedence over the individual London and New York labels. If no configured window is open, the result is `Unclassified`.

All windows use same-day `HH:MM` intervals with open earlier than close. The API validates IANA timezone identifiers against the PostgreSQL timezone database. PostgreSQL's IANA tzdata applies historical and future daylight-saving transitions, including the weeks when US and UK clocks change on different dates.

## Overrides and recalculation

- A non-empty `journal_trades.session` is treated as an explicit/manual/source override and is preserved.
- A null or blank session is derived from `opened_at` and the owner's current session windows.
- Derived values are not persisted into the override column. Analytics recalculates them when read, so changing a session window automatically reclassifies historical auto-detected trades.
- Legacy labels `London/New York overlap`, `London / New York overlap`, `Asia/Pacific` and `Not classified` are normalized to the new labels for analytics display. Their underlying Journal records are not rewritten.
- Missing or invalid timestamps/settings fail closed to `Unclassified`; no heuristic session is assigned.

## API

- `GET /api/v1/journal/analytics/session-preferences` initializes and returns the authenticated owner's settings.
- `PUT /api/v1/journal/analytics/session-preferences` validates and saves the reporting timezone and the three configurable market windows.
- `GET /api/v1/journal/analytics/summary` uses manual overrides when present and otherwise derives the session from the UTC entry instant.

## Verification

The persistence integration test covers Asia, London, New York, overlap, outside-window classification, the US/UK DST transition mismatch, and missing timestamps. The API validates IANA zones and window ordering before saving preferences.
