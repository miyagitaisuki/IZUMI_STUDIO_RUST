#!/usr/bin/env bash
# Đồng bộ quy tắc từ CLAUDE.md sang AGENTS.md để mọi agent theo cùng một bộ luật.
#
#   bash .github/scripts/sync_agent_rules.sh          # ghi lại AGENTS.md
#   bash .github/scripts/sync_agent_rules.sh --check  # CI: thoát 1 nếu AGENTS.md lệch CLAUDE.md

set -euo pipefail

CHECK=false
while [[ $# -gt 0 ]]; do
  case "$1" in
    --check)
      CHECK=true
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
SOURCE="${ROOT}/CLAUDE.md"
TARGET="${ROOT}/AGENTS.md"
BEGIN_MARKER="<!-- BEGIN:CLAUDE-RULES (sinh từ CLAUDE.md bằng .github/scripts/sync_agent_rules.sh, không sửa tay) -->"
LEGACY_BEGIN_MARKER="<!-- BEGIN:CLAUDE-RULES (sinh từ CLAUDE.md bằng tools/sync_agent_rules.py, không sửa tay) -->"
END_MARKER="<!-- END:CLAUDE-RULES -->"

[[ -f "$SOURCE" ]] || { echo "Thiếu $SOURCE" >&2; exit 1; }
[[ -f "$TARGET" ]] || { echo "Thiếu $TARGET" >&2; exit 1; }

first_line="$(head -n 1 "$SOURCE" | tr -d '\r')"
if [[ "$first_line" != "# "* ]]; then
  echo "CLAUDE.md phải bắt đầu bằng một dòng tiêu đề '# ...'" >&2
  exit 1
fi

tmp_body="$(mktemp)"
tmp_target_lf="$(mktemp)"
tmp_expected="$(mktemp)"
trap 'rm -f "$tmp_body" "$tmp_target_lf" "$tmp_expected"' EXIT

# Trích nội dung CLAUDE.md (bỏ dòng tiêu đề đầu, bỏ dòng trống đầu/cuối)
sed 's/\r$//' "$SOURCE" | tail -n +2 | awk '
  !started && /^[[:space:]]*$/ { next }
  { started = 1; lines[++n] = $0 }
  END {
    while (n > 0 && lines[n] ~ /^[[:space:]]*$/) n--
    for (i = 1; i <= n; i++) print lines[i]
  }
' > "$tmp_body"

sed 's/\r$//' "$TARGET" > "$tmp_target_lf"

active_begin="$BEGIN_MARKER"
if ! grep -Fqx "$BEGIN_MARKER" "$tmp_target_lf"; then
  if grep -Fqx "$LEGACY_BEGIN_MARKER" "$tmp_target_lf"; then
    active_begin="$LEGACY_BEGIN_MARKER"
  else
    echo "AGENTS.md thiếu dấu BEGIN:CLAUDE-RULES" >&2
    exit 1
  fi
fi

begin_count="$(grep -Fxc "$active_begin" "$tmp_target_lf")"
end_count="$(grep -Fxc "$END_MARKER" "$tmp_target_lf")"
if [[ "$begin_count" -ne 1 || "$end_count" -ne 1 ]]; then
  echo "AGENTS.md phải có đúng 1 cặp BEGIN:CLAUDE-RULES / END:CLAUDE-RULES" >&2
  exit 1
fi

awk -v begin_m="$active_begin" -v new_begin="$BEGIN_MARKER" -v end_m="$END_MARKER" -v body_file="$tmp_body" '
  BEGIN { state = 0 }
  $0 == begin_m {
    print new_begin
    print ""
    while ((getline line < body_file) > 0) print line
    close(body_file)
    print ""
    state = 1
    next
  }
  $0 == end_m {
    print end_m
    state = 2
    next
  }
  state != 1 { print }
' "$tmp_target_lf" > "$tmp_expected"

if cmp -s "$tmp_target_lf" "$tmp_expected"; then
  echo "OK: AGENTS.md khớp CLAUDE.md."
  exit 0
fi

if [[ "$CHECK" == true ]]; then
  echo "LỆCH: AGENTS.md không khớp CLAUDE.md. Chạy 'bash .github/scripts/sync_agent_rules.sh' rồi commit." >&2
  exit 1
fi

cp "$tmp_expected" "$TARGET"
echo "Đã cập nhật AGENTS.md từ CLAUDE.md."
