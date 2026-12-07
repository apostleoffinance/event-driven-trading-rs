# EdgeNest Cloudflare-Only CI/CD Migration

**Status:** Free-tier implementation plan and migration baseline  
**Target:** Cloudflare-native build, validation, browser acceptance, artifact storage, scheduled backup, and deployment orchestration  
**Source control:** GitHub remains the source-code and pull-request system  
**Safety:** Staging-first. Do not merge, deploy, promote, or delete existing GitHub Actions workflows until replacement checks have passed.

## 1. Decision

Adopt Cloudflare as the primary execution and delivery platform. Do not introduce CircleCI.

Cloudflare services are assigned as follows:

- **Workers Builds:** Git-connected Worker builds, branch previews, frontend compilation, and deployment/version upload.
- **Cloudflare Containers:** Optional general-purpose Linux CI execution for Rust, Python, Node.js, PostgreSQL integration tests, packaging, and scheduled CLI jobs. Containers require Workers Paid and MUST NOT be used for the user's current Free-tier account.
- **Cloudflare Browser Run:** Remote Chromium sessions for Playwright-based browser acceptance. The existing six-viewport acceptance must be adapted to remote CDP/Playwright; do not assume local Chromium is available in Workers Builds.
- **Cloudflare R2:** Test reports, screenshots, build artifacts, and encrypted database backup objects.
- **Workers, Durable Objects, Queues and Cron Triggers:** Webhook intake, lightweight orchestration, status reporting and scheduled coordination. Keep orchestration within Free-plan limits; do not assume a Worker can act as an unrestricted long-running VM.
- **GitHub:** Repository, branches, pull requests, review, and commit/check status display only. GitHub Actions must not remain an execution dependency after cutover.

## 2. Important platform constraints

Cloudflare Free-tier constraints change the implementation choice. Workers Builds is the available managed Linux execution option for Worker builds, but it is not by itself a replacement for every runner:

- Free Workers Builds allowance: 3,000 build minutes/month, one concurrent build, 20-minute build timeout, Ubuntu 24.04 x86_64, 2 vCPU, 8 GB RAM and 20 GB disk.
- Workers Builds preinstalls Node.js, Python, Go and common Linux build tools. Rust can be installed with rustup as part of a build, but toolchain setup and compilation time must be measured.
- Cloudflare Containers are unavailable on the user's current Free plan (Workers Paid required). Do not deploy the Container runner, Docker-in-Docker or QOS-020 PostgreSQL service there. Revisit this lane only after the account plan changes.
- Browser Run is available on Free and Paid. Free includes 10 browser minutes/day and 3 concurrent browsers; Paid includes 10 browser hours/month and an average of 10 concurrent browsers before overage. Close sessions explicitly.
- Containers are Linux VMs, not native Windows or macOS hosts. Windows PowerShell syntax can potentially be checked with PowerShell Core on Linux; Windows binaries can potentially be cross-compiled. Those approaches require validation before replacing native checks.
- A real macOS terminal integration or real Windows MetaTrader 5 terminal acceptance cannot be represented as a native OS test inside a Linux Container. Keep those as explicit hardware/terminal acceptance gates until a Cloudflare-hosted supported execution target exists. Do not mark them passed based on emulation or portable unit tests.

## 3. Existing workflow inventory and migration mapping

| Existing workflow/job | Current responsibility | Cloudflare target | Cutover condition |
|---|---|---|---|
| `.github/workflows/ci.yml` — Rust | fmt, check, workspace tests, Clippy, QOS-020 isolated PostgreSQL | Containers CI runner with pinned Rust 1.99.1 and Docker-in-Docker PostgreSQL | Same commands pass; QOS-020 cleanup and isolation checks remain fail-closed |
| `ci.yml` — MT5 registry contracts | Python unittest | Containers CI runner, Python 3.12 | Same test discovery passes |
| `ci.yml` — MT5 Python adapter | Python unittest | Containers CI runner, Python 3.12 | Same test discovery passes |
| `ci.yml` — TraderOS migration | Python unittest | Containers CI runner, Python 3.12 | Same test discovery passes |
| `ci.yml` — workspace release preflight | Shell invariant tests | Containers CI runner | Same positive, negative and missing-secret tests pass |
| `ci.yml` — frontend | lint, typecheck, Next.js build | Workers Builds / Containers CI runner | Same lint/typecheck/build commands pass |
| `ci.yml` — macOS preflight | macOS portable MT5 adapter preflight | Split portable tests to Linux Containers; preserve real macOS-only evidence as a manual hardware gate | Portable checks pass on Linux; native-only requirements remain explicitly NOT RUN |
| `ci.yml` — Windows PowerShell parse | Parse deployment/evidence scripts | PowerShell Core in Linux Container, if scripts are cross-platform | Parser tests pass against all current scripts |
| `ci.yml` — Windows DEMO release bundle | Build Windows bridge binary and package deployment zip | Linux cross-compilation plus packaging in Container | Windows target builds and bundle validation pass; otherwise retain a manual Windows release gate |
| `.github/workflows/cloudflare-frontend.yml` | Next.js/OpenNext build and local Worker smoke | Workers Builds connected to a dedicated staging Worker; shared build script | Staging Worker preview returns expected responses |
| `.github/workflows/cloudflare-workers-deploy.yml` | Production Worker deployment with release gates | Cloudflare Workers Builds version upload and explicit Cloudflare-side promotion/release approval | Staging accepted and release evidence approved; no automatic production promotion |
| `.github/workflows/production-acceptance.yml` | API readiness, auth/CORS, six viewports, Market Data and drawing interactions | Containers orchestrate test; Browser Run supplies remote browser; R2 stores evidence | All existing assertions are ported and pass against the staging preview |
| `.github/workflows/neon-r2-backup.yml` | Scheduled pg_dump, age encryption, R2 upload and remote verification | Cron Trigger + Durable Object Container job; R2 destination | Restore-list verification, encryption/decryption verification, remote object verification and retention controls pass |
| `.github/workflows/traderos-migration-tests.yml` | TraderOS migration unit tests | Fold into the unified Containers CI suite | Tests run in the unified pipeline before the duplicate workflow is retired |

## 4. Target topology

1. GitHub emits signed repository webhooks for pushes and pull requests.
2. A Cloudflare CI Orchestrator Worker validates the webhook signature and normalizes the repository, commit SHA, branch, event and requested test lane.
3. A Durable Object coordinates idempotency, concurrency, retries and job state.
4. A Cloudflare Container executes the pinned Linux toolchain and test commands. QOS-020 may start its disposable PostgreSQL service inside this isolated Docker-in-Docker environment.
5. The runner writes structured logs, JUnit/JSON summaries, screenshots and package artifacts to R2.
6. The orchestrator publishes commit status/check results to GitHub using a narrowly scoped GitHub App installation token. No GitHub Actions runner is involved.
7. Frontend staging Worker builds and previews are produced by Workers Builds. Browser acceptance is run against the actual Cloudflare staging preview, not a local-only localhost URL.
8. Production is not promoted by a feature-branch build. Release promotion requires explicit approval and accepted staging evidence.

## 5. Required runner lanes

### Linux general CI

Pin and run:

- Rust 1.99.1 with rustfmt and Clippy.
- Python 3.12 for QOS-020 guards, MT5 registry, adapter, TraderOS migration and workspace preflight.
- Node.js 22 for frontend lint, typecheck and Cloudflare build.
- PostgreSQL 16 using the exact image digest already pinned by QOS-020 only in a supported Container/VM runner; this is not executable on the current Free plan.
- Docker Compose with the current QOS-020 identity, loopback binding, role privilege and cleanup checks preserved only in that supported runner.

Do not point SQLx tests at production, staging, or a shared developer database.

### Browser acceptance

- Keep the current six viewport definitions and all existing UI/API assertions.
- Replace local `chromium.launch()` with Playwright connected to a Cloudflare Browser Run CDP session.
- Test the deployed staging preview URL.
- Use separate browser contexts for each viewport and close the browser session in a `finally` block.
- Preserve screenshot names and upload them to R2.
- Do not run authenticated production tests by default. Live production authentication remains opt-in and separately approved.

### Windows and macOS boundaries

- First attempt to run PowerShell Core parsing and portable Python contracts in the Linux Container.
- Cross-compile the Windows bridge target and run package integrity checks in Linux.
- Preserve the current read-only and no-order-execution safety boundaries.
- Native MetaTrader terminal operation, real Windows service behavior and real macOS terminal/provider acceptance remain separate terminal/hardware gates. A Linux build cannot certify these behaviours.

### Database backup

- Use a scheduled Cloudflare Container job for the existing encrypted PostgreSQL backup process.
- Preserve the pinned PostgreSQL client major version, age encryption, R2 object key structure, 8 GB safety ceiling, remote size verification and checksum upload.
- Never write plaintext dumps, private keys, or database URLs to logs or R2.
- Test decryption and `pg_restore --list` before any remote upload.
- Add a restore drill before treating the new backup path as production-ready.

## 6. Staging-only rollout sequence

### Phase 0 — Baseline and Free-tier prerequisites

- Record the current workflow inventory and required check names.
- Confirm the account is Free. Use Workers Builds for supported jobs only. Do not design around Containers unless the account moves to Workers Paid.
- Create a dedicated staging Worker and R2 evidence prefix. Do not create a Container runner on Free.
- Create a GitHub App with only repository metadata/read and commit status/check write permissions.
- Store webhook secret, GitHub App credentials, Browser Run token (if using REST/CDP), R2 credentials and database credentials as Cloudflare secrets.
- Do not copy production secrets into preview builds.

### Phase 1 — Free-tier managed build lanes

- Connect Workers Builds to a dedicated staging Worker and configure supported Node/Python/Rust commands within its build limits.
- Separate independent workflows into build projects/lane definitions only where Workers Builds supports the required Git event and preview semantics.
- Keep QOS-020 Docker/PostgreSQL integration tests outside Workers Builds on Free; do not silently skip them or report them as passed.
- Publish or verify commit/deployment status visibility for each supported build.
- Compare results against the existing workflows on the same commit.

### Phase 2 — Browser acceptance

- Refactor the acceptance script to support remote Browser Run CDP while retaining the existing assertions.
- Connect it to the staging Worker preview.
- Verify all six viewport screenshots and Market Data/drawing interaction checks.
- Upload evidence to R2 and publish the evidence index.

### Phase 3 — Windows/macOS portable checks

- Run PowerShell Core syntax checks on Linux.
- Run portable adapter and migration tests on Linux.
- Validate Windows cross-compilation and deterministic packaging.
- Explicitly document native terminal checks that still require real OS/hardware.

### Phase 4 — Backup migration

- Implement the Cron Trigger and Container execution path.
- Run a non-production backup against a disposable database.
- Verify encryption, decryption, restore-list, checksum, R2 upload and remote size.
- Complete a restore drill before switching the scheduled production backup.

### Phase 5 — Staging cutover

- Connect Workers Builds to a dedicated staging Worker, not the production Worker.
- Configure branch previews/version uploads so feature branches cannot promote production.
- Run all Cloudflare lanes on the same commit as the existing workflows.
- Require equivalent or stronger results for every portable test.
- Keep native terminal acceptance gates visible and unresolved where no native target exists.

### Phase 6 — Retire GitHub Actions

Only after Phases 1–5 pass and the replacement commit statuses are visible and required:

- Disable the old GitHub Actions triggers/workflows.
- Remove obsolete workflow files in a separate reviewed change.
- Update branch protection/rulesets to require Cloudflare-published statuses.
- Keep GitHub Actions disabled rather than deleting the history until the rollback window expires.
- Do not merge or promote production as part of this migration.

## 7. Acceptance criteria

The migration is complete only when:

- Every current portable CI test runs on Cloudflare and publishes a commit status.
- Rust, Python and frontend commands are unchanged in intent and pass.
- QOS-020 database isolation and cleanup guarantees are preserved.
- Browser acceptance covers the same six viewports and all existing assertions.
- Screenshots and test reports are stored in R2 without exposing secrets.
- Backup encryption, verification and restore drill pass.
- Windows packaging is validated or clearly remains a manual release gate.
- Native macOS/Windows terminal tests are not falsely represented as passing.
- A feature-branch build cannot deploy or promote the production Worker.
- Production deployment remains explicitly approved.
- Only after these conditions are met are GitHub Actions workflows retired.

## 8. Cloudflare dashboard configuration (Free-tier path)

Workers Builds settings are configured in the Cloudflare dashboard/API, not solely by committing a YAML workflow.

For the dedicated staging Worker:

- Repository: `apostleoffinance/event-driven-trading-rs`
- Root directory: `frontend` for the frontend Worker build.
- Build command: `npm ci && npm run typecheck && npm run cloudflare:build`
- Preview command: `npx opennextjs-cloudflare preview` only where Cloudflare's preview lifecycle supports the project; do not use it as a production deployment command.
- Production deploy command for staging Worker: `npx wrangler deploy` only on the dedicated staging branch/environment.
- Production Worker must be a separate Worker integration with explicit release controls; do not connect feature branches to the production Worker with a full deploy command.

The Free-tier path uses Workers Builds for commands that fit its managed build environment. A bespoke Orchestrator Worker may coordinate webhooks/status updates, but cannot replace a long-lived Linux Container. PostgreSQL Docker integration, Windows/macOS native workloads and a full scheduled backup runtime remain blocked until an execution environment with the required capabilities is available.

## 9. Official Cloudflare references

- Workers Builds: https://developers.cloudflare.com/workers/ci-cd/builds/
- Workers Builds limits and pricing: https://developers.cloudflare.com/workers/ci-cd/builds/limits-and-pricing/
- Workers Builds build image: https://developers.cloudflare.com/workers/ci-cd/builds/build-image/
- Browser Run: https://developers.cloudflare.com/browser-run/
- Browser Run Playwright/CDP: https://developers.cloudflare.com/browser-run/cdp/playwright/
- Containers: https://developers.cloudflare.com/containers/
- Docker-in-Docker in Containers: https://developers.cloudflare.com/containers/faq/
- Cron Container: https://developers.cloudflare.com/containers/examples/cron/


## 10. Explicit Free-plan decision log

The user confirmed the Cloudflare account is currently Free.

Therefore:
- No Cloudflare Container runner should be deployed or represented as available.
- The current Docker-in-Docker runner image is documentation-only/future Paid-plan material.
- Workers Builds can run the frontend build and compatible CLI checks, but the 20-minute timeout and managed build-image capabilities must be respected.
- QOS-020 Docker Compose/PostgreSQL integration tests are not considered migrated or passed on Free.
- Native Windows and macOS checks are not considered migrated or passed.
- Encrypted Neon backup execution cannot be migrated merely by scheduling a Worker; preserve the current backup until a capable secure execution path is validated.
- GitHub Actions workflows remain enabled as a safety fallback, even if current account billing prevents their runners from starting. Do not delete workflows or declare cutover complete.
- Before disabling any existing workflow, provide an explicit job-by-job status mapping and evidence for a successful replacement on the same commit.

# Free-tier rollout note (2026-12-07)

The account owner confirmed the Cloudflare account is on the Free plan.

This means:
- Do not deploy the Container runner or Docker-in-Docker/QOS-020 PostgreSQL integration on this plan. Cloudflare Containers require Workers Paid.
- Use Workers Builds for supported frontend and CLI builds only, keeping within the 20-minute build timeout and managed build image constraints.
- Browser Run can run a small number of acceptance checks within its Free daily allowance; the six-viewport/drawing suite must be budgeted and measured, not assumed to fit.
- Do not mark QOS-020 PostgreSQL integration, native Windows/macOS MT5 checks, or encrypted database backup migration as complete on Free without a validated execution target.
- Keep all existing GitHub Actions files and checks intact until Cloudflare replacements are proven on the same commits. The current GitHub billing/runner-allocation outage does not justify deleting tests or making required checks optional.
- R2 can store evidence, but it does not itself execute build/test processes.



## 11. Implemented Free-tier frontend validation lane (2026-12-07)

The first executable Free-tier replacement is now prepared in the repository:

- `frontend/wrangler.ci.jsonc` defines a dedicated Worker named `edgenest-ci-validation`; it is isolated from `edgenest-frontend`.
- `frontend/package.json` exposes `cloudflare:ci`, which runs a clean npm install, lint, TypeScript typecheck, OpenNext Cloudflare build, then invokes `scripts/cloudflare-ci/run-free-tier-portable.sh`.
- `scripts/cloudflare-ci/configure-workers-builds.sh` provisions the Workers Builds Git integration idempotently using the Cloudflare Builds API.
- `frontend/DEPLOY_CLOUDFLARE.md` documents the one-time Cloudflare authorization and setup steps.

The intended GitHub feedback path is Cloudflare Workers Builds' native GitHub integration. Cloudflare publishes a check run for each Worker build and a PR comment/preview URL where applicable; a custom webhook/status Worker is not needed for this first lane.

### Required one-time account actions

This repository connection cannot be completed from source control alone. The Cloudflare account owner must:
1. Authorize the Cloudflare Workers & Pages GitHub App for this repository.
2. Deploy the isolated validation Worker once with Wrangler.
3. Create a Worker Builds token for that Worker.
4. Supply a user-owned Cloudflare API token with Workers Builds Configuration:Edit and Workers Scripts:Read, plus the account ID and build-token UUID, to the setup script.

The Builds configuration API explicitly requires a user-owned token; an account-owned token is rejected. Never commit these values.

### Validation boundary

Until the one-time Cloudflare account setup has been run and a build is observed:
- The lane is implemented in source but is **not yet provisioned or executed**.
- Do not report a Cloudflare check as passed.
- The lane covers frontend lint, typecheck, OpenNext build, QOS-020 guard negative tests, MT5 registry/Python adapter contracts, TraderOS migration unit tests, and workspace release preflight.
- Rust workspace format/check/test/Clippy and QOS-020 isolated PostgreSQL integration, native Windows/macOS MT5, Browser Run acceptance, and backup/restore validation remain outstanding and must not be represented as passed.
- The validation Worker is not a production or staging application deployment and receives no production secrets.
