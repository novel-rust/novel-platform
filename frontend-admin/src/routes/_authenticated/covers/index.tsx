import { createFileRoute } from '@tanstack/react-router'
import { Covers } from '@/features/covers'

export const Route = createFileRoute('/_authenticated/covers/')({
  component: Covers,
})
