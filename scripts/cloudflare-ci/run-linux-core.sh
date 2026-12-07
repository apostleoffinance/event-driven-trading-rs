#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

for tool in python cargo rustfmt clippy-driver docker; do
  command -v "$tool" >/dev/null 2>&1 || {
    echo "Required Cloudflare CI tool is missing: $tool" >&2
    exit 2
  }
done

echo "== QOS-020 guard negative tests =="
python scripts/qos020/test_guard.py

echo "== Provision isolated QOS-020 PostgreSQL =="
OUTPUT_FILE="$(mktemp)"
export GITHUB_OUTPUT="$OUTPUT_FILE"
MANIFEST=""
SECRETS_DIR=""
RUN_ID=""
cleanup() {
  status=$?
  if [[ -n "$MANIFEST" && -f "$MANIFEST" ]]; then
    python - "$MANIFEST" <<'PY' || true
import json, sys
from pathlib import Path
m = json.loads(Path(sys.argv[1]).read_text())
print(m["project"])
print(m["compose_file"])
PY
    readarray -t identity < <(python - "$MANIFEST" <<'PY'
import json, sys
from pathlib import Path
m = json.loads(Path(sys.argv[1]).read_text())
print(m["project"])
print(m["compose_file"])
PY
)
    if [[ "${#identity[@]}" -eq 2 ]]; then
      docker compose --project-name "${identity[0]}" --file "${identity[1]}" down --volumes --remove-orphans || true
    fi
    runtime_dir="$(dirname "$(dirname "$MANIFEST")")"
    rm -rf -- "$runtime_dir"
  fi
  rm -f "$OUTPUT_FILE"
  exit "$status"
}
trap cleanup EXIT

python scripts/qos020/provision.py
MANIFEST="$(sed -n 's/^manifest=//p' "$OUTPUT_FILE" | tail -n 1)"
SECRETS_DIR="$(sed -n 's/^secrets_dir=//p' "$OUTPUT_FILE" | tail -n 1)"
RUN_ID="$(sed -n 's/^run_id=//p' "$OUTPUT_FILE" | tail -n 1)"
[[ -n "$MANIFEST" && -n "$SECRETS_DIR" && -n "$RUN_ID" ]] || {
  echo "QOS-020 provisioner did not return its complete manifest." >&2
  exit 2
}

echo "== Rust workspace validation under QOS-020 guard =="
python scripts/qos020/qos020_guard.py \
  --manifest "$MANIFEST" \
  --secrets-dir "$SECRETS_DIR" \
  --lane integration-test \
  --run-id "$RUN_ID" \
  -- bash -euc 'cargo fmt --all -- --check && cargo check --workspace && cargo test --workspace --jobs 1 -- --test-threads=1 && cargo clippy --workspace --all-targets -- -D warnings'

echo "== Verify SQLx test databases were cleaned up =="
python scripts/qos020/qos020_guard.py \
  --manifest "$MANIFEST" \
  --secrets-dir "$SECRETS_DIR" \
  --lane integration-test \
  --run-id "$RUN_ID" \
  --verify-sqlx-cleanup

echo "== MT5 registry contracts =="
python -m unittest discover -s scripts/mt5-registry -p 'test_*.py' -v

echo "== MT5 Python adapter contracts =="
python -m unittest discover -s adapters/mt5-python/tests -v

echo "== TraderOS migration tests =="
python -m pip install --disable-pip-version-check -r scripts/traderos-migration/requirements.txt
python -m unittest discover -s scripts/traderos-migration -p 'test_*.py' -v

echo "== Workspace release preflight =="
bash scripts/test_workspace_release_preflight.sh

echo "CLOUDFLARE LINUX CORE CI: PASS"
