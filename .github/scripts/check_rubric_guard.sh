#!/usr/bin/env bash
# Anti-cheating CI guard for Izumi Quality Engine.
#
# Blocks pull requests that modify protected rubric or golden files
# (`crates/izumi-gate/rubrics/`, `tests/golden_lessons/`) alongside feature or
# production code, unless the PR explicitly carries the `rubric-approved` label.
# Dedicated rubric/docs-only PRs pass without needing the label.

set -euo pipefail

BASE="${BASE:-main}"
EVENT_PATH="${GITHUB_EVENT_PATH:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --base)
      BASE="${2:-main}"
      shift 2
      ;;
    --event-path)
      EVENT_PATH="${2:-}"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

is_protected() {
  local p="${1#./}"
  [[ "$p" == crates/izumi-gate/rubrics/* || "$p" == tests/golden_lessons/* ]]
}

is_allowed_companion() {
  local p="${1#./}"
  [[ "$p" == "README.md" || "$p" == "AGENTS.md" || "$p" == "CLAUDE.md" || "$p" == docs/* ]]
}

has_approval_label() {
  local path="$1"
  [[ -n "$path" && -f "$path" ]] || return 1
  if command -v jq >/dev/null 2>&1; then
    jq -e '(.pull_request.labels // []) | map(.name // "" | ascii_downcase) | index("rubric-approved") != null' "$path" >/dev/null 2>&1
  else
    grep -qi '"name"[[:space:]]*:[[:space:]]*"rubric-approved"' "$path"
  fi
}

if [[ -n "${RUBRIC_GUARD_FILES:-}" ]]; then
  CHANGED="$RUBRIC_GUARD_FILES"
else
  CHANGED="$(git diff --name-only "origin/${BASE}...HEAD")"
fi

protected=()
mixed_code=()

while IFS= read -r raw; do
  f="${raw//$'\r'/}"
  f="${f#./}"
  [[ -z "$f" ]] && continue
  if is_protected "$f"; then
    protected+=("$f")
  elif ! is_allowed_companion "$f"; then
    mixed_code+=("$f")
  fi
done <<< "$CHANGED"

if [[ ${#protected[@]} -eq 0 ]]; then
  echo "rubric-guard: no protected rubric/golden files modified."
  exit 0
fi

if has_approval_label "$EVENT_PATH"; then
  echo "rubric-guard: protected files modified with 'rubric-approved' label (${#protected[@]} file(s))."
  exit 0
fi

if [[ ${#mixed_code[@]} -eq 0 ]]; then
  echo "rubric-guard: dedicated rubric/golden PR (${#protected[@]} protected file(s))."
  exit 0
fi

p_sample="$(IFS=', '; echo "${protected[*]:0:5}")"
m_sample="$(IFS=', '; echo "${mixed_code[*]:0:5}")"
{
  echo "::error::rubric-guard BLOCKED: PR modifies protected rubric/golden files alongside production/feature code without the 'rubric-approved' label."
  echo "  Protected files (${#protected[@]}): ${p_sample}"
  echo "  Feature/code files (${#mixed_code[@]}): ${m_sample}"
  echo "Split rubric updates into a dedicated PR or ask the maintainer to add the 'rubric-approved' label."
} >&2
exit 1
