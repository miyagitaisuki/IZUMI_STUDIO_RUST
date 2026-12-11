#!/usr/bin/env bash
# Read-only gate audit. No source edits, no commit/push.
set -u

REPO="/d/AI/izumi-studio-rust"
LOG="$REPO/workspace/logs/gate-audit-20261211-b"
mkdir -p "$LOG"
cd "$REPO" || exit 99

# Giữ nguyên PATH gốc của shell, chỉ chèn Git-for-Windows lên ĐẦU để tiến
# trình con native tìm đúng git.exe (không ghi đè trắng PATH như trước —
# ghi đè gây báo đỏ giả: spawn powershell/git thất bại trong test).
# Đặt lên đầu vì /ucrt64/bin/git (MSYS) đứng trước sẽ cho Access denied.
export PATH="/c/Program Files/Git/cmd:$PATH"

CARGO="/c/Users/miyag/.cargo/bin/cargo"
PYTHON="/c/Python315/python"

{
  echo "GATE AUDIT START: $(date -u +%FT%TZ)"
  echo "REPO: $REPO"
  echo "PWD: $(pwd)"
  echo "--- git rev-parse HEAD ---"
  git rev-parse HEAD
  echo "--- git log -1 ---"
  git log -1 --oneline
  echo "--- git status --short ---"
  git status --short
  echo "--- versions ---"
  cargo --version
  rustc --version
  python --version
  python -m ruff --version 2>&1 || true
  command -v timeout || true
  echo "--- env ---"
  echo "PYTHONPATH=${PYTHONPATH-<unset>}"
  echo "PYTHONHOME=${PYTHONHOME-<unset>}"
} > "$LOG/00-baseline.txt" 2>&1

SUMMARY="$LOG/summary.tsv"
printf 'gate\tcommand\texit\telapsed_ms\tstatus\n' > "$SUMMARY"
: > "$LOG/progress.log"

run_gate() {
  local name="$1"
  local timeout_s="$2"
  shift 2
  local logf="$LOG/${name}.log"
  local start end code elapsed status

  start=$(date +%s%3N)
  {
    echo "GATE: $name"
    echo "CMD: $*"
    echo "START_UTC: $(date -u +%FT%TZ)"
  } > "$logf"

  if [ "$timeout_s" -gt 0 ]; then
    timeout -k 30 "$timeout_s" env -u PYTHONPATH -u PYTHONHOME "$@" >> "$logf" 2>&1
  else
    env -u PYTHONPATH -u PYTHONHOME "$@" >> "$logf" 2>&1
  fi
  code=$?
  end=$(date +%s%3N)
  elapsed=$((end - start))

  if [ "$code" -eq 124 ] || [ "$code" -eq 137 ]; then
    status="TIMEOUT"
  elif [ "$code" -eq 0 ]; then
    status="PASS"
  else
    status="FAIL"
  fi

  {
    echo "END_UTC: $(date -u +%FT%TZ)"
    echo "EXIT: $code"
    echo "ELAPSED_MS: $elapsed"
    echo "STATUS: $status"
  } >> "$logf"

  printf '%s\t%s\t%d\t%d\t%s\n' "$name" "$*" "$code" "$elapsed" "$status" >> "$SUMMARY"
  echo "[$(date -u +%T)] $name -> $status (${elapsed} ms, exit $code)" >> "$LOG/progress.log"
}

run_gate 01-fmt 0 "$CARGO" fmt --all -- --check
run_gate 02-clippy 0 "$CARGO" clippy --workspace --all-targets -- -D warnings
run_gate 03-test 1500 "$CARGO" test --workspace
run_gate 04-doc 0 env RUSTDOCFLAGS="-D warnings" "$CARGO" doc --workspace --no-deps
run_gate 05-deny 0 "$CARGO" deny check
run_gate 06-ruff 0 "$PYTHON" -m ruff check .
run_gate 07-guardrails 0 powershell -NoProfile -ExecutionPolicy Bypass -File .github/scripts/check_rust_guardrails.ps1

{
  echo "GATE AUDIT END: $(date -u +%FT%TZ)"
  echo "--- summary.tsv ---"
  cat "$SUMMARY"
} >> "$LOG/summary.txt"

echo "AUDIT_DONE $(date -u +%FT%TZ)" > "$LOG/DONE"