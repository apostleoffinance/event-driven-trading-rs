# Cloudflare Workers deployment (Next.js 15 + OpenNext)

This is a Workers deployment, not Cloudflare Pages or Vercel. The deployment uses Cloudflare's documented OpenNext adapter for the existing Next.js 15 app.

## Local requirements
- Node.js 20.19+ (use the current supported Node LTS)
- npm
- Cloudflare account with Workers enabled
- Wrangler authenticated via `npx wrangler login`

## Install / prepare
From `frontend/`:
```bash
npm install
cp .dev.vars.example .dev.vars
npm run typecheck
npm run cloudflare:build
npm run cloudflare:preview
```
The preview command builds the OpenNext worker and runs it locally in the Workers runtime. This is the required runtime smoke test before deploying.

**Route verification:** the Next.js route table emitted during the build must include `/login` (from `src/app/login/page.tsx`) and `/market-data`. If either is absent, stop and inspect the local checkout before deploying:
```bash
git status --short
git log -1 --oneline
ls -la src/app/login/page.tsx
```
Do not deploy a Worker whose build route table omits the login page. A successful OpenNext bundle does not prove every intended route is present.

## Frontend API configuration

The browser does not receive API origins or bearer tokens. All browser requests use the same-origin `/api/bff/*` routes; the Worker forwards to the Rust services.

Configure these **server-only Worker Variables** in Cloudflare Worker Settings → Variables:
```env
API_GATEWAY_ORIGIN=https://edgenest-api.onrender.com
IDENTITY_API_ORIGIN=https://edgenest-api.onrender.com
JOURNAL_API_ORIGIN=https://edgenest-api.onrender.com
MARKET_DATA_API_ORIGIN=https://edgenest-api.onrender.com
```

The service-specific origins fall back to `API_GATEWAY_ORIGIN`. Keep values as HTTPS origins without path suffixes. Do not prefix them with `NEXT_PUBLIC_`; they are runtime-only Worker variables, not build variables. For local development, use loopback origins in `.dev.vars` as shown in `.dev.vars.example`.

## Temporary Workers URL
Authenticate to Cloudflare, then deploy:
```bash
npx wrangler whoami
npm run cloudflare:deploy
```
With `workers_dev: true`, Wrangler deploys to a temporary `https://edgenest-frontend.<your-workers-subdomain>.workers.dev` URL. The actual subdomain is account-specific; do not assume or hardcode it.

## Cloudflare Workers Builds (Git integration)
- Repository: `apostleoffinance/event-driven-trading-rs`
- Root directory: `frontend`
- Build command: `npm run cloudflare:build`
- Deploy command: `npx wrangler deploy`
- Node version: 20.19+ / current supported Node LTS
- Configure the four server-only BFF API origins as Worker Variables. Do not expose service origins through `NEXT_PUBLIC_*` build variables.
- Do not store secrets in `NEXT_PUBLIC_*` variables.

## Dedicated Cloudflare-native CI validation Worker

The repository includes an isolated validation Worker configuration at `wrangler.ci.jsonc`, named `edgenest-ci-validation`. It is separate from the production/application Worker `edgenest-frontend`.

Workers Builds is configured to:
- run `npm run cloudflare:ci` from the `frontend/` root;
- deploy main-branch builds only to `edgenest-ci-validation`;
- create Cloudflare Worker Previews for pull-request branches using the documented `npx wrangler preview --config wrangler.ci.jsonc` command;
- publish native build check runs and PR preview comments through Cloudflare's GitHub integration.

The build watch paths include `frontend/**`, `scripts/**`, and `adapters/mt5-python/**` because the CI command executes tests from all three locations. Changes to those test inputs must trigger validation.

### One-time provisioning

1. Install/authorize the Cloudflare Workers & Pages GitHub App for `apostleoffinance/event-driven-trading-rs`.
2. From `frontend/`, deploy the isolated validation Worker once:
   ```bash
   npm ci && npm run cloudflare:build && npx wrangler deploy --config wrangler.ci.jsonc
   ```
   This creates only `edgenest-ci-validation`; it does not deploy `edgenest-frontend`.
3. Create a Workers Builds build token for that Worker in Cloudflare Dashboard → Workers & Pages → `edgenest-ci-validation` → Settings → Builds.
4. Create a **user-owned** Cloudflare API token with Account → Workers Builds Configuration: Edit and Workers Scripts: Read for the EdgeNest account. The Builds API rejects account-owned tokens for this configuration API.
5. From the repository root, configure the Git integration:
   ```bash
   export CF_ACCOUNT_ID="..."
   export CF_API_TOKEN="..."
   export CF_BUILD_TOKEN_UUID="..."
   bash scripts/cloudflare-ci/configure-workers-builds.sh
   ```

The setup script discovers the immutable Worker tag and GitHub repository/account IDs, then creates or updates the Workers Builds configuration. It does not print token values.

### Staging release baseline

The recorded staging deployment, verified BFF/API acceptance evidence, environment boundary, and repeatable release acceptance command are maintained in [`docs/STAGING_RELEASE_BASELINE_2026-12-08.md`](../docs/STAGING_RELEASE_BASELINE_2026-12-08.md). Run the combined acceptance runner only against `edgenest-ci-validation` or its matching staging preview; it explicitly disables production API checks.

## Validation scope and safety

- Pull-request builds create isolated Previews for `edgenest-ci-validation`; they do not deploy the EdgeNest production Worker.
- Main-branch builds deploy only `edgenest-ci-validation`.
- The validation command runs frontend lint, TypeScript typecheck, OpenNext Cloudflare compilation, QOS-020 guard negative tests, MT5 registry and Python adapter contracts, TraderOS migration unit tests, and workspace release preflight.
- A green Cloudflare check proves only those frontend and portable Python/shell gates. It does **not** certify Rust, QOS-020/PostgreSQL integration, native Windows/macOS MT5, browser acceptance, or encrypted backups.
- Do not mark omitted tests as passed. Keep them explicitly outstanding until a supported execution target exists.
- Do not copy production API secrets into this validation Worker. It is a build/preview artifact, not a live EdgeNest environment.

## Production domain (later)
After purchasing and adding `edgenest.com` to Cloudflare:
- attach `app.edgenest.com` as a custom domain to the application Worker;
- configure DNS through Cloudflare (avoid manually proxying a conflicting Worker route);
- add WAF rules and rate limits at the edge;
- verify TLS, redirects, and API origins before public launch.

## Security and operational notes
- The frontend uses API-backed data only; it does not seed or fabricate trading accounts, positions, orders, or events. A successful Worker deployment does not make broker execution or backend services live.
- Do not expose broker credentials, MT5 secrets, database URLs, or auth secrets to browser code or `NEXT_PUBLIC_*` variables.
- WAF/rate limiting must be configured on the relevant Cloudflare zone/hostname once the domain exists. Worker-level throttling can be added for specific endpoints, but edge rules require Cloudflare account/zone access.
- Deployment requires Cloudflare authentication. The Git repo connection alone does not authorize this workspace to deploy into the user's Cloudflare account.
