/** 管理後台掛載路徑（與 vite.config.ts 的 base 一致）。 */
export const ADMIN_BASE_PATH =
  import.meta.env.BASE_URL === '/'
    ? '/'
    : import.meta.env.BASE_URL.replace(/\/+$/, '')
