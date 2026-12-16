import { createFileRoute } from '@tanstack/react-router'
import { BookEdit } from '@/features/books/edit'

export const Route = createFileRoute('/_authenticated/books/$id/edit')({
  component: BookEdit,
})
