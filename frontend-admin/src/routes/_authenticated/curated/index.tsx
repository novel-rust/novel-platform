import { createFileRoute } from '@tanstack/react-router'
import { Curated } from '@/features/curated'

export const Route = createFileRoute('/_authenticated/curated/')({
  component: Curated,
})
