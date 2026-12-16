import { createFileRoute } from '@tanstack/react-router'
import { SchedulerManagement } from '@/features/scheduler'

export const Route = createFileRoute('/_authenticated/scheduler/')({
  component: SchedulerManagement,
})
