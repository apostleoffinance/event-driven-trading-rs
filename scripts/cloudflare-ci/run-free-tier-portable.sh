#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

echo "== Public landing and workspace routing contracts =="
node scripts/cloudflare-ci/test-public-routing.mjs

echo "== QOS-020 guard negative tests (no database provisioned) =="
python scripts/qos020/test_guard.py

echo "== MT5 registry contracts =="
python -m unittest discover -s scripts/mt5-registry -p 'test_*.py' -v

echo "== MT5 Python adapter contracts =="
export PYTHONPATH="$ROOT:$ROOT/adapters/mt5-python${PYTHONPATH:+:$PYTHONPATH}"
python -m unittest discover -s adapters/mt5-python/tests -v

echo "== TraderOS migration tooling tests =="
python -m pip install --disable-pip-version-check -r scripts/traderos-migration/requirements.txt
python -m unittest discover -s scripts/traderos-migration -p 'test_*.py' -v

echo "== Workspace release preflight =="
bash scripts/test_workspace_release_preflight.sh

echo "CLOUDFLARE FREE-TIER PORTABLE CONTRACTS: PASS"
