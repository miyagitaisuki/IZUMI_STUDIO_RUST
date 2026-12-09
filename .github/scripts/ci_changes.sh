#!/usr/bin/env bash
# Phân loại thay đổi của một PR để quyết định job CI nào chạy (xem .github/workflows/*.yml).
#
#   bash .github/scripts/ci_changes.sh <event_name> <base_ref>
#
# Ghi output vào $GITHUB_OUTPUT (hoặc stdout khi chạy tay):
#   docs_only     true khi mọi file đổi đều là tài liệu/cấu hình không chạy code (xem DOCS_RE): bỏ qua job build nặng
#   spine         true khi chạm file xương sống (CI, Cargo, bun.lock, schema, golden, lệnh izumi): chạy đầy đủ mọi job
#   rust          true khi cần job Rust Windows (core-guardrails)
#   tauri         true khi cần job Tauri (tauri-ui-check)
#   opencut_rust  true khi cần job OpenCut Rust trên Linux (opencut-rust)
#   cargo_deny    true khi chạm Cargo.toml/Cargo.lock/deny.toml hoặc spine
#   python        true khi chạm mã Python, cấu hình ruff/pyproject, Drive pack, Blender hoặc assets
#   parity_golden true khi chạm mã/golden/schema cần kiểm parity Rust ↔ Python
#   vislib_golden true khi chạm vislib/layout_solver/enrichment hoặc golden 4.3c (ma trận 3 bản Python)
#   js            true khi chạm apps/opencut/apps/intro, packages/line_cut, package.json hoặc bun.lock
#   services      true khi cần job textts & IMEJI service tests (uv.lock)
#   sync_rules    true khi chạm CLAUDE.md hoặc AGENTS.md (cần kiểm đồng bộ luật agent)
#
# Push (không phải PR): mọi cờ đều true, trừ docs_only=false, nên luôn chạy đầy đủ như cũ.
# Không xác định được diff (ví dụ thiếu base): coi như đổi tất cả, chạy đầy đủ.
#
# Kiểm tay: CI_CHANGED_FILES="a.md
# b.py" bash .github/scripts/ci_changes.sh pull_request main

set -euo pipefail

EVENT="${1:-}"
BASE="${2:-main}"
OUT="${GITHUB_OUTPUT:-/dev/stdout}"

emit() { printf '%s=%s\n' "$1" "$2" >> "$OUT"; }

emit_all() {
  # $1 = giá trị cho mọi cờ phân vùng; docs_only luôn false khi chạy đầy đủ.
  emit docs_only false
  emit spine "$1"
  emit rust "$1"
  emit tauri "$1"
  emit opencut_rust "$1"
  emit cargo_deny "$1"
  emit python "$1"
  emit parity_golden "$1"
  emit vislib_golden "$1"
  emit js "$1"
  emit services "$1"
  emit sync_rules "$1"
}

if [ "$EVENT" != "pull_request" ]; then
  emit_all true
  exit 0
fi

# Tài liệu và cấu hình thuần, không ảnh hưởng code chạy.
DOCS_RE='(\.md$|^docs/|^\.gitignore$|^\.gitattributes$|^\.editorconfig$|^LICENSE$|^\.claude/)'
# File xương sống: luôn chạy đầy đủ mọi job.
SPINE_RE='(^\.github/|(^|/)Cargo\.(toml|lock)$|(^|/)bun\.lock$|^schemas/|^tests/golden_lessons/|(^|/)izumi\.commands\.json$)'
# Phạm vi của từng job nặng.
RUST_RE='(^crates/|^apps/opencut/crates/|^apps/opencut/apps/cli/|^apps/opencut/apps/intro/src/types/generated/|^tools/gen_.*(golden|parity|schema|export).*\.py$)'
TAURI_RE='(^apps/izumi-ui/|^crates/)'
OPENCUT_RUST_RE='(^apps/opencut/crates/|^apps/opencut/apps/cli/|^crates/izumi-pipeline/|^crates/izumi-media/)'
CARGO_DENY_RE='((^|/)Cargo\.(toml|lock)$|^deny\.toml$)'
PYTHON_RE='(\.py$|^ruff\.toml$|(^|/)pyproject\.toml$|^workspace/gemini-drive-pack/|^packages/izumi_blender/|^apps/opencut/assets/)'
PARITY_GOLDEN_RE='(^apps/opencut/(pipeline|scripts)/|^tools/|^schemas/|^packages/izumi_blender/|^crates/izumi-(gate|media|vislib)/|^apps/opencut/apps/intro/scripts/vislib_golden\.ts$)'
VISLIB_GOLDEN_RE='(^apps/opencut/scripts/vislib/|^tools/gen_vislib_(layout|enrichment)_golden\.py$|^tests/golden_lessons/fixtures/vislib_(layout|enrichment)/)'
JS_RE='(^apps/opencut/apps/intro/|^packages/line_cut/|(^|/)package\.json$|(^|/)bun\.lock$)'
SERVICES_RE='^services/'
SYNC_RE='(^|/)(CLAUDE|AGENTS)\.md$'
# Preset Blender và bản .md sinh từ chúng: không coi là tài liệu, luôn chạy job Python (kiểm đồng bộ).
BLENDER_RE='^packages/izumi_blender/|^workspace/gemini-drive-pack/01_QUY-TAC/blender-presets\.md$'
# Tài liệu được kiểm đồng bộ/nội dung bởi DrivePackInSync (test_architecture.py) hoặc test_assets.py: không coi là docs_only.
CHECKED_DOCS_RE='(^workspace/gemini-drive-pack/|^apps/opencut/assets/|^docs/(KICH-BAN-Y-TUONG-VIDEO|VISUALS-TOML-MAU|IZUMI_QUALITY_ENGINE_DESIGN)\.md$|^apps/opencut/(\.agent/rules/(video-pipeline|remotion-coder)\.md|DESIGN\.md|scripts/vislib/CATALOG\.md|pipeline/templates/(y-tuong|doi-chieu)\.md|\.claude/skills/soan-bai-video/))'

if [ -n "${CI_CHANGED_FILES:-}" ]; then
  FILES="$CI_CHANGED_FILES"
else
  if ! FILES="$(git diff --name-only "origin/$BASE...HEAD" 2>/dev/null)"; then
    echo "Không lấy được diff origin/$BASE...HEAD: chạy đầy đủ." >&2
    emit_all true
    exit 0
  fi
fi

# Danh sách rỗng: không có gì đổi, coi như tài liệu (chỉ job README chạy).
if [ -z "$FILES" ]; then
  emit docs_only true
  emit spine false
  emit rust false
  emit tauri false
  emit opencut_rust false
  emit cargo_deny false
  emit python false
  emit parity_golden false
  emit vislib_golden false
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
parity_golden=false
vislib_golden=false
js=false
services=false
sync_rules=false

while IFS= read -r f; do
  [ -z "$f" ] && continue
  if ! [[ "$f" =~ $DOCS_RE ]]; then docs_only=false; fi
  if [[ "$f" =~ $BLENDER_RE ]]; then
    docs_only=false
    python=true
    parity_golden=true
  fi
  if [[ "$f" =~ $CHECKED_DOCS_RE ]]; then
    docs_only=false
    python=true
  fi
  if [[ "$f" =~ $SPINE_RE ]]; then spine=true; fi
  if [[ "$f" =~ $RUST_RE ]]; then rust=true; fi
  if [[ "$f" =~ $TAURI_RE ]]; then tauri=true; fi
  if [[ "$f" =~ $OPENCUT_RUST_RE ]]; then opencut_rust=true; fi
  if [[ "$f" =~ $CARGO_DENY_RE ]]; then cargo_deny=true; fi
  if [[ "$f" =~ $PYTHON_RE ]]; then python=true; fi
  if [[ "$f" =~ $PARITY_GOLDEN_RE ]]; then parity_golden=true; fi
  if [[ "$f" =~ $VISLIB_GOLDEN_RE ]]; then vislib_golden=true; fi
  if [[ "$f" =~ $JS_RE ]]; then js=true; fi
  if [[ "$f" =~ $SERVICES_RE ]]; then services=true; fi
  if [[ "$f" =~ $SYNC_RE ]]; then sync_rules=true; fi
done <<< "$FILES"

# File xương sống làm mọi phạm vi chạy.
if [ "$spine" = true ]; then
  rust=true
  tauri=true
  opencut_rust=true
  cargo_deny=true
  python=true
  parity_golden=true
  vislib_golden=true
  js=true
  services=true
  sync_rules=true
fi

# Có file chạy code thì không còn là docs_only.
emit docs_only "$docs_only"
emit spine "$spine"
emit rust "$rust"
emit tauri "$tauri"
emit opencut_rust "$opencut_rust"
emit cargo_deny "$cargo_deny"
emit python "$python"
emit parity_golden "$parity_golden"
emit vislib_golden "$vislib_golden"
emit js "$js"
emit services "$services"
emit sync_rules "$sync_rules"
