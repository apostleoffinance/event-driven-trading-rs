#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT/frontend"

for tool in node npm; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "Required Cloudflare frontend CI tool is missing: $tool" >&2
    exit 2
  }
done

node --version
npm --version
npm ci
npm run lint
npm run typecheck
npm run cloudflare:build

echo "CLOUDFLARE FRONTEND CI: PASS"
