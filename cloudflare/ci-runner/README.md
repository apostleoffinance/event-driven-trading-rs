# EdgeNest Cloudflare CI Container

This directory contains the Linux runner image used by the Cloudflare CI orchestration service.

## Lanes

- `linux-core`: QOS-020 isolated PostgreSQL, Rust workspace validation, Python contracts, TraderOS migration tests and workspace release preflight.
- `frontend`: Node.js 22, npm install, lint, typecheck and OpenNext Cloudflare build.

## Runtime requirements

- Cloudflare Containers on Workers Paid.
- Durable Object scheduling policy for the Container.
- Docker-in-Docker support for QOS-020's existing isolated PostgreSQL Compose fixture.
- The repository's current QOS-020 guard and pinned PostgreSQL image digest must remain unchanged.
- A Worker-side orchestrator must validate GitHub webhooks, enforce repository/ref allowlists, start this image, and publish commit status only after the container exits.

## Security

- The entrypoint accepts only the approved repository and a full commit SHA.
- It checks out the exact requested SHA in detached mode.
- No production deployment credentials are required by either test lane.
- Do not pass secrets in command-line arguments or print them in logs.
- The orchestrator must use a GitHub App installation token scoped to this repository for commit status/check updates.
- The orchestrator must verify GitHub webhook HMAC signatures and make each repository/SHA/lane run idempotent.

## Important

This is the runner image and executable lane layer, not a deployed CI service by itself. Do not disable GitHub Actions until the Cloudflare Worker orchestrator, Container deployment, GitHub status reporting and all staging acceptance gates are implemented and verified.
