import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { Chapters } from '@/features/chapters'

const searchSchema = z.object({
  book_id: z.number().optional(),
})

export const Route = createFileRoute('/_authenticated/chapters/')({
  component: Chapters,
  validateSearch: searchSchema,
})
