import { createFileRoute } from '@tanstack/react-router'
import { StorageManagement } from '@/features/storage-management'

export const Route = createFileRoute('/_authenticated/storage-management/')({
  component: StorageManagement,
})
