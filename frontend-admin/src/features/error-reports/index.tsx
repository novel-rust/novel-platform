import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { AlertTriangle, CheckCircle2, Trash2 } from 'lucide-react'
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

interface ErrorReport {
  id: number
  bookId: number
  chapterId: number | null
  bookPublicId: number | null
  chapterPublicId: number | null
  bookTitle: string
  chapterTitle: string
  chapterNum: number | null
  reason: string
  status: string
  userId: number | null
  createdAt: string
}

interface ErrorReportPage {
  items: ErrorReport[]
  pagination: { page: number; pageSize: number; total: number; totalPages: number }
}

const PAGE_SIZE = 20

const STATUS_OPTIONS = [
  { value: 'all', label: '全部狀態' },
  { value: 'pending', label: '待處理' },
  { value: 'resolved', label: '已處理' },
] as const

async function fetchReports(page: number, status: string): Promise<ErrorReportPage> {
  const res = await api.get('/error-reports', {
    params: {
      page,
      pageSize: PAGE_SIZE,
      ...(status !== 'all' ? { status } : {}),
    },
  })
  return res.data
}

export function ErrorReports() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [status, setStatus] = useState('all')
  const [confirmDelete, setConfirmDelete] = useState<ErrorReport | null>(null)

  const { data, isLoading, error } = useQuery({
    queryKey: ['admin-error-reports', page, status],
    queryFn: () => fetchReports(page, status),
  })

  const statusMutation = useMutation({
    mutationFn: ({ id, next }: { id: number; next: string }) =>
      api.patch(`/error-reports/${id}`, { status: next }),
    onSuccess: (_res, variables) => {
      toast.success(variables.next === 'resolved' ? '已標記為已處理' : '已改回待處理')
      queryClient.invalidateQueries({ queryKey: ['admin-error-reports'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新狀態失敗')),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/error-reports/${id}`),
    onSuccess: () => {
      toast.success('回報已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['admin-error-reports'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除失敗')),
  })

  const reports = data?.items ?? []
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
            <AlertTriangle className='h-6 w-6' /> 錯誤回報管理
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
            {getErrorMessage(error, '載入錯誤回報失敗')}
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
            ) : reports.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>暫無錯誤回報</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID</TableHead>
                    <TableHead>書籍</TableHead>
                    <TableHead>章節</TableHead>
                    <TableHead>原因</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead>時間</TableHead>
                    <TableHead className='text-right'>操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {reports.map((item) => (
                    <TableRow key={item.id}>
                      <TableCell className='text-muted-foreground'>{item.id}</TableCell>
                      <TableCell className='max-w-[180px] truncate'>
                        {item.bookPublicId != null ? (
                          <a
                            href={`/detail/${item.bookPublicId}`}
                            target='_blank'
                            rel='noreferrer'
                            className='text-primary hover:underline'
                          >
                            {item.bookTitle}
                          </a>
                        ) : (
                          item.bookTitle
                        )}
                      </TableCell>
                      <TableCell className='max-w-[200px] truncate'>
                        {item.chapterNum != null ? `第 ${item.chapterNum} 章 ` : ''}
                        {item.chapterTitle || '—'}
                      </TableCell>
                      <TableCell className='max-w-[320px] truncate text-muted-foreground' title={item.reason}>
                        {item.reason}
                      </TableCell>
                      <TableCell>
                        {item.status === 'resolved' ? (
                          <Badge className='bg-emerald-600'>已處理</Badge>
                        ) : (
                          <Badge variant='secondary'>待處理</Badge>
                        )}
                      </TableCell>
                      <TableCell className='whitespace-nowrap text-muted-foreground'>
                        {new Date(item.createdAt).toLocaleString('zh-TW')}
                      </TableCell>
                      <TableCell>
                        <div className='flex justify-end gap-1'>
                          <Button
                            variant='ghost'
                            size='icon'
                            title={item.status === 'resolved' ? '改回待處理' : '標記已處理'}
                            disabled={statusMutation.isPending}
                            onClick={() =>
                              statusMutation.mutate({
                                id: item.id,
                                next: item.status === 'resolved' ? 'pending' : 'resolved',
                              })
                            }
                          >
                            <CheckCircle2 className='h-4 w-4 text-emerald-600' />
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
          title='確認刪除回報'
          desc='確定要刪除這筆錯誤回報嗎？此操作無法復原。'
          confirmText='刪除'
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.id)}
        />
      </Main>
    </>
  )
}
