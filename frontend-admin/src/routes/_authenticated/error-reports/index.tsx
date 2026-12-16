import { createFileRoute } from '@tanstack/react-router'
import { ErrorReports } from '@/features/error-reports'

export const Route = createFileRoute('/_authenticated/error-reports/')({
  component: ErrorReports,
})
