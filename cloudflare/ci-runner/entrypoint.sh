#!/usr/bin/env bash
set -Eeuo pipefail

: "${EDGENEST_GIT_REPOSITORY:?EDGENEST_GIT_REPOSITORY is required}"
: "${EDGENEST_GIT_SHA:?EDGENEST_GIT_SHA is required}"
: "${EDGENEST_CI_LANE:?EDGENEST_CI_LANE is required}"

case "$EDGENEST_GIT_REPOSITORY" in
  apostleoffinance/event-driven-trading-rs) ;;
  *)
    echo "Refusing unapproved repository: $EDGENEST_GIT_REPOSITORY" >&2
    exit 2
    ;;
esac

if [[ ! "$EDGENEST_GIT_SHA" =~ ^[0-9a-f]{40}$ ]]; then
  echo "EDGENEST_GIT_SHA must be a full 40-character commit SHA." >&2
  exit 2
fi

mkdir -p /workspace
if [[ -d /workspace/.git ]]; then
  git -C /workspace fetch --no-tags origin "$EDGENEST_GIT_SHA"
else
  git clone --no-checkout --filter=blob:none \
    "https://github.com/$EDGENEST_GIT_REPOSITORY.git" /workspace
  git -C /workspace fetch --no-tags origin "$EDGENEST_GIT_SHA"
fi

git -C /workspace checkout --detach FETCH_HEAD
actual_sha="$(git -C /workspace rev-parse HEAD)"
if [[ "$actual_sha" != "$EDGENEST_GIT_SHA" ]]; then
  echo "Checked-out commit does not match requested SHA." >&2
  exit 2
fi

cd /workspace
case "$EDGENEST_CI_LANE" in
  linux-core)
    exec bash scripts/cloudflare-ci/run-linux-core.sh
    ;;
  frontend)
    exec bash scripts/cloudflare-ci/run-frontend.sh
    ;;
  *)
    echo "Unsupported CI lane: $EDGENEST_CI_LANE" >&2
    exit 2
    ;;
esac
