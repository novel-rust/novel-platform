import { useState } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'
import { Eye, EyeOff, FileText, Pencil, Plus, RefreshCw, Search, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Badge } from '@/components/ui/badge'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import { ConfigDrawer } from '@/components/config-drawer'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

export interface Book {
  id: number
  title: string
  author: string
  cover: string | null
  description: string | null
  status: string
  /// 是否隱藏（true = 前台不顯示）
  is_hidden: boolean
  /// 是否為 18+ 內容（true = 前台封面需遮罩）
  is_adult: boolean
  /// 是否標記為經典（前台「緋色經典」）
  is_classic: boolean
  word_count: number
  /// 所有章節的加權平均成人內容佔比
  adult_ratio_avg: number
  created_at: string
  updated_at: string
}

async function fetchBooks(page: number, keyword: string): Promise<Book[]> {
  const pageSize = 20
  const offset = (page - 1) * pageSize
  if (keyword.trim()) {
    const res = await api.get('/search', { params: { q: keyword.trim(), limit: 100 } })
    return res.data
  }
  const res = await api.get('/books', { params: { limit: pageSize, offset } })
  return res.data
}

export function Books() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [confirmDelete, setConfirmDelete] = useState<Book | null>(null)
  const [keyword, setKeyword] = useState('')
  const pageSize = 20

  const { data: books = [], isLoading, error } = useQuery({
    queryKey: ['books', page, keyword],
    queryFn: () => fetchBooks(page, keyword),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/books/${id}`),
    onSuccess: () => {
      toast.success('書籍已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除失敗')),
  })

  const toggleMutation = useMutation({
    mutationFn: ({ id, status }: { id: number; status: string }) =>
      api.put(`/books/${id}`, { status }),
    onSuccess: () => {
      toast.success('狀態已更新')
      queryClient.invalidateQueries({ queryKey: ['books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '切換狀態失敗')),
  })

  const hideMutation = useMutation({
    mutationFn: ({ id, is_hidden }: { id: number; is_hidden: boolean }) =>
      api.put(`/books/${id}`, { is_hidden }),
    onSuccess: (_data, variables) => {
      toast.success(variables.is_hidden ? '書籍已隱藏' : '書籍已顯示')
      queryClient.invalidateQueries({ queryKey: ['books'] })
      queryClient.invalidateQueries({ queryKey: ['book'] })
      queryClient.invalidateQueries({ queryKey: ['chapters'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '切換隱藏狀態失敗')),
  })

  const adultMutation = useMutation({
    mutationFn: ({ id, is_adult }: { id: number; is_adult: boolean }) =>
      api.put(`/books/${id}`, { is_adult }),
    onSuccess: (_data, variables) => {
      toast.success(variables.is_adult ? '已標記為 18+ 內容' : '已取消 18+ 內容')
      queryClient.invalidateQueries({ queryKey: ['books'] })
      queryClient.invalidateQueries({ queryKey: ['book'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '切換 18+ 內容失敗')),
  })

  const classicMutation = useMutation({
    mutationFn: ({ id, is_classic }: { id: number; is_classic: boolean }) =>
      api.put(`/books/${id}`, { is_classic }),
    onSuccess: (_data, variables) => {
      toast.success(variables.is_classic ? '已加入緋色經典' : '已移出緋色經典')
      queryClient.invalidateQueries({ queryKey: ['books'] })
      queryClient.invalidateQueries({ queryKey: ['book'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '切換經典狀態失敗')),
  })

  const recalcAdultMutation = useMutation({
    mutationFn: (id: number) =>
      api.post(`/books/${id}/recalculate-adult-ratio`),
    onSuccess: (res) => {
      toast.success(
        `已重新統計 ${res.data?.updated ?? 0} 章，書籍平均 ${res.data?.adult_ratio_avg ?? 0}%`
      )
      queryClient.invalidateQueries({ queryKey: ['books'] })
      queryClient.invalidateQueries({ queryKey: ['book'] })
      queryClient.invalidateQueries({ queryKey: ['chapters'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '重新統計失敗')),
  })

  const handleDelete = (book: Book) => setConfirmDelete(book)

  const handleToggleStatus = (book: Book) => {
    const newStatus = book.status === 'completed' ? 'ongoing' : 'completed'
    toggleMutation.mutate({ id: book.id, status: newStatus })
  }

  const handleToggleHidden = (book: Book) => {
    hideMutation.mutate({ id: book.id, is_hidden: !book.is_hidden })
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
          <h1 className='text-2xl font-bold tracking-tight'>書籍管理</h1>
          <Link to='/books/create'>
            <Button>
              <Plus className='mr-2 h-4 w-4' /> 新增書籍
            </Button>
          </Link>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入書籍失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <form
              className='flex gap-2'
              onSubmit={(e) => {
                e.preventDefault()
                setPage(1)
              }}
            >
              <div className='relative flex-1'>
                <Search className='absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground' />
                <Input
                  value={keyword}
                  onChange={(e) => setKeyword(e.target.value)}
                  placeholder='搜尋書名或作者...'
                  className='pl-10'
                />
              </div>
              <Button type='submit'>搜尋</Button>
            </form>
            <CardDescription>共 {books.length} 筆（第 {page} 頁）</CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3, 4, 5].map((i) => (
                  <Skeleton key={i} className='h-12 w-full' />
                ))}
              </div>
            ) : books.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>暫無書籍資料</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID</TableHead>
                    <TableHead>書名</TableHead>
                    <TableHead>作者</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead>字數</TableHead>
                    <TableHead className='text-center'>成人內容</TableHead>
                    <TableHead className='text-center'>18+ 遮罩</TableHead>
                    <TableHead className='text-center'>經典</TableHead>
                    <TableHead>更新時間</TableHead>
                    <TableHead className='text-right'>操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {books.map((book) => (
                    <TableRow key={book.id}>
                      <TableCell className='text-muted-foreground'>{book.id}</TableCell>
                      <TableCell className='font-medium'>
                        <span
                          className={
                            book.is_hidden
                              ? 'text-muted-foreground line-through'
                              : undefined
                          }
                        >
                          {book.title}
                        </span>
                        {book.is_hidden && (
                          <Badge variant='outline' className='ml-2'>
                            已隱藏
                          </Badge>
                        )}
                      </TableCell>
                      <TableCell>{book.author}</TableCell>
                      <TableCell>
                        <button onClick={() => handleToggleStatus(book)} title='點擊切換狀態'>
                          <Badge variant={book.status === 'completed' ? 'default' : 'secondary'}>
                            {book.status === 'completed' ? '已完結' : '連載中'}
                          </Badge>
                        </button>
                      </TableCell>
                      <TableCell className='text-muted-foreground'>
                        {(book.word_count / 10000).toFixed(1)} 萬字
                      </TableCell>
                      <TableCell className='text-center text-xs'>
                        <span
                          className={
                            book.adult_ratio_avg > 0
                              ? 'font-medium text-destructive'
                              : 'text-muted-foreground'
                          }
                        >
                          {book.adult_ratio_avg}%
                        </span>
                      </TableCell>
                      <TableCell className='text-center'>
                        <Switch
                          checked={book.is_adult}
                          onCheckedChange={(checked) =>
                            adultMutation.mutate({ id: book.id, is_adult: checked })
                          }
                          disabled={adultMutation.isPending}
                          aria-label='18+ 內容封面遮罩'
                          title={book.is_adult ? '點擊關閉 18+ 遮罩' : '點擊開啟 18+ 遮罩'}
                        />
                      </TableCell>
                      <TableCell className='text-center'>
                        <Switch
                          checked={book.is_classic}
                          onCheckedChange={(checked) =>
                            classicMutation.mutate({ id: book.id, is_classic: checked })
                          }
                          disabled={classicMutation.isPending}
                          aria-label='緋色經典'
                          title={book.is_classic ? '點擊移出緋色經典' : '點擊加入緋色經典'}
                        />
                      </TableCell>
                      <TableCell className='text-muted-foreground'>{book.updated_at}</TableCell>
                      <TableCell>
                        <div className='flex justify-end gap-2'>
                          <Link
                            to='/chapters'
                            search={{ book_id: book.id }}
                            title='管理本書章節'
                          >
                            <Button variant='ghost' size='icon'>
                              <FileText className='h-4 w-4' />
                            </Button>
                          </Link>
                          <Button
                            variant='ghost'
                            size='icon'
                            onClick={() => handleToggleHidden(book)}
                            title={book.is_hidden ? '顯示' : '隱藏'}
                            disabled={hideMutation.isPending}
                          >
                            {book.is_hidden ? (
                              <Eye className='h-4 w-4' />
                            ) : (
                              <EyeOff className='h-4 w-4' />
                            )}
                          </Button>
                          <Button
                            variant='ghost'
                            size='icon'
                            onClick={() => recalcAdultMutation.mutate(book.id)}
                            title='重新統計成人內容'
                            disabled={recalcAdultMutation.isPending}
                          >
                            <RefreshCw className='h-4 w-4' />
                          </Button>
                          <Link to='/books/$id/edit' params={{ id: String(book.id) }}>
                            <Button variant='ghost' size='icon'>
                              <Pencil className='h-4 w-4' />
                            </Button>
                          </Link>
                          <Button
                            variant='ghost'
                            size='icon'
                            onClick={() => handleDelete(book)}
                            className='text-destructive'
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
                  disabled={books.length < pageSize || isLoading}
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
          title='確認刪除'
          desc={`確定要刪除《${confirmDelete?.title ?? ''}》嗎？此操作無法復原。`}
          confirmText='刪除'
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.id)}
        />
      </Main>
    </>
  )
}

