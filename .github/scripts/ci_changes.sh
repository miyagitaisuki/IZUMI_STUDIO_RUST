#!/usr/bin/env bash
# Phân loại thay đổi của một PR để quyết định job CI nào chạy (xem .github/workflows/*.yml).
#
#   bash .github/scripts/ci_changes.sh <event_name> <base_ref>

set -euo pipefail

EVENT="${1:-}"
BASE="${2:-main}"
OUT="${GITHUB_OUTPUT:-/dev/stdout}"

emit() { printf '%s=%s\n' "$1" "$2" >> "$OUT"; }

emit_all() {
  emit docs_only false
  emit spine "$1"
  emit rust "$1"
  emit tauri "$1"
  emit opencut_rust "$1"
  emit cargo_deny "$1"
  emit python "$1"
  emit js "$1"
  emit services "$1"
  emit sync_rules "$1"
}

if [ "$EVENT" != "pull_request" ]; then
  emit_all true
  exit 0
fi

DOCS_RE='(\.md$|^docs/|^\.gitignore$|^\.gitattributes$|^\.editorconfig$|^LICENSE$|^\.claude/)'
SPINE_RE='(^\.github/|(^|/)Cargo\.(toml|lock)$|(^|/)bun\.lock$|^schemas/|^tests/golden_lessons/|(^|/)izumi\.commands\.json$)'
RUST_RE='(^crates/|^apps/opencut/crates/|^apps/opencut/apps/cli/|^apps/opencut/apps/intro/src/types/generated/)'
TAURI_RE='(^apps/izumi-ui/|^crates/)'
OPENCUT_RUST_RE='(^apps/opencut/crates/|^apps/opencut/apps/cli/|^crates/izumi-pipeline/|^crates/izumi-media/)'
CARGO_DENY_RE='((^|/)Cargo\.(toml|lock)$|^deny\.toml$)'
PYTHON_RE='(\.py$|^ruff\.toml$|(^|/)pyproject\.toml$|^packages/izumi_blender/)'
JS_RE='(^apps/opencut/apps/intro/|^packages/line_cut/|(^|/)package\.json$|(^|/)bun\.lock$)'
SERVICES_RE='^services/'
SYNC_RE='(^|/)(CLAUDE|AGENTS)\.md$'

if [ -n "${CI_CHANGED_FILES:-}" ]; then
  FILES="$CI_CHANGED_FILES"
else
  if ! FILES="$(git diff --name-only "origin/$BASE...HEAD" 2>/dev/null)"; then
    echo "Không lấy được diff origin/$BASE...HEAD: chạy đầy đủ." >&2
    emit_all true
    exit 0
  fi
fi

if [ -z "$FILES" ]; then
  emit docs_only true
  emit spine false
  emit rust false
  emit tauri false
  emit opencut_rust false
  emit cargo_deny false
  emit python false
  emit js false
  emit services false
  emit sync_rules false
  exit 0
fi

docs_only=true
spine=false
rust=false
tauri=false
opencut_rust=false
cargo_deny=false
python=false
js=false
services=false
sync_rules=false

while IFS= read -r f; do
  f="${f//$'\r'/}"
  [ -z "$f" ] && continue
  if ! [[ "$f" =~ $DOCS_RE ]]; then docs_only=false; fi
  if [[ "$f" =~ $SPINE_RE ]]; then spine=true; fi
  if [[ "$f" =~ $RUST_RE ]]; then rust=true; fi
  if [[ "$f" =~ $TAURI_RE ]]; then tauri=true; fi
  if [[ "$f" =~ $OPENCUT_RUST_RE ]]; then opencut_rust=true; fi
  if [[ "$f" =~ $CARGO_DENY_RE ]]; then cargo_deny=true; fi
  if [[ "$f" =~ $PYTHON_RE ]]; then python=true; fi
  if [[ "$f" =~ $JS_RE ]]; then js=true; fi
  if [[ "$f" =~ $SERVICES_RE ]]; then services=true; fi
  if [[ "$f" =~ $SYNC_RE ]]; then sync_rules=true; fi
done <<< "$FILES"

if [ "$spine" = true ]; then
  rust=true
  tauri=true
  opencut_rust=true
  cargo_deny=true
  python=true
  js=true
  services=true
  sync_rules=true
fi

emit docs_only "$docs_only"
emit spine "$spine"
emit rust "$rust"
emit tauri "$tauri"
emit opencut_rust "$opencut_rust"
emit cargo_deny "$cargo_deny"
emit python "$python"
emit js "$js"
emit services "$services"
emit sync_rules "$sync_rules"
