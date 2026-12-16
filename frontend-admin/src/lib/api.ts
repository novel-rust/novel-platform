import axios from 'axios'
import { useAuthStore } from '@/stores/auth-store'

/**
 * Axios 實例 — 統一後台 API 調用
 *
 * - baseURL: `/api`（開發由 Vite proxy 轉發到統一入口 8080，生產由後端同源提供）
 * - 請求攔截器：自動夾帶 `Authorization: Bearer <token>`（token 存於 auth store cookie）
 * - 401 由 main.tsx QueryCache 處理（清 token 並跳 sign-in），此處僅透傳錯誤
 */
const api = axios.create({
  baseURL: '/api',
  timeout: 30000,
})

api.interceptors.request.use((config) => {
  const token = useAuthStore.getState().auth.accessToken
  if (token) {
    config.headers.Authorization = `Bearer ${token}`
  }
  return config
})

/**
 * 從 Axios 錯誤中提取使用者可讀訊息（後端 canonical 形狀 `{error, message}`）
 */
export function getErrorMessage(err: unknown, fallback = '操作失敗，請稍後重試'): string {
  const e = err as { response?: { data?: { message?: string; error?: string } } }
  return e?.response?.data?.message || e?.response?.data?.error || fallback
}

export default api
