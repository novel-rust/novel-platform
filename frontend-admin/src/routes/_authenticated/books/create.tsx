import { createFileRoute } from '@tanstack/react-router'
import { BookCreate } from '@/features/books/create'

export const Route = createFileRoute('/_authenticated/books/create')({
  component: BookCreate,
})
