import { createFileRoute } from '@tanstack/react-router'
import { KvManagement } from '@/features/kv-management'

export const Route = createFileRoute('/_authenticated/kv-management/')({
  component: KvManagement,
})