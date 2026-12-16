import { createFileRoute } from '@tanstack/react-router'
import { MemberBookshelf } from '@/features/member-bookshelf'

export const Route = createFileRoute('/_authenticated/members/$id/bookshelf/')({
  component: MemberBookshelf,
})
