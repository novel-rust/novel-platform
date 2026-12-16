import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { ArrowLeft, User } from 'lucide-react'
import { Link, useParams } from '@tanstack/react-router'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { ConfigDrawer } from '@/components/config-drawer'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

interface Member {
  id: number
  username: string
  email: string | null
  created_at: string
  updated_at: string
  status: string
}

interface MemberBookshelfItem {
  id: number
  title: string
  author: string
  cover: string | null
  status: string
  word_count: number
  updated_at: string
}

interface MemberBookshelfResponse {
  user: Member
  bookshelf: MemberBookshelfItem[]
  total: number
  limit: number
  offset: number
}

async function fetchMember(memberId: number): Promise<Member> {
  const res = await api.get(`/users/${memberId}`)
  return res.data
}

async function fetchMemberBookshelf(params: {
  memberId: number
  page: number
}): Promise<MemberBookshelfResponse> {
  const pageSize = 20
  const offset = (params.page - 1) * pageSize
  const res = await api.get(`/users/${params.memberId}/bookshelf`, {
    params: { limit: pageSize, offset },
  })
  return res.data
}

export function MemberBookshelf() {
  const params = useParams({ from: '/_authenticated/members/$id/bookshelf/' })
  const memberId = Number((params as { id?: string }).id ?? '0')
  const [page, setPage] = useState(1)
  const pageSize = 20

  const { data: member, error: memberError } = useQuery({
    queryKey: ['member', memberId],
    queryFn: () => fetchMember(memberId),
    enabled: !!memberId && memberId > 0,
  })

  const { data: bookshelfData, isLoading, error } = useQuery({
    queryKey: ['member-bookshelf', memberId, page],
    queryFn: () => fetchMemberBookshelf({ memberId, page }),
    enabled: !!memberId && memberId > 0,
  })

  const totalPages = Math.ceil((bookshelfData?.total ?? 0) / pageSize)

  if (memberError || error) {
    const msg = memberError ?? error
    return (
      <>
        <Header>
          <div className='me-auto' />
          <ThemeSwitch />
          <ConfigDrawer />
          <ProfileDropdown />
        </Header>
        <Main>
          <div className='mb-2 flex items-center justify-between space-y-2'>
            <Link to='/members'>
              <Button variant='outline' size='sm' icon-left>
                <ArrowLeft className='h-4 w-4 mr-2' /> 返回會員列表
              </Button>
            </Link>
            <h1 className='text-2xl font-bold tracking-tight'>會員書架</h1>
          </div>
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(msg, '載入失敗')}
          </div>
        </Main>
      </>
    )
  }

  return (
    <>
      <Header>
        <div className='me-auto' />
        <ThemeSwitch />
        <ConfigDrawer />
        <ProfileDropdown />
      </Header>

      <Main>
        <div className='mb-2 flex items-center justify-between space-y-2'>
          <Link to='/members'>
            <Button variant='outline' size='sm' icon-left>
              <ArrowLeft className='h-4 w-4 mr-2' /> 返回會員列表
            </Button>
          </Link>
          <div className='flex items-center gap-2'>
            <Badge variant='secondary'>
              <User className='h-4 w-4 mr-1' /> 會員 ID: {memberId}
            </Badge>
            <h1 className='text-2xl font-bold tracking-tight'>書架收藏</h1>
          </div>
        </div>

        {member && (
          <Card>
            <CardHeader>
              <CardTitle>{member.username}</CardTitle>
              <CardDescription>
                {member.email || '無郵箱'} ·{' '}
                {member.status === 'disabled' ? '已禁用' : '正常'}
              </CardDescription>
            </CardHeader>
          </Card>
        )}

        <Card className='mt-6'>
          <CardHeader>
            <CardDescription>
              共 {bookshelfData?.total ?? 0} 本書（第 {page} 頁，共{' '}
              {totalPages} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-4'>
                {[1, 2, 3, 4, 5, 6, 7, 8].map((i) => (
                  <Card key={i} className='h-48 flex flex-col justify-between'>
                    <CardContent className='h-24 flex items-center justify-center bg-muted rounded-t'>
                      <Skeleton className='h-20 w-20 rounded' />
                    </CardContent>
                    <CardContent className='p-4 flex flex-col gap-2'>
                      <Skeleton className='h-4 w-24' />
                      <Skeleton className='h-3 w-16' />
                      <Skeleton className='h-3 w-12' />
                    </CardContent>
                  </Card>
                ))}
              </div>
            ) : bookshelfData?.bookshelf?.length === 0 ? (
              <div className='flex flex-col items-center justify-center py-12 text-center'>
                <p className='text-sm text-muted-foreground'>暫無書籍收藏</p>
              </div>
            ) : (
              <div className='grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-6'>
                {bookshelfData?.bookshelf.map((book) => (
                  <Card key={book.id} className='h-72 flex flex-col justify-between group'>
                    <div className='relative h-40 overflow-hidden rounded-t-lg bg-muted'>
                      {book.cover ? (
                        <img
                          src={book.cover}
                          alt={book.title}
                          className='h-full w-full object-cover group-hover:scale-105 transition-transform duration-200'
                        />
                      ) : (
                        <div className='h-full w-full flex items-center justify-center bg-muted'>
                          <div className='h-20 w-20 rounded bg-muted flex items-center justify-center text-xs text-muted-foreground'>
                            無封面
                          </div>
                        </div>
                      )}
                    </div>
                    <CardContent className='p-4 flex flex-col gap-2 flex-1'>
                      <h3 className='line-clamp-2 font-medium text-sm leading-tight group-hover:text-primary transition-colors'>
                        {book.title}
                      </h3>
                      <p className='text-xs text-muted-foreground line-clamp-1'>
                        {book.author}
                      </p>
                      <div className='mt-auto flex items-center justify-between gap-2'>
                        <Badge
                          variant={book.status === 'completed' ? 'default' : 'secondary'}
                          className='text-xs'
                        >
                          {book.status === 'completed' ? '已完結' : '連載中'}
                        </Badge>
                        <span className='text-xs text-muted-foreground'>
                          {(book.word_count / 10000).toFixed(1)} 萬字
                        </span>
                      </div>
                    </CardContent>
                  </Card>
                ))}
              </div>
            )}

            <div className='mt-6 flex items-center justify-between border-t pt-4'>
              <p className='text-sm text-muted-foreground'>
                第 {page} 頁，共 {totalPages} 頁
              </p>
              <div className='flex gap-2'>
                <Button
                  variant='outline'
                  size='sm'
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  disabled={page <= 1 || isLoading}
                >
                  上一頁
                </Button>
                <Button
                  variant='outline'
                  size='sm'
                  onClick={() => setPage((p) => p + 1)}
                  disabled={page >= totalPages || isLoading}
                >
                  下一頁
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>
      </Main>
    </>
  )
}
