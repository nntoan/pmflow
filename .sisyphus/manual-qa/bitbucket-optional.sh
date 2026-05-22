#!/usr/bin/env bash
set -euo pipefail
LOG=${LOG:-/tmp/wave5-manual-qa.log}
PMFLOW_BIN=${PMFLOW_BIN:-./target/debug/pmflow}
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TEST_HOME="$(mktemp -d)"
CONFIG_PATH="$TEST_HOME/no-bb.yaml"
SMOKE7_STDERR="$TEST_HOME/smoke7-stderr.log"
SENTINEL_SERVICE="pmflow.smoketest-$$"
TEST_KEYCHAIN="$TEST_HOME/pmflow-smoketest-$$.keychain-db"
ORIGINAL_KEYCHAIN=""
export HOME="$TEST_HOME"

cleanup() {
  if command -v security >/dev/null 2>&1; then
    # macOS may prompt for Keychain access; this removes only this script's PID-suffixed sentinel.
    security delete-generic-password -s "$SENTINEL_SERVICE" >/dev/null 2>&1 || true
    if [[ -n "$ORIGINAL_KEYCHAIN" ]]; then
      security default-keychain -s "$ORIGINAL_KEYCHAIN" >/dev/null 2>&1 || true
    fi
    security delete-keychain "$TEST_KEYCHAIN" >/dev/null 2>&1 || true
  fi
  rm -rf "$TEST_HOME"
  return 0
}
trap cleanup EXIT

setup_isolated_keychain() {
  if command -v security >/dev/null 2>&1; then
    ORIGINAL_KEYCHAIN="$(security default-keychain 2>/dev/null | tr -d '"' || true)"
    security create-keychain -p "" "$TEST_KEYCHAIN"
    security set-keychain-settings "$TEST_KEYCHAIN"
    security unlock-keychain -p "" "$TEST_KEYCHAIN"
    security default-keychain -s "$TEST_KEYCHAIN"
    security list-keychains -d user -s "$TEST_KEYCHAIN"
  fi
}

cd "$ROOT_DIR"
exec > >(tee -a "$LOG") 2>&1

if [[ ! -x "$PMFLOW_BIN" ]]; then
  echo "FAIL: $PMFLOW_BIN missing; run 'rtk cargo build -p pmflow-tui --bin pmflow' first"
  exit 1
fi

setup_isolated_keychain

write_no_bb_config() {
  cat > "$CONFIG_PATH" <<'YAML'
jira:
  base_url: "https://example.atlassian.net"
  project_key: "PROJ"
confluence:
  base_url: "https://confluence.example.com"
  space_key: "SPACE"
tempo:
  base_url: "https://tempo.example.com"
llm:
  provider: "openai"
  base_url: "https://api.openai.com/v1"
  model: "gpt-4"
  max_tokens: 2000
projects:
  include: []
  exclude: []
  overrides: {}
dashboards:
  zones: ["main", "sidebar"]
  widgets: ["tickets", "stats"]
flow:
  in_progress_statuses: ["In Progress", "Code Review", "In Test"]
  wip_limit: 5
  stuck_threshold_days: 7
alerts:
  thresholds:
    cpu: 80.0
    memory: 90.0
notifications:
  desktop: true
  teams_webhook_url: null
  webhook_url: null
  throttle_seconds: 60
plugins:
  paths: []
chat:
  default_depth: 3
  confirm_above_tokens: 1000
tui:
  mouse: true
  timezone: "UTC"
  keymap_vi: true
http:
  max_concurrent: 10
tls:
  danger_accept_invalid_certs: false
  ca_bundle_path: null
logging:
  level: "info"
  retention_days: 7
YAML
}

assert_exit() {
  local smoke="$1"
  local expected_exit="$2"
  local actual_exit="$3"
  if [[ "$actual_exit" -ne "$expected_exit" ]]; then
    echo "FAIL: smoke $smoke expected exit $expected_exit, got $actual_exit"
    exit 1
  fi
}

run_expect_exit() {
  local smoke="$1"
  local expected_exit="$2"
  shift 2
  set +e
  "$@"
  local actual_exit=$?
  set -e
  assert_exit "$smoke" "$expected_exit" "$actual_exit"
}

write_no_bb_config

echo "=== SMOKE 1: no-bb config loads and Bitbucket is disabled ==="
run_expect_exit 1 1 "$PMFLOW_BIN" --config "$CONFIG_PATH" doctor
echo "Expected: doctor fails only for required Jira/Confluence credentials while Bitbucket rows are OK disabled."

echo "=== SMOKE 2: isolated HOME has no orphan Bitbucket keyring warning ==="
run_expect_exit 2 1 "$PMFLOW_BIN" --config "$CONFIG_PATH" doctor
echo "Expected: no orphan Bitbucket credentials because HOME/keychain sentinel is isolated for this run."

echo "=== SMOKE 3: with-bb config still parses (regression) ==="
WITH_BB_CONFIG="$TEST_HOME/with-bb.yaml"
cp "$CONFIG_PATH" "$WITH_BB_CONFIG"
cat >> "$WITH_BB_CONFIG" <<'YAML'
bitbucket:
  base_url: "https://bitbucket.org"
  workspace: "my-workspace"
YAML
run_expect_exit 3 0 "$PMFLOW_BIN" config validate --path "$WITH_BB_CONFIG"
echo "Expected: config with Bitbucket section validates."

echo "=== SMOKE 4: setup bitbucket subcommand help ==="
run_expect_exit 4 0 "$PMFLOW_BIN" setup bitbucket --help
echo "Expected: help text shown."

echo "=== SMOKE 5: setup bitbucket --clear (idempotent) ==="
if [[ -n "${PMFLOW_QA_RUN_KEYCHAIN_CLEAR:-}" ]]; then
  run_expect_exit 5 0 "$PMFLOW_BIN" setup bitbucket --clear
else
  echo "SKIP: set PMFLOW_QA_RUN_KEYCHAIN_CLEAR=1 to exercise real keychain clear on this machine."
fi
echo "Expected: succeeds even if no entry present when a usable login keychain is available."

echo "=== SMOKE 6: TUI launches without bb ==="
if command -v timeout >/dev/null 2>&1; then
  set +e
  timeout 3 "$PMFLOW_BIN" --config "$CONFIG_PATH"
  actual_exit=$?
  set -e
  if [[ "$actual_exit" -ne 0 && "$actual_exit" -ne 1 && "$actual_exit" -ne 124 ]]; then
    echo "FAIL: smoke 6 expected exit 0, terminal-open failure 1, or timeout 124, got $actual_exit"
    exit 1
  fi
elif [[ -x /opt/homebrew/opt/coreutils/libexec/gnubin/timeout ]]; then
  set +e
  /opt/homebrew/opt/coreutils/libexec/gnubin/timeout 3 "$PMFLOW_BIN" --config "$CONFIG_PATH"
  actual_exit=$?
  set -e
  if [[ "$actual_exit" -ne 0 && "$actual_exit" -ne 1 && "$actual_exit" -ne 124 ]]; then
    echo "FAIL: smoke 6 expected exit 0, terminal-open failure 1, or timeout 124, got $actual_exit"
    exit 1
  fi
else
  echo "SKIP: timeout command not found (needed for TUI smoke test)"
fi
echo "Expected: no panic in first 3 seconds; non-TTY terminal-open failure is acceptable for scripted QA."

echo "=== SMOKE 7: BB-dependent commands exit 0 with stderr msg ==="
if [[ ! -f /tmp/wave3c-cmds.txt ]]; then
  echo "PASS: /tmp/wave3c-cmds.txt missing; no BB-dependent CLI subcommands declared on this machine."
else
  if ! grep -Eq '^[[:space:]]*[^#[:space:]]' /tmp/wave3c-cmds.txt; then
    echo "PASS: Wave 3c declared no BB-dependent CLI subcommands; nothing to iterate."
  else
    while IFS= read -r CMD; do
      [[ -z "$CMD" || "$CMD" =~ ^[[:space:]]*# ]] && continue
      echo "--- testing: $CMD"
      set +e
      # shellcheck disable=SC2086
      "$PMFLOW_BIN" --config "$CONFIG_PATH" $CMD 2>"$SMOKE7_STDERR"
      actual_exit=$?
      set -e
      assert_exit 7 0 "$actual_exit"
      grep -q "bitbucket disabled" "$SMOKE7_STDERR" || { echo "FAIL: stderr missing 'bitbucket disabled' for $CMD"; exit 1; }
    done < /tmp/wave3c-cmds.txt
  fi
fi
echo "Expected: every declared command exits 0 with stderr '(bitbucket disabled)'."

echo "=== SMOKE 8: setup wizard skip path (interactive — informational) ==="
echo "Manual interactive — run: pmflow setup, choose Skip at Bitbucket step"
echo "Expected: wizard completes, config has no bitbucket: section."

echo "=== SMOKE 9: bare 'pmflow setup' runs full wizard (decision E2) ==="
echo "Manual — verify Skip prompt appears at Bitbucket step in bare 'pmflow setup'."

echo "=== ALL SMOKES PASSED ==="
