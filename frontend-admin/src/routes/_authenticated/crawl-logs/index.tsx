import { createFileRoute } from '@tanstack/react-router'
import { CrawlLogs } from '@/features/crawl-logs'

export const Route = createFileRoute('/_authenticated/crawl-logs/')({
  component: CrawlLogs,
})
