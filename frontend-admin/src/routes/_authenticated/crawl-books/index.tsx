import { createFileRoute } from '@tanstack/react-router'
import { CrawlBooks } from '@/features/crawl-books'

export const Route = createFileRoute('/_authenticated/crawl-books/')({
  component: CrawlBooks,
})
