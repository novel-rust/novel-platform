// rank 頁四大榜單的定義（對齊後端 GET /api/reader/stats/rankings）。

export type RankNav = 'recommend' | 'new-book' | 'click' | 'end';
export type RankPeriod = 'day' | 'week' | 'month' | 'total';
export type RankMetric = 'views' | 'favs' | 'votes';

export interface RankTab {
  nav: RankNav;
  title: string;
  metric: RankMetric;
  status?: 'ongoing' | 'completed';
  newWithinDays?: number;
  metricLabel: string;
}

export const RANK_TABS: RankTab[] = [
  { nav: 'recommend', title: '心動共鳴榜', metric: 'votes', metricLabel: '心動共鳴' },
  { nav: 'new-book', title: '新銳悸動榜', metric: 'views', newWithinDays: 30, metricLabel: '人氣' },
  { nav: 'click', title: '深夜熱讀榜', metric: 'views', metricLabel: '人氣' },
  { nav: 'end', title: '全本典藏榜', metric: 'views', status: 'completed', metricLabel: '人氣' },
];

export const PERIODS: { value: RankPeriod; label: string }[] = [
  { value: 'total', label: '總榜' },
  { value: 'day', label: '今夜' },
  { value: 'week', label: '本週' },
  { value: 'month', label: '月度' },
];

export function resolveTab(nav: string | null): RankTab {
  return RANK_TABS.find((t) => t.nav === nav) ?? RANK_TABS[0];
}

export function resolvePeriod(period: string | null): RankPeriod {
  return PERIODS.some((p) => p.value === period) ? (period as RankPeriod) : 'total';
}
