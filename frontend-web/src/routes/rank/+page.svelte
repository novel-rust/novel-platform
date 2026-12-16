<script lang="ts">
    import { SITE_TITLE } from "$lib/constants";
    import RankingList from "$lib/components/RankingList.svelte";
    import { RANK_TABS, PERIODS } from "$lib/rank";

    let { data } = $props();
</script>

<svelte:head>
    <title>{data.tab.title} - {SITE_TITLE}</title>
</svelte:head>

<div class="mx-auto mt-10 pb-20 flex max-w-[1200px] justify-between">
    <aside class="w-[222px]">
        <section class="h-[660px] rounded-xl bg-white px-6 pt-[29px]">
            <div
                class="flex items-center pb-[29px] text-lg font-medium text-text-main"
            >
                <span class="icon-hot text-2xl text-primary"></span>
                <a href="/rank" class="ml-2">風雲排行榜</a>
            </div>
            <div class="flex flex-col gap-y-2 mt-4">
                <div class="flex flex-col">
                    {#each RANK_TABS as tab (tab.nav)}
                        <a
                            href={`/rank?nav=${tab.nav}`}
                            class="block text-text-main text-sm font-normal leading-9 pl-[17px] rounded-md hover:bg-red-50 {data.tab.nav === tab.nav ? 'bg-red-50 text-primary' : ''}"
                        >
                            {tab.title}
                        </a>
                    {/each}
                </div>
            </div>
        </section>
    </aside>
    <div class="w-[948px]">
        <section
            class="items-container min-h-[calc(100vh-112px)] w-[948px] rounded-xl bg-white px-10 pt-8"
        >
            <div class="relative z-10 flex items-center justify-between">
                <h1
                    class="text-2xl font-semibold text-tertiary-orange font-serif-tw flex items-center gap-x-4"
                >
                    <span class="icon-wheat_ears_left text-3xl"></span>
                    {data.tab.title}
                    <span class="icon-wheat_ears_right text-3xl"></span>
                </h1>
                <div class="rounded-full bg-white/30 p-1 shadow-inner">
                    <div class="flex text-sm font-normal text-gray-600">
                        {#each PERIODS as p (p.value)}
                            <a
                                href={`/rank?nav=${data.tab.nav}&period=${p.value}`}
                                class="cursor-pointer rounded-full px-4 py-1 transition-colors duration-300 ease-in-out {data.period === p.value ? 'bg-white text-primary shadow-sm' : ''}"
                            >
                                {p.label}
                            </a>
                        {/each}
                    </div>
                </div>
            </div>
            <div class="relative z-20 pb-8 pt-8">
                <RankingList
                    books={data.books}
                    metricLabel={data.tab.metricLabel}
                />
            </div>
        </section>
    </div>
</div>
