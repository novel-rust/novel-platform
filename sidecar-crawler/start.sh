#!/bin/sh
# Sidecar 啟動腳本：根據 SIDECAR_HEADLESS 決定是否使用 xvfb-run
# 預設 headless=true（直接 node server.js）
# 設定 SIDECAR_HEADLESS=false 時，使用 xvfb-run 啟動有頭 Chromium
if [ "${SIDECAR_HEADLESS}" = "false" ]; then
  exec xvfb-run node server.js
else
  exec node server.js
fi
