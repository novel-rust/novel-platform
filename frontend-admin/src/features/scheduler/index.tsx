import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'
import { RefreshCw, Upload } from 'lucide-react'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Skeleton } from '@/components/ui/skeleton'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { ConfigDrawer } from '@/components/config-drawer'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

interface PendingStat {
  bookId: number
  views: number
  favs: number
  votes: number
}

interface PendingProgress {
  userId: number
  bookId: number
  chapterNum: number
  progress: number
}

interface SchedulerStatus {
  flushIntervalSecs: number
  lastFlushAt: string
  nextFlushAt: string
  pendingStatsOps: number
  pendingStatsCount: number
  pendingStats: PendingStat[]
  pendingProgressOps: number
  pendingProgressCount: number
  pendingProgress: PendingProgress[]
}

interface FlushResult {
  ok: boolean
  flushedStats: number
  flushedProgress: number
}

async function fetchSchedulerStatus(): Promise<SchedulerStatus> {
  const res = await api.get('/stats/scheduler')
  return res.data
}

function formatTime(iso: string | undefined): string {
  if (!iso) return '-'
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '-' : d.toLocaleString()
}

export function SchedulerManagement() {
  const queryClient = useQueryClient()
  const [now, setNow] = useState(() => Date.now())

  // 每秒更新，計算距下次提交的倒數
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [])

  const { data, isLoading, error } = useQuery({
    queryKey: ['scheduler'],
    queryFn: fetchSchedulerStatus,
    // 每 10 秒自動刷新，方便觀察排程狀態
    refetchInterval: 10000,
  })

  const flushMutation = useMutation({
    mutationFn: () => api.post<FlushResult>('/stats/scheduler/flush'),
    onSuccess: (res) => {
      toast.success(
        `已提交：統計 ${res.data.flushedStats} 筆、閱讀進度 ${res.data.flushedProgress} 筆`
      )
      queryClient.invalidateQueries({ queryKey: ['scheduler'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '提交失敗')),
  })

  const nextAt = data?.nextFlushAt ? new Date(data.nextFlushAt).getTime() : 0
  const remaining = nextAt > 0 ? Math.max(0, Math.round((nextAt - now) / 1000)) : 0
  const pendingTotal = (data?.pendingStatsCount ?? 0) + (data?.pendingProgressCount ?? 0)

  return (
    <>
      <Header fixed>
        <div className='ms-auto flex items-center space-x-4'>
          <ThemeSwitch />
          <ConfigDrawer />
          <ProfileDropdown />
        </div>
      </Header>
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div className='flex flex-wrap items-end justify-between gap-2'>
          <div>
            <h2 className='text-2xl font-bold tracking-tight'>提交排程管理</h2>
            <p className='text-muted-foreground'>
              檢視尚未批量提交的統計資料與會員閱讀進度，並可手動立即提交。
            </p>
          </div>
          <div className='flex items-center gap-2'>
            <Button
              variant='outline'
              size='sm'
              onClick={() =>
                queryClient.invalidateQueries({ queryKey: ['scheduler'] })
              }
              disabled={isLoading}
            >
              <RefreshCw className='mr-2 h-4 w-4' />
              重新整理
            </Button>
            <Button
              size='sm'
              onClick={() => flushMutation.mutate()}
              disabled={flushMutation.isPending || pendingTotal === 0}
            >
              <Upload className='mr-2 h-4 w-4' />
              {flushMutation.isPending ? '提交中…' : '手動提交'}
            </Button>
          </div>
        </div>

        {error && (
          <div className='text-red-500 text-sm'>
            {getErrorMessage(error, '載入失敗')}
          </div>
        )}

        <div className='grid gap-4 md:grid-cols-2 lg:grid-cols-4'>
          <Card>
            <CardHeader className='pb-2'>
              <CardDescription>下次提交時間</CardDescription>
            </CardHeader>
            <CardContent>
              <div className='text-lg font-semibold'>
                {isLoading ? '—' : formatTime(data?.nextFlushAt)}
              </div>
              <p className='text-muted-foreground text-xs'>
                {data ? `約 ${remaining} 秒後` : ''}
              </p>
            </CardContent>
          </Card>
          <Card>
            <CardHeader className='pb-2'>
              <CardDescription>上次提交時間</CardDescription>
            </CardHeader>
            <CardContent>
              <div className='text-lg font-semibold'>
                {isLoading ? '—' : formatTime(data?.lastFlushAt)}
              </div>
              <p className='text-muted-foreground text-xs'>
                提交間隔 {data?.flushIntervalSecs ?? 120} 秒
              </p>
            </CardContent>
          </Card>
          <Card>
            <CardHeader className='pb-2'>
              <CardDescription>待提交統計數據</CardDescription>
            </CardHeader>
            <CardContent>
              <div className='text-lg font-semibold'>
                {data?.pendingStatsCount ?? 0} 本書
              </div>
              <p className='text-muted-foreground text-xs'>
                累計 {data?.pendingStatsOps ?? 0} 次操作
              </p>
            </CardContent>
          </Card>
          <Card>
            <CardHeader className='pb-2'>
              <CardDescription>待提交閱讀進度</CardDescription>
            </CardHeader>
            <CardContent>
              <div className='text-lg font-semibold'>
                {data?.pendingProgressCount ?? 0} 筆
              </div>
              <p className='text-muted-foreground text-xs'>
                累計 {data?.pendingProgressOps ?? 0} 次操作
              </p>
            </CardContent>
          </Card>
        </div>

        <Card>
          <CardHeader>
            <CardTitle>待提交統計數據</CardTitle>
            <CardDescription>
              尚未落盤的書籍點擊／收藏／推薦增量（已按 book_id 合併）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} className='h-10 w-full' />
                ))}
              </div>
            ) : (data?.pendingStats.length ?? 0) === 0 ? (
              <p className='text-muted-foreground py-4 text-center text-sm'>
                目前沒有待提交的統計數據
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead className='w-[140px]'>書籍 ID</TableHead>
                    <TableHead className='text-right'>點擊數 (+)</TableHead>
                    <TableHead className='text-right'>收藏數 (+/-)</TableHead>
                    <TableHead className='text-right'>推薦數 (+)</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data?.pendingStats.map((s) => (
                    <TableRow key={s.bookId}>
                      <TableCell className='font-mono text-sm'>{s.bookId}</TableCell>
                      <TableCell className='text-right font-mono'>
                        {s.views}
                      </TableCell>
                      <TableCell className='text-right font-mono'>
                        {s.favs}
                      </TableCell>
                      <TableCell className='text-right font-mono'>
                        {s.votes}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>待提交閱讀進度</CardTitle>
            <CardDescription>
              尚未落盤的會員閱讀進度（同一會員同一本書只保留最新值）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} className='h-10 w-full' />
                ))}
              </div>
            ) : (data?.pendingProgress.length ?? 0) === 0 ? (
              <p className='text-muted-foreground py-4 text-center text-sm'>
                目前沒有待提交的閱讀進度
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead className='w-[140px]'>會員 ID</TableHead>
                    <TableHead className='w-[140px]'>書籍 ID</TableHead>
                    <TableHead className='text-right'>章節號</TableHead>
                    <TableHead className='text-right'>進度 (%)</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data?.pendingProgress.map((p) => (
                    <TableRow key={`${p.userId}:${p.bookId}`}>
                      <TableCell className='font-mono text-sm'>
                        {p.userId}
                      </TableCell>
                      <TableCell className='font-mono text-sm'>
                        {p.bookId}
                      </TableCell>
                      <TableCell className='text-right font-mono'>
                        {p.chapterNum}
                      </TableCell>
                      <TableCell className='text-right font-mono'>
                        {p.progress}%
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      </Main>
    </>
  )
}
