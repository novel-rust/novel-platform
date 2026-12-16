import { createFileRoute } from '@tanstack/react-router'
import { ChapterEdit } from '@/features/chapters/edit'

export const Route = createFileRoute(
  '/_authenticated/chapters/$bookId/$chapterNum/edit'
)({
  component: ChapterEdit,
})
