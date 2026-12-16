import { createFileRoute } from '@tanstack/react-router'
import { CrawlSources } from '@/features/crawl-sources'

export const Route = createFileRoute('/_authenticated/crawl-sources/')({
  component: CrawlSources,
})
