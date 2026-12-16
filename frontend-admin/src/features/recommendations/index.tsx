import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Check, Star, Trash2, X } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card'
import { ConfigDrawer } from '@/components/config-drawer'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

interface Recommendation {
  id: number
  userId: number | null
  title: string
  author: string
  description: string | null
  sourceUrl: string | null
  status: string
  createdAt: string
}

interface RecommendationPage {
  items: Recommendation[]
  pagination: { page: number; pageSize: number; total: number; totalPages: number }
}

const PAGE_SIZE = 20

const STATUS_OPTIONS = [
  { value: 'all', label: '全部狀態' },
  { value: 'pending', label: '待審核' },
  { value: 'approved', label: '已通過' },
  { value: 'rejected', label: '已拒絕' },
] as const

function statusBadge(status: string) {
  if (status === 'approved') return <Badge className='bg-emerald-600'>已通過</Badge>
  if (status === 'rejected') return <Badge variant='destructive'>已拒絕</Badge>
  return <Badge variant='secondary'>待審核</Badge>
}

async function fetchRecommendations(page: number, status: string): Promise<RecommendationPage> {
  const res = await api.get('/recommendations', {
    params: {
      page,
      pageSize: PAGE_SIZE,
      ...(status !== 'all' ? { status } : {}),
    },
  })
  return res.data
}

export function Recommendations() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [status, setStatus] = useState('all')
  const [confirmDelete, setConfirmDelete] = useState<Recommendation | null>(null)

  const { data, isLoading, error } = useQuery({
    queryKey: ['admin-recommendations', page, status],
    queryFn: () => fetchRecommendations(page, status),
  })

  const statusMutation = useMutation({
    mutationFn: ({ id, next }: { id: number; next: string }) =>
      api.patch(`/recommendations/${id}`, { status: next }),
    onSuccess: (_res, variables) => {
      toast.success(variables.next === 'approved' ? '已通過推薦' : '已拒絕推薦')
      queryClient.invalidateQueries({ queryKey: ['admin-recommendations'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新狀態失敗')),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/recommendations/${id}`),
    onSuccess: () => {
      toast.success('推薦已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['admin-recommendations'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除失敗')),
  })

  const recommendations = data?.items ?? []
  const pagination = data?.pagination

  return (
    <>
      <Header>
        <div className='me-auto' />
        <ThemeSwitch />
        <ConfigDrawer />
        <ProfileDropdown />
      </Header>

      <Main>
        <div className='mb-2 flex items-center justify-between'>
          <h1 className='flex items-center gap-2 text-2xl font-bold tracking-tight'>
            <Star className='h-6 w-6' /> 推薦投稿管理
          </h1>
          <Select
            value={status}
            onValueChange={(value) => {
              setStatus(value)
              setPage(1)
            }}
          >
            <SelectTrigger className='w-40'>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {STATUS_OPTIONS.map((option) => (
                <SelectItem key={option.value} value={option.value}>
                  {option.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入推薦失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardDescription>
              共 {pagination?.total ?? 0} 筆（第 {pagination?.page ?? page}／
              {Math.max(1, pagination?.totalPages ?? 1)} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} className='h-12 w-full' />
                ))}
              </div>
            ) : recommendations.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>暫無推薦投稿</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID</TableHead>
                    <TableHead>書名</TableHead>
                    <TableHead>作者</TableHead>
                    <TableHead>簡介</TableHead>
                    <TableHead>來源</TableHead>
                    <TableHead>會員</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead>時間</TableHead>
                    <TableHead className='text-right'>操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {recommendations.map((item) => (
                    <TableRow key={item.id}>
                      <TableCell className='text-muted-foreground'>{item.id}</TableCell>
                      <TableCell className='max-w-[160px] truncate font-medium'>{item.title}</TableCell>
                      <TableCell>{item.author}</TableCell>
                      <TableCell className='max-w-[240px] truncate text-muted-foreground'>
                        {item.description ?? '—'}
                      </TableCell>
                      <TableCell className='max-w-[180px] truncate'>
                        {item.sourceUrl ? (
                          <a
                            href={item.sourceUrl}
                            target='_blank'
                            rel='noreferrer'
                            className='text-primary hover:underline'
                          >
                            {item.sourceUrl}
                          </a>
                        ) : (
                          '—'
                        )}
                      </TableCell>
                      <TableCell className='text-muted-foreground'>
                        {item.userId != null ? `#${item.userId}` : '—'}
                      </TableCell>
                      <TableCell>{statusBadge(item.status)}</TableCell>
                      <TableCell className='whitespace-nowrap text-muted-foreground'>
                        {new Date(item.createdAt).toLocaleString('zh-TW')}
                      </TableCell>
                      <TableCell>
                        <div className='flex justify-end gap-1'>
                          <Button
                            variant='ghost'
                            size='icon'
                            title='通過'
                            disabled={statusMutation.isPending || item.status === 'approved'}
                            onClick={() => statusMutation.mutate({ id: item.id, next: 'approved' })}
                          >
                            <Check className='h-4 w-4 text-emerald-600' />
                          </Button>
                          <Button
                            variant='ghost'
                            size='icon'
                            title='拒絕'
                            disabled={statusMutation.isPending || item.status === 'rejected'}
                            onClick={() => statusMutation.mutate({ id: item.id, next: 'rejected' })}
                          >
                            <X className='h-4 w-4 text-amber-600' />
                          </Button>
                          <Button
                            variant='ghost'
                            size='icon'
                            className='text-destructive'
                            title='刪除'
                            onClick={() => setConfirmDelete(item)}
                          >
                            <Trash2 className='h-4 w-4' />
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}

            <div className='mt-4 flex items-center justify-between'>
              <p className='text-sm text-muted-foreground'>第 {page} 頁</p>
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
                  disabled={isLoading || page >= Math.max(1, pagination?.totalPages ?? 1)}
                >
                  下一頁
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>

        <ConfirmDialog
          open={!!confirmDelete}
          onOpenChange={(open) => !open && setConfirmDelete(null)}
          title='確認刪除推薦'
          desc={`確定要刪除《${confirmDelete?.title ?? ''}》的推薦投稿嗎？此操作無法復原。`}
          confirmText='刪除'
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.id)}
        />
      </Main>
    </>
  )
}
