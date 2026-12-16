import { getAuthMember, getAuthToken, removeAuthToken, saveAuthToken } from '$lib/api';
import { get, writable, type Writable } from 'svelte/store';
import { setGlobalAdultCoversEnabled } from './adultRevealStore';

export interface AuthUser {
  id: number;
  username: string;
  nickname: string | null;
  email: string | null;
  avatar: string | null;
  created_at: string;
  updated_at: string;
  status: string;
  /** 是否在用戶中心設定「全部顯示 18+ 封面」 */
  showAdultCovers: boolean;
}

export const authToken: Writable<string | null> = writable(getAuthToken());
export const authUser: Writable<AuthUser | null> = writable(null);
export const authLoggedIn: Writable<boolean> = writable(!!getAuthToken());
export const authInitialized: Writable<boolean> = writable(false);

/** 後端會員資料 → 前端 AuthUser（後端 avatar_url 對應前端 avatar）。 */
function mapMember(data: unknown): AuthUser {
  const raw = (data ?? {}) as Record<string, unknown>;
  return {
    id: Number(raw.id),
    username: String(raw.username ?? ''),
    nickname: (raw.nickname ?? null) as string | null,
    email: (raw.email ?? null) as string | null,
    avatar: (raw.avatar_url ?? null) as string | null,
    created_at: String(raw.created_at ?? ''),
    updated_at: String(raw.updated_at ?? ''),
    status: String(raw.status ?? ''),
    showAdultCovers: Boolean(raw.show_adult_covers),
  };
}

export const authStore = {
  get user() {
    return get(authUser);
  },

  async init() {
    if (get(authInitialized)) return;
    authInitialized.set(true);
    if (get(authToken)) {
      authLoggedIn.set(true); // 本地有 token，先視為已登入
      try {
        const member = mapMember(await getAuthMember());
        authUser.set(member);
        setGlobalAdultCoversEnabled(member.showAdultCovers);
      } catch (err) {
        // 後端尚未部署 /api/auth/member/me 或 token 已過期
        console.warn('Auth init: failed to fetch member info:', err);
        // 保留 loggedIn = true，僅 user 為 null（頭像/名稱使用預設值）
        // 取不到偏好時回到遮罩，避免隱私內容短暫露出
        setGlobalAdultCoversEnabled(false);
      }
    } else {
      setGlobalAdultCoversEnabled(false);
    }
  },

  async login(authTokenVal: string, authUserVal: AuthUser) {
    authToken.set(authTokenVal);
    authLoggedIn.set(true);
    saveAuthToken(authTokenVal);
    // 先使用登入回應的資料，避免畫面閃爍
    const initial = {
      ...authUserVal,
      showAdultCovers: Boolean(authUserVal.showAdultCovers),
    };
    authUser.set(initial);
    setGlobalAdultCoversEnabled(initial.showAdultCovers);
    // 再抓完整會員資料，確保 18+ 封面偏好等欄位立即生效
    try {
      const member = mapMember(await getAuthMember());
      authUser.set(member);
      setGlobalAdultCoversEnabled(member.showAdultCovers);
    } catch {
      // 取得失敗時沿用登入回應資料
    }
  },

  async logout() {
    authToken.set(null);
    authUser.set(null);
    authLoggedIn.set(false);
    setGlobalAdultCoversEnabled(false);
    removeAuthToken();
    if (typeof window !== 'undefined') {
      window.location.href = '/';
    }
  },
};
