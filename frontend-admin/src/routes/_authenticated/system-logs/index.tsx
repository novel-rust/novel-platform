import { createFileRoute } from '@tanstack/react-router'
import { SystemLogs } from '@/features/system-logs'

export const Route = createFileRoute('/_authenticated/system-logs/')({
  component: SystemLogs,
})