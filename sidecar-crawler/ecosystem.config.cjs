// PM2 進程守護設定：崩潰自動重啟 + 記憶體上限。
// 使用方式：
//   npm install -g pm2
//   pm2 start ecosystem.config.cjs
//   pm2 save && pm2 startup
module.exports = {
  apps: [
    {
      name: 'sidecar-crawler',
      script: 'server.js',
      cwd: __dirname,
      instances: 1,
      exec_mode: 'fork',
      autorestart: true,
      max_restarts: 20,
      restart_delay: 3000,
      max_memory_restart: '512M',
      kill_timeout: 10000,
      env: {
        NODE_ENV: 'production',
        SIDECAR_HOST: '127.0.0.1',
        SIDECAR_PORT: '3001',
        SIDECAR_MAX_CONCURRENCY: '4',
        SIDECAR_MAX_QUEUE: '8',
        SIDECAR_MEMORY_LIMIT_MB: '512',
      },
      out_file: './logs/sidecar.out.log',
      error_file: './logs/sidecar.err.log',
      merge_logs: true,
      time: true,
    },
  ],
}
