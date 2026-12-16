import { useEffect, useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ExternalLink, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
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
import { ConfirmDialog } from '@/components/confirm-dialog'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

export interface CoverInfo {
  filename: string
  url: string
  size: number
  modified_at: string | null
  books: { id: number; title: string }[]
}

interface CoversListResponse {
  covers: CoverInfo[]
  total: number
  limit: number
  offset: number
}

type CoverFilter = 'all' | 'associated' | 'unassociated'

async function fetchCovers(
  limit: number,
  offset: number,
  filter: CoverFilter,
): Promise<CoversListResponse> {
  const res = await api.get('/covers', { params: { limit, offset, filter } })
  return res.data
}

const PAGE_SIZE_OPTIONS = [10, 25, 50, 100]

export function Covers() {
  const queryClient = useQueryClient()
  const [confirmDelete, setConfirmDelete] = useState<CoverInfo | null>(null)
  const [page, setPage] = useState(1)
  const [limit, setLimit] = useState(50)
  const [filter, setFilter] = useState<CoverFilter>('all')

  const offset = (page - 1) * limit

  const prevFilter = useRef(filter)
  const prevLimit = useRef(limit)
  useEffect(() => {
    if (prevFilter.current !== filter || prevLimit.current !== limit) {
      setPage(1)
    }
    prevFilter.current = filter
    prevLimit.current = limit
  }, [filter, limit])

  const { data, isLoading, error } = useQuery({
    queryKey: ['covers', page, limit, filter],
    queryFn: () => fetchCovers(limit, offset, filter),
  })

  const total = data?.total ?? 0
  const covers = data?.covers ?? []
  const pageCount = Math.ceil(total / limit) || 1

  const limitOptions = PAGE_SIZE_OPTIONS.map((l) => {
    return (
      <option key={l} value={l}>
        每頁 {l} 筆
      </option>
    );
  });

  const coverItems = covers.map((cover) => {
    return (
      <div key={cover.filename} className='group overflow-hidden rounded-lg border flex flex-col w-40'>
        <button
          type='button'
          className='relative block w-full cursor-pointer'
          title='點擊在新頁面開啟大圖'
          onClick={() => window.open(cover.url, '_blank', 'noopener')}
        >
          <img
            src={cover.url}
            alt={cover.filename}
            className='h-56 w-40 object-cover transition-transform group-hover:scale-105'
            loading='lazy'
            onError={(e) => {
              ;(e.target as HTMLImageElement).style.display = 'none'
            }}
          />
          <span className='absolute right-2 top-2 rounded-full bg-black/60 p-1.5 text-white opacity-0 transition-opacity group-hover:opacity-100'>
            <ExternalLink className='h-4 w-4' />
          </span>
        </button>
        <div className='p-2'>
          <p className='truncate text-xs text-muted-foreground' title={cover.filename}>
            {cover.filename}
          </p>
          <p className='text-xs text-muted-foreground'>
            {(cover.size / 1024).toFixed(1)} KB
            {cover.modified_at ? ` · ${cover.modified_at}` : ''}
          </p>
          <div className='flex items-center justify-between gap-2 mt-2'>
            {cover.books.length > 0 ? (
              <span className='flex flex-wrap gap-1'>
                {cover.books.map((b) => {
                  const title = b.title.length > 10 ? b.title.slice(0, 10) + '...' : b.title;
                  return (
                    <Badge key={b.id} variant='secondary' className='text-[10px]'>
                      《{title}》
                    </Badge>
                  );
                })}
              </span>
            ) : (
              <Badge variant='outline' className='text-[10px]'>
                無關聯
              </Badge>
            )}
            {cover.books.length === 0 && (
              <Button
                variant='ghost'
                size='icon'
                className='h-7 w-7 text-destructive'
                title='刪除封面'
                onClick={() => handleDelete(cover)}
              >
                <Trash2 className='h-4 w-4' />
              </Button>
            )}
          </div>
        </div>
      </div>
    );
  });

  const deleteMutation = useMutation({
    mutationFn: (filename: string) => api.delete(`/covers/${filename}`),
    onSuccess: () => {
      toast.success('封面已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['covers'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除失敗')),
  })

  const handleDelete = (cover: CoverInfo) => setConfirmDelete(cover)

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
          <h1 className='text-2xl font-bold tracking-tight'>封面管理</h1>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入封面失敗')}
          </div>
        )}

        {/* 篩選與分頁控制 */}
        <div className='mb-4 flex flex-wrap items-center gap-4'>
          <div className='flex items-center gap-2'>
            <span className='text-sm text-muted-foreground'>篩選：</span>
            <Button
              variant={filter === 'all' ? 'default' : 'outline'}
              size='sm'
              onClick={() => setFilter('all')}
            >
              全部
            </Button>
            <Button
              variant={filter === 'associated' ? 'default' : 'outline'}
              size='sm'
              onClick={() => setFilter('associated')}
            >
              已關聯圖片
            </Button>
            <Button
              variant={filter === 'unassociated' ? 'default' : 'outline'}
              size='sm'
              onClick={() => setFilter('unassociated')}
            >
              無關聯圖片
            </Button>
          </div>
          <div className='ml-auto flex items-center gap-2'>
            <select
              className='border rounded px-2 py-1 text-sm'
              value={limit}
              onChange={(e) => {
                setLimit(Number(e.target.value))
                setPage(1)
              }}
            >
              {limitOptions}
            </select>
          </div>
        </div>

        <Card>
          <CardHeader>
            <CardTitle>封面管理</CardTitle>
            <CardDescription>
              共 {total} 張封面（第 {page} / {pageCount} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent className='px-4 py-2'>
            {isLoading ? (
              <div className='flex flex-row gap-4 flex-wrap'>
                {[1, 2, 3, 4].map((i) => (
                  <Skeleton key={i} className='h-56 w-40' />
                ))}
              </div>
            ) : covers.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>
                暫無封面
              </p>
            ) : (
              <div className='flex flex-row gap-4 flex-wrap'>
                {coverItems}
              </div>
            )}
          </CardContent>
          <div className='px-4 py-3 border-t flex items-center justify-between text-sm'>
            <p className='text-muted-foreground'>
              第 {page} / {pageCount} 頁
            </p>
            <div className='flex items-center gap-2'>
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
                onClick={() => setPage((p) => Math.min(pageCount, p + 1))}
                disabled={page >= pageCount || isLoading}
              >
                下一頁
              </Button>
            </div>
          </div>
        </Card>
        <ConfirmDialog
          open={!!confirmDelete}
          onOpenChange={(open) => !open && setConfirmDelete(null)}
          title='確認刪除'
          desc={"確定要刪除封面 " + (confirmDelete?.filename ?? '') + " 嗎？"}
          confirmText='刪除'
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.filename)}
        />
      </Main>
    </>
  )
}
