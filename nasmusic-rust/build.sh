#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

if [[ "${1:-}" != "--skip-frontend" ]]; then
  echo ">>> 1/2 构建 Vue 3 前端..."
  (cd "$ROOT_DIR/frontned" && npm run build)
fi

echo ">>> 2/2 编译 NasMusic Rust Release 二进制..."
(cd "$SCRIPT_DIR" && cargo build --release)

echo ""
echo "✅ 构建完成: $SCRIPT_DIR/target/release/nasmusic"
