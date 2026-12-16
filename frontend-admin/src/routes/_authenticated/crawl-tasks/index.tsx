import { createFileRoute } from '@tanstack/react-router'
import { CrawlTasks } from '@/features/crawl-tasks'

export const Route = createFileRoute('/_authenticated/crawl-tasks/')({
  component: CrawlTasks,
})
