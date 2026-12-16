import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { ChapterCreate } from '@/features/chapters/create'

const searchSchema = z.object({
  book_id: z.number().optional(),
})

export const Route = createFileRoute('/_authenticated/chapters/create')({
  component: ChapterCreate,
  validateSearch: searchSchema,
})
