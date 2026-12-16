import type { PageLoad } from './$types';
import { getStatsRankings } from '$lib/api';
import { resolveTab, resolvePeriod } from '$lib/rank';
import type { StatRankedBook } from '$lib/types/api';

export const load: PageLoad = async ({ url }) => {
  const nav = url.searchParams.get('nav');
  const period = resolvePeriod(url.searchParams.get('period'));
  const tab = resolveTab(nav);

  let books: StatRankedBook[] = [];
  try {
    books = await getStatsRankings({
      metric: tab.metric,
      period,
      status: tab.status,
      newWithinDays: tab.newWithinDays,
      limit: 20,
    });
  } catch (error) {
    console.error('Failed to load rankings:', error);
  }

  return {
    tab,
    period,
    books,
  };
};
