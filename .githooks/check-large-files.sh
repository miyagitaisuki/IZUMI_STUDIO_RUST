#!/bin/sh
# Chặn file lớn vào git trước khi commit.
# GitHub từ chối push khi có file >100 MB (lỗi GH001) — đã dính 1 lần với video backup
# 380 MB trong workspace/backups, làm cả nhánh chính không push được.
# Bật hook 1 lần mỗi clone: git config core.hooksPath .githooks
LIMIT=$((100 * 1024 * 1024))
offenders=""
for f in $(git diff --cached --name-only --diff-filter=ACM); do
    [ -f "$f" ] || continue
    size=$(wc -c < "$f" | tr -d ' ')
    if [ "$size" -gt "$LIMIT" ]; then
        echo "pre-commit: '$f' = $size bytes (> 100 MB) — không commit file lớn." >&2
        echo "  Đưa ra ngoài repo (workspace/backups) hoặc dùng Git LFS." >&2
        offenders="$offenders $f"
    fi
done
[ -z "$offenders" ] || exit 1
exit 0
