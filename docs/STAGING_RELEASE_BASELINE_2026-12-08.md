# EdgeNest Staging Release Baseline

**Baseline date:** 2026-12-08  
**Status:** API/BFF acceptance verified; browser regression runner prepared; production release not authorized.  
**Scope:** Isolated Cloudflare staging Worker and Render staging API only.

## 1. Release identity and deployment evidence

| Item | Recorded value |
|---|---|
| Repository | `apostleoffinance/event-driven-trading-rs` |
| Verified source change | PR #230 — `fix(cloudflare): route CI previews to staging API` |
| Merge commit | `2ac3002203666ffe013bab6302ad7d0d79b2e672` |
| Cloudflare staging Worker | `edgenest-ci-validation` |
| Staging Worker URL | `https://edgenest-ci-validation.edgenest.workers.dev` |
| Observed Worker version | `6` |
| Observed version ID | `26523901-de17-4f4d-ab36-5c00f499fd6b` |
| Version creation time | `2026-12-08T12:54:28.43543Z` |
| Version source | Wrangler upload |
| Render staging API | `https://edgenest-api-staging.onrender.com` |
| Render staging service ID | `srv-dcbup0nlk1mc73fouo9g` |

The inspected Worker version contained all four expected plain-text bindings, each pointing to the Render staging API:

- `API_GATEWAY_ORIGIN`
- `IDENTITY_API_ORIGIN`
- `JOURNAL_API_ORIGIN`
- `MARKET_DATA_API_ORIGIN`

**Provenance qualification:** the version metadata establishes the Worker version, creation time, and runtime bindings. The evidence collected for this baseline does not cryptographically bind that uploaded Worker version to the merge commit SHA. Treat the timing and matching configuration as an operational correlation, not a signed build-provenance attestation.

## 2. Architecture and environment boundary

```text
Browser
  | same-origin /api/bff/*
  v
Cloudflare Worker: edgenest-ci-validation
  | server-side HTTPS forwarding
  v
Render staging API
  |-- Identity/authentication
  |-- Journal
  |-- Market data
  `-- Gateway/API health
```

The frontend uses same-origin BFF routes. The browser does not need direct service-origin configuration or bearer-token access. The Worker receives service origins as server-side runtime variables.

### Environment separation

| Environment | Resource | Policy |
|---|---|---|
| Staging frontend | `edgenest-ci-validation` | Approved for staging validation |
| Staging backend | `edgenest-api-staging.onrender.com` | Approved for staging validation |
| Production frontend | `edgenest-frontend` | **Do not deploy, modify, or promote without separate explicit approval** |
| Production backend | `edgenest-api.onrender.com` | **Do not use for this acceptance suite** |

Never copy production secrets or database credentials into the staging Worker. Keep staging Worker variables as HTTPS origins without path suffixes.

## 3. Verified acceptance evidence

The following results were observed on 2026-12-08:

| Check | Evidence | Result |
|---|---|---|
| Render staging `/healthz` | HTTP 200, body `ok` | PASS |
| Cloudflare staging BFF `/api/bff/health` | HTTP 200, body `ok` | PASS |
| Worker runtime bindings | Four service origins point to Render staging | PASS |
| CSRF bootstrap | HTTP 204 and CSRF cookie | PASS |
| Registration | User created through BFF | PASS |
| Token handling | No access/refresh tokens in browser JSON; secure HttpOnly cookies | PASS |
| Session restore | Authenticated session restored | PASS |
| Journal accounts | Authenticated request returned expected data array | PASS |
| Market-data providers | Provider registry returned data | PASS |
| Market-data instruments | Instrument catalogue returned data | PASS |
| Refresh rotation | Removing access cookie restored session with a new access cookie | PASS |
| Logout | Session invalidated | PASS |
| Protected route after logout | Journal endpoint returned HTTP 401 | PASS |
| Login after logout | Same test identity logged in successfully | PASS |

**BFF/API acceptance result: 8/8 stages passed.**

A staging test identity was created by the recorded run:

`edgenest-preview-1796735068152-7c4db60c@example.com`

The existing `scripts/staging-bff-acceptance.mjs` is the repeatable API/BFF regression test. Each run creates a fresh uniquely named staging identity; it does not clean up that identity.

## 4. Repeatable staging release acceptance

A combined runner is provided at `scripts/staging-release-acceptance.sh`. It:

1. Requires an explicitly supplied staging frontend URL.
2. Rejects the production Worker hostname and unrecognized hosts.
3. Runs the eight-stage BFF/API acceptance test.
4. Runs the existing six-viewport Playwright UI regression suite against the staging Worker.
5. Enables the deployed BFF security checks (CSRF rejection and managed-session route protections).
6. Explicitly disables production API acceptance and pins the API URL to Render staging.
7. Writes browser screenshots to `artifacts/staging-acceptance/` by default.

From the repository root:

```bash
npm install --prefix frontend --no-save --package-lock=false playwright@1.65.1

STAGING_FRONTEND_URL="https://edgenest-ci-validation.edgenest.workers.dev" \
  bash scripts/staging-release-acceptance.sh
```

The Playwright browser binary must also be installed if it is not already available:

```bash
npx --prefix frontend playwright install chromium
```

The combined runner does not deploy or mutate Worker configuration. The BFF suite creates a test user in the staging backend. The browser suite uses deterministic fixtures for chart/UI interaction assertions and checks live staging BFF security boundaries.

## 5. Engineering validation lane

The isolated Cloudflare validation Worker configuration is `frontend/wrangler.ci.jsonc`. The frontend package's `cloudflare:ci` command currently runs:

- frontend lint;
- TypeScript typecheck;
- OpenNext Cloudflare build;
- QOS-020 guard negative tests;
- MT5 registry contract tests;
- MT5 Python adapter tests;
- TraderOS migration tooling tests;
- workspace release preflight.

A green run of these checks does not certify native Windows/macOS MetaTrader operation, PostgreSQL integration acceptance, browser acceptance, or backup restore readiness. Keep each omitted lane explicitly outstanding until its own evidence is recorded.

## 6. Release gate and operating procedure

A staging release candidate may be considered only when all of the following evidence is attached to the candidate commit:

- [x] Staging Worker and API origins verified.
- [x] Eight-stage BFF/API acceptance passed.
- [ ] Six-viewport Playwright staging regression passed using the combined runner.
- [ ] Cloudflare portable engineering validation passed for the candidate commit.
- [ ] Candidate commit and Worker version have traceable build/deployment provenance.
- [ ] Any required database, native-terminal, and backup/restore gates are separately evidenced or explicitly excluded from the release scope.

Production remains blocked until a separate release decision explicitly authorizes it. Do not run `wrangler deploy` with `frontend/wrangler.jsonc`, change `edgenest-frontend`, promote a production version, or point this acceptance runner at production as part of staging work.

## 7. Evidence maintenance

For each new staging candidate, append a dated record containing:

- source commit SHA and PR;
- Cloudflare Worker version ID, version number, and creation time;
- inspected runtime binding names and non-secret target origins;
- Render staging health/readiness results;
- BFF/API acceptance output;
- browser regression summary and screenshot artifact location;
- portable CI result and any outstanding test lanes.

Do not record secret values, access tokens, refresh tokens, passwords, database URLs, or private keys.
