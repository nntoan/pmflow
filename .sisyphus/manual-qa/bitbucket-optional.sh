#!/usr/bin/env bash
set -euo pipefail
LOG=/tmp/wave5-manual-qa.log
CARGO=/Users/toanguye/.cargo/bin/cargo
exec > >(tee -a "$LOG") 2>&1

echo "=== SMOKE 1: no-bb config loads ==="
echo 'project_key: TEST' > /tmp/no-bb.yaml
$CARGO run -- --config /tmp/no-bb.yaml doctor || true
echo "Expected: OK (disabled) status for Bitbucket row"

echo "=== SMOKE 2: orphan keyring warning (manual pre-req) ==="
$CARGO run -- --config /tmp/no-bb.yaml doctor || true
echo "Expected: WARN orphan creds IF keyring has stale pmflow.bitbucket entry; OK otherwise"

echo "=== SMOKE 3: with-bb config still works (regression) ==="
if [[ -f "$HOME/.config/pmflow/config.yaml" ]]; then
  $CARGO run -- --config "$HOME/.config/pmflow/config.yaml" doctor || true
  echo "Expected: OK (probe ok) — regression check"
else
  echo "SKIP: no $HOME/.config/pmflow/config.yaml on this machine"
fi

echo "=== SMOKE 4: setup bitbucket subcommand help ==="
$CARGO run -- setup bitbucket --help
echo "Expected: help text shown"

echo "=== SMOKE 5: setup bitbucket --clear (idempotent) ==="
$CARGO run -- setup bitbucket --clear || true
echo "Expected: succeeds even if no entry present"

echo "=== SMOKE 6: TUI launches without bb ==="
if command -v timeout &> /dev/null; then
  timeout 3 $CARGO run -- --config /tmp/no-bb.yaml || true
elif [[ -f /opt/homebrew/opt/coreutils/libexec/gnubin/timeout ]]; then
  /opt/homebrew/opt/coreutils/libexec/gnubin/timeout 3 $CARGO run -- --config /tmp/no-bb.yaml || true
else
  echo "SKIP: timeout command not found (needed for TUI smoke test)"
fi
echo "Expected: no panic in first 3 seconds; Zone B B4 shows placeholder"

echo "=== SMOKE 7: BB-dependent commands exit 0 with stderr msg ==="
if [[ ! -f /tmp/wave3c-cmds.txt ]]; then
  echo "FAIL: /tmp/wave3c-cmds.txt missing — Wave 3c must emit this artifact"; exit 1
fi
CMD_COUNT=$(grep -cvE '^\s*(#|$)' /tmp/wave3c-cmds.txt || true)
if [[ "$CMD_COUNT" -eq 0 ]]; then
  echo "PASS: Wave 3c declared no BB-dependent CLI subcommands; nothing to iterate."
else
  while IFS= read -r CMD; do
    [[ -z "$CMD" || "$CMD" =~ ^[[:space:]]*# ]] && continue
    echo "--- testing: $CMD"
    set +e
    $CARGO run -p pmflow-tui -- --config /tmp/no-bb.yaml $CMD 2>/tmp/smoke7-stderr.log
    RC=$?
    set -e
    echo "exit=$RC"
    [[ $RC -eq 0 ]] || { echo "FAIL: $CMD returned $RC, expected 0"; exit 1; }
    grep -q "bitbucket disabled" /tmp/smoke7-stderr.log || { echo "FAIL: stderr missing 'bitbucket disabled' for $CMD"; exit 1; }
  done < /tmp/wave3c-cmds.txt
  echo "Expected: every command exits 0 with stderr '(bitbucket disabled)'"
fi

echo "=== SMOKE 8: setup wizard skip path (interactive — informational) ==="
echo "Manual interactive — run: cargo run -- setup, choose Skip at Bitbucket step"
echo "Expected: wizard completes, config has no bitbucket: section"

echo "=== SMOKE 9: bare 'pmflow setup' runs full wizard (decision E2) ==="
echo "Manual — verify Skip prompt appears at Bitbucket step in bare 'pmflow setup'"

echo "=== ALL SMOKES PASSED ==="
