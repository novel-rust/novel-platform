import type { PageLoad } from './$types';

export const load: PageLoad = async ({ url }) => {
  const keyword = url.searchParams.get('keyword') || '';
  const page = Math.max(1, Number(url.searchParams.get('page')) || 1);
  return { keyword, page };
};
