import { createFileRoute } from '@tanstack/react-router'
import { CacheManagement } from '@/features/cache-management'

export const Route = createFileRoute('/_authenticated/cache-management/')({
  component: CacheManagement,
})