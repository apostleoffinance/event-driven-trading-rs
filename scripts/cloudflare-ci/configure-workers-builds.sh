#!/usr/bin/env bash
set -Eeuo pipefail

# Idempotently connect the isolated validation Worker to Cloudflare Workers Builds.
# Prerequisites:
#   - Deploy frontend/wrangler.ci.jsonc once with Wrangler so the Worker has a tag.
#   - A USER-owned Cloudflare API token with Workers Builds Configuration:Edit
#     and Workers Scripts:Read on the target account.
#   - A build token UUID created for edgenest-ci-validation.
#   - The Cloudflare GitHub App installed with access to this repository.

: "${CF_API_TOKEN:?Set CF_API_TOKEN to a user-owned Cloudflare API token}"
: "${CF_ACCOUNT_ID:?Set CF_ACCOUNT_ID}"
: "${CF_BUILD_TOKEN_UUID:?Set CF_BUILD_TOKEN_UUID for edgenest-ci-validation}"

command -v curl >/dev/null
command -v jq >/dev/null

api() {
  local method="$1" path="$2" data="${3:-}"
  local args=(-sS -X "$method"
    -H "Authorization: Bearer ${CF_API_TOKEN}"
    -H "Content-Type: application/json")
  if [[ -n "$data" ]]; then args+=(--data "$data"); fi
  curl "${args[@]}" "https://api.cloudflare.com/client/v4/accounts/${CF_ACCOUNT_ID}${path}"
}

scripts="$(api GET "/workers/scripts")"
jq -e '.success == true' <<<"$scripts" >/dev/null || {
  jq -r '.errors[]?.message // "Unable to list Workers scripts"' <<<"$scripts" >&2
  exit 1
}
worker_tag="$(jq -r '.result[] | select(.id == "edgenest-ci-validation") | .tag' <<<"$scripts" | head -n1)"
if [[ -z "$worker_tag" || "$worker_tag" == "null" ]]; then
  echo "Worker edgenest-ci-validation not found. First run: cd frontend && npx wrangler deploy --config wrangler.ci.jsonc" >&2
  exit 1
fi

repo_meta="$(curl -fsS https://api.github.com/repos/apostleoffinance/event-driven-trading-rs)"
user_meta="$(curl -fsS https://api.github.com/users/apostleoffinance)"
repo_id="$(jq -r '.id' <<<"$repo_meta")"
user_id="$(jq -r '.id' <<<"$user_meta")"
[[ "$repo_id" != "null" && "$user_id" != "null" ]]

payload="$(jq -n \
  --arg tag "$worker_tag" \
  --arg account_id "$user_id" \
  --arg account_name "apostleoffinance" \
  --arg repo_id "$repo_id" \
  --arg repo_name "event-driven-trading-rs" \
  --arg build_token "$CF_BUILD_TOKEN_UUID" '
  {
    script_tag: $tag,
    git_repository: {
      provider_type: "github",
      provider_account_id: $account_id,
      provider_account_name: $account_name,
      repo_id: $repo_id,
      repo_name: $repo_name,
      branch: "main"
    },
    production_settings: {
      root_directory: "frontend",
      build_command: "npm run cloudflare:ci",
      deploy_command: "npx wrangler deploy --config wrangler.ci.jsonc",
      build_token_uuid: $build_token,
      path_includes: ["frontend/**", "scripts/**", "adapters/mt5-python/**"]
    },
    previews_enabled: true,
    previews_base_config: {
      root_directory: "frontend",
      build_command: "npm run cloudflare:ci",
      deploy_command: "npx wrangler preview --config wrangler.ci.jsonc",
      build_token_uuid: $build_token,
      path_includes: ["frontend/**", "scripts/**", "adapters/mt5-python/**"]
    }
  }')"

existing="$(api GET "/builds/workers/${worker_tag}")"
if jq -e '.success == true' <<<"$existing" >/dev/null; then
  patch_payload="$(jq "del(.script_tag)" <<<"$payload")"
  response="$(api PATCH "/builds/workers/${worker_tag}" "$patch_payload")"
  action="updated"
else
  response="$(api POST "/builds/workers" "$payload")"
  action="created"
fi

jq -e '.success == true' <<<"$response" >/dev/null || {
  jq -r '.errors[]?.message // "Workers Builds configuration failed"' <<<"$response" >&2
  exit 1
}
echo "Workers Builds configuration ${action} for edgenest-ci-validation."
echo "Production branch: main (deploys only the isolated validation Worker)."
echo "Pull requests: Cloudflare Worker Previews; no production EdgeNest Worker is deployed."
