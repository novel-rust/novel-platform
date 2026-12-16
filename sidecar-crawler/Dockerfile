# Playwright 官方映像已內建 Chromium 與系統依賴，避免 Alpine 缺 libnss 等問題
FROM mcr.microsoft.com/playwright:v1.65.1-jammy

# 映像已內建對應版本 Chromium，避免 npm ci 重複下載
ENV NODE_ENV=production \
    SIDECAR_HOST=0.0.0.0 \
    SIDECAR_PORT=3001 \
    SIDECAR_MAX_CONCURRENCY=4 \
    SIDECAR_MAX_QUEUE=8 \
    SIDECAR_MEMORY_LIMIT_MB=512 \
    PLAYWRIGHT_BROWSERS_PATH=/ms-playwright \
    PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1

WORKDIR /app

# 先安裝依賴，利用 Docker layer cache
COPY package.json package-lock.json ./
RUN npm ci --omit=dev --no-fund --no-audit

# 安裝 xvfb（供 SIDECAR_HEADLESS=false 有頭模式使用）
RUN apt-get update && apt-get install -y --no-install-recommends xvfb && rm -rf /var/lib/apt/lists/*

COPY src ./src
COPY server.js ./
COPY start.sh ./
RUN chmod +x start.sh

# 非 root 使用者
RUN useradd --create-home --uid 10001 sidecar \
    && chown -R sidecar:sidecar /app
USER sidecar

EXPOSE 3001

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD node -e "fetch('http://127.0.0.1:3001/health').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"

CMD ["./start.sh"]
