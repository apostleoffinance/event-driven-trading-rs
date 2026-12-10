#!/usr/bin/env bash
set -Eeuo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ -z "${STAGING_FRONTEND_URL:-}" ]]; then
  echo "ERROR: Set STAGING_FRONTEND_URL to the isolated Cloudflare staging Worker URL." >&2
  exit 2
fi

case "$STAGING_FRONTEND_URL" in
  https://edgenest-ci-validation.edgenest.workers.dev|https://*edgenest-ci-validation.edgenest.workers.dev) ;;
  *)
    echo "ERROR: Refusing an unrecognized frontend host: $STAGING_FRONTEND_URL" >&2
    echo "Expected the isolated edgenest-ci-validation Worker or one of its Workers preview URLs." >&2
    exit 2
    ;;
esac

if [[ ! -f scripts/staging-bff-acceptance.mjs ]]; then
  echo "ERROR: Missing scripts/staging-bff-acceptance.mjs." >&2
  exit 2
fi

if ! node -e "require(\"./frontend/node_modules/playwright\")" >/dev/null 2>&1; then
  cat >&2 <<'EOF'
ERROR: Playwright is not installed in frontend/node_modules.
From the repository root, install the existing acceptance-test dependency with:
  npm install --prefix frontend --no-save --package-lock=false playwright@1.65.1
Then rerun this script.
EOF
  exit 2
fi

export VERIFY_PRODUCTION_API=false
export VERIFY_LIVE_BROWSER_RUNTIME=true
export FRONTEND_URL="$STAGING_FRONTEND_URL"
export AUTH_FRONTEND_URL="$STAGING_FRONTEND_URL"
export API_URL="https://edgenest-api-staging.onrender.com"
export ACCEPTANCE_ARTIFACT_DIR="${ACCEPTANCE_ARTIFACT_DIR:-artifacts/staging-acceptance}"

echo "== Staging BFF/API acceptance =="
node scripts/staging-bff-acceptance.mjs

echo
echo "== Staging browser/UI acceptance (six viewports) =="
node scripts/production-acceptance.mjs

echo
echo "STAGING RELEASE ACCEPTANCE: PASS"
echo "Evidence directory: $ACCEPTANCE_ARTIFACT_DIR"
