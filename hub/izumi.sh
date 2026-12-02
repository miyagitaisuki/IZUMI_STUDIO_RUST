#!/usr/bin/env sh
# Chạy izumi trên Linux/macOS/WSL: ./izumi.sh status, ./izumi.sh up, ./izumi.sh serve --open ...
DIR="$(cd "$(dirname "$0")" && pwd)"
PYTHONPATH="$DIR${PYTHONPATH:+:$PYTHONPATH}" exec "${IZUMI_PYTHON:-python3}" -m izumi "$@"
