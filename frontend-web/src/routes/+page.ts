import type { PageLoad } from './$types';
import { getHome, getStatsRankings } from '$lib/api';
import { RANK_TABS, resolvePeriod, type RankNav } from '$lib/rank';
import type { CuratedGroup, BookSummary, StatRankedBook } from '$lib/types/api';

export interface CarouselImage {
  src: string;
  alt: string;
  linkUrl: string;
}

/** 與 rank 頁預設一致的榜單參數（總榜、各榜前 10）。 */
function rankingParams(nav: RankNav) {
  const tab = RANK_TABS.find((t) => t.nav === nav) ?? RANK_TABS[0];
  return {
    metric: tab.metric,
    period: resolvePeriod(null),
    status: tab.status,
    newWithinDays: tab.newWithinDays,
    limit: 10,
  };
}

export const load: PageLoad = async () => {
  let images: CarouselImage[] = [];
  let strongly: CuratedGroup | null = null;
  let newBooks: BookSummary[] = [];
  let classic: CuratedGroup | null = null;
  let recommendRank: StatRankedBook[] = [];
  let newRank: StatRankedBook[] = [];
  let hotRank: StatRankedBook[] = [];

  // 首頁內容與三個 TOP10 榜單（與 rank 頁同一個 API）並行載入
  const [homeRes, recommendRes, newRes, hotRes] = await Promise.allSettled([
    getHome(),
    getStatsRankings(rankingParams('recommend')),
    getStatsRankings(rankingParams('new-book')),
    getStatsRankings(rankingParams('click')),
  ]);

  if (homeRes.status === 'fulfilled') {
    const home = homeRes.value;
    images = home.banners
      .filter((banner) => banner.imageUrl)
      .map((banner) => ({
        src: banner.imageUrl,
        alt: banner.title ?? '',
        linkUrl: banner.linkUrl ?? '',
      }));
    strongly = home.strongly ?? null;
    newBooks = home.newBooks ?? [];
    classic = home.classic ?? null;
  } else {
    console.error('Failed to load home data:', homeRes.reason);
  }

  if (recommendRes.status === 'fulfilled') recommendRank = recommendRes.value;
  else console.error('Failed to load recommend ranking:', recommendRes.reason);
  if (newRes.status === 'fulfilled') newRank = newRes.value;
  else console.error('Failed to load new books ranking:', newRes.reason);
  if (hotRes.status === 'fulfilled') hotRank = hotRes.value;
  else console.error('Failed to load hot ranking:', hotRes.reason);

  return { images, strongly, newBooks, classic, recommendRank, newRank, hotRank };
};
