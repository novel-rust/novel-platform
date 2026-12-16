#!/bin/bash
# 開發環境自動重建與重新啟動腳本
#
# 用途：本機同時驗證讀者前台、管理後台與後端 API 時，一鍵更新並重啟。
# 執行後會：
#   1. 建構讀者前台（frontend-web/build）
#   2. 建構管理後台（frontend-admin/dist）
#   3. 編譯 Rust 後端（debug）
#   4. 關閉舊進程並啟動新伺服器（http://127.0.0.1:8080）
#
# 使用方式：
#   chmod +x dev-deploy.sh
#   ./dev-deploy.sh
#
# 註：rust-embed 在 debug 建置預設直接讀取 dist/（不嵌入），
#     因此只改前端時可只做步驟 1/2 後重啟，不必重編 Rust。
#     linker 錯誤（本機 ~/.cargo/config.toml 指定 -fuse-ld=lld 但未安裝 lld）
#     已由下方自動偵測處理，無需手動設定 RUSTFLAGS。

set -e

ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT_DIR"

# 本機 ~/.cargo/config.toml 對 aarch64-apple-darwin 指定 -fuse-ld=lld，
# 但未安裝 ld.lld 時直接 cargo build 會 linking failed。
# RUSTFLAGS 有值時才會覆蓋該 target rustflags，故在此自動補上。
if [ -z "${RUSTFLAGS:-}" ] && ! command -v ld.lld >/dev/null 2>&1; then
  export RUSTFLAGS="-C debuginfo=0"
  echo "（偵測到未安裝 ld.lld，已設 RUSTFLAGS=\"-C debuginfo=0\" 改用預設 linker）"
fi

echo "=== [1/4] 建構讀者前台 (frontend-web) ==="
cd frontend-web
npm run build
cd "$ROOT_DIR"
echo "frontend-web/build/ 已更新"

echo ""
echo "=== [2/4] 建構管理後台 (frontend-admin) ==="
cd frontend-admin
npm run build
cd "$ROOT_DIR"
echo "frontend-admin/dist/ 已更新"

echo ""
echo "=== [3/4] 編譯後端 ==="
cargo build -p novel-backend
echo "target/debug/novel-backend 已更新"

echo ""
echo "=== [4/4] 重新啟動伺服器 ==="
pkill -f 'target/debug/novel-backend' 2>/dev/null || true
sleep 1
# 以 nohup 脫離目前 shell，避免背景伺服器持有 stdout 讓腳本無法返回
nohup ./target/debug/novel-backend > /tmp/novel-backend.log 2>&1 &
SERVER_PID=$!
# 從 .env 讀取監聽設定，讓提示訊息與實際綁定一致（伺服器本身由 dotenvy 載入）
ENV_HOST="$(grep -E '^NOVEL_HOST=' .env 2>/dev/null | tail -n1 | cut -d= -f2- | tr -d '[:space:]"' || true)"
ENV_PORT="$(grep -E '^NOVEL_PORT=' .env 2>/dev/null | tail -n1 | cut -d= -f2- | tr -d '[:space:]"' || true)"
BIND_HOST="${ENV_HOST:-0.0.0.0}"
BIND_PORT="${ENV_PORT:-8080}"
if [ "$BIND_HOST" = "0.0.0.0" ] || [ "$BIND_HOST" = "::" ]; then
  LOCAL_HOST="127.0.0.1"
else
  LOCAL_HOST="$BIND_HOST"
fi
echo "伺服器 PID: $SERVER_PID, 監聽 ${BIND_HOST}:${BIND_PORT}"
echo "讀者前台：http://${LOCAL_HOST}:${BIND_PORT}/"
echo "管理後台：http://${LOCAL_HOST}:${BIND_PORT}/admin"
echo "伺服器日誌：/tmp/novel-backend.log"
echo ""
echo "完成。請強制刷新瀏覽器 (Cmd+Shift+R / Ctrl+F5) 確認修改。"
