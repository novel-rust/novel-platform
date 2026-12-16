#!/bin/bash
# Release 建構腳本 — 產出可部署的單一執行檔
#
# 對應：Phase D（讀者前台遷移完成）
# 驗收標準：建構出單一執行檔；複製部署包到空目錄即可啟動
#
# 此腳本會依序執行：
#   1. 建構讀者前台（frontend-web）→ build/（rust-embed 嵌入）
#   2. 建構管理後台（frontend-admin）→ dist/（rust-embed 嵌入）
#   3. cargo build --release --locked -p novel-backend
#      → 單一二進制 target/release/novel-backend
#        （內含讀者前台 + 管理後台 + API + 靜態檔服務）
#   4. 組裝部署包 dist-bundle/（二進制 + data/ + .env）
#
# 部署時僅需將 dist-bundle/ 複製到生產環境，在該目錄下執行 ./novel-backend 即可。
# 監聽位址與埠由部署目錄的 .env 控制（NOVEL_HOST / NOVEL_PORT），
# 預設 0.0.0.0:8080（對外服務）；無需 Nginx、無需額外資料庫服務。
#
# 注意：rust-embed 於編譯期讀取 dist/，若 dist/ 不存在會編譯失敗，
# 因此兩個前端必須先建構。

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT_DIR"

# 本機 ~/.cargo/config.toml 對 aarch64-apple-darwin 指定 -fuse-ld=lld，
# 但未安裝 ld.lld 時直接 cargo build 會 linking failed。
# RUSTFLAGS 有值時才會覆蓋該 target rustflags，故在此自動補上。
if [ -z "${RUSTFLAGS:-}" ] && ! command -v ld.lld >/dev/null 2>&1; then
  export RUSTFLAGS="-C debuginfo=0"
  echo "（偵測到未安裝 ld.lld，已設 RUSTFLAGS=\"-C debuginfo=0\" 改用預設 linker）"
fi

# data/ 快照一致性：伺服器執行中仍可能寫入 SQLite / Redb，
# 直接複製可能得到半途狀態。預設要求先停機，可用環境變數強制略過。
# 放在建置前檢查，避免白跑一輪前端與 Release 編譯後才失敗。
if pgrep -f 'novel-backend' >/dev/null 2>&1 && [ "${ALLOW_RUNNING_SERVER:-0}" != "1" ]; then
    echo "錯誤：偵測到 novel-backend 正在執行，無法保證 data/ 快照一致。" >&2
    echo "      請先停止服務（例如：pkill -f novel-backend）再重跑此腳本；" >&2
    echo "      或設 ALLOW_RUNNING_SERVER=1 強制以目前狀態打包（不建議）。" >&2
    exit 1
fi

echo "=== [1/4] Build Reader Frontend (frontend-web) ==="
cd frontend-web
if [ -f package-lock.json ]; then
    npm ci --no-audit --no-fund
else
    npm install --no-audit --no-fund
fi
# vite build 不做型別檢查，先跑 svelte-check 避免型別錯誤進入 release
npm run check
npm run build
cd "$ROOT_DIR"
echo "Reader frontend built -> frontend-web/build/"

echo ""
echo "=== [2/4] Build Admin Frontend (frontend-admin) ==="
cd frontend-admin
if [ -f package-lock.json ]; then
    npm ci --no-audit --no-fund
else
    npm install --no-audit --no-fund
fi
npm run build
cd "$ROOT_DIR"
echo "Admin frontend built -> frontend-admin/dist/"

echo ""
echo "=== [3/4] Build Backend (Release) ==="
cargo build --release --locked -p novel-backend
echo "Binary -> target/release/novel-backend"

echo ""
echo "=== [4/4] Assemble Deploy Bundle (dist-bundle/) ==="

rm -rf dist-bundle
mkdir -p dist-bundle

cp target/release/novel-backend dist-bundle/novel-backend
chmod +x dist-bundle/novel-backend

# 運行時數據（不存在時建立空結構，首次啟動會自動初始化 SQLite/Redb）
if [ -d "data" ]; then
    # SQLite WAL 一致性：若有 sqlite3，先對來源 DB 做 checkpoint，
    # 避免只複製主檔而遺失 WAL 內未落盤資料
    if command -v sqlite3 >/dev/null 2>&1 && [ -f "data/novel.db" ]; then
        sqlite3 "data/novel.db" "PRAGMA wal_checkpoint(TRUNCATE);" >/dev/null 2>&1 || true
    fi
    # 注意：勿刪除 novel.db-wal / -shm，WAL 模式下主檔可能不完整，須連同 WAL 一併複製
    cp -r data dist-bundle/data
else
    mkdir -p dist-bundle/data/novel_storage dist-bundle/data/redb_db
fi

# 環境設定：部署包的 .env 決定 NOVEL_HOST / NOVEL_PORT / JWT_SECRET。
# 若專案根目錄有 .env 就一併帶入；否則以範例建立，部署時再修改。
cp .env.example dist-bundle/.env.example
if [ -f ".env" ]; then
    cp .env dist-bundle/.env
    echo "已複製 .env -> dist-bundle/.env（請確認 JWT_SECRET 與監聽位址）"
elif command -v openssl >/dev/null 2>&1; then
    # 沒有 .env 時不要直接沿用範例中的已知 secret，改為隨機產生。
    SECRET="$(openssl rand -base64 48 | tr -d '\n')"
    awk -v secret="$SECRET" '
        /^JWT_SECRET=/ { print "JWT_SECRET=" secret; next }
        { print }
    ' .env.example > dist-bundle/.env
    echo "未找到 .env，已建立 dist-bundle/.env 並隨機產生 JWT_SECRET（請確認監聽位址）"
else
    cp .env.example dist-bundle/.env
    echo "未找到 .env 且系統無 openssl，已複製 .env.example；部署前務必修改 JWT_SECRET"
fi

echo ""
echo "部署包完成：dist-bundle/"
echo "  複製到伺服器後，於該目錄執行：./novel-backend"
echo "  監聽位址由 dist-bundle/.env 的 NOVEL_HOST / NOVEL_PORT 決定"
echo "  預設（0.0.0.0:8080）讀者前台：http://<host>:8080/"
echo "  管理後台：http://<host>:8080/admin"
