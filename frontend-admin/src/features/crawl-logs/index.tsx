import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { RefreshCw, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { ConfirmDialog } from '@/components/confirm-dialog'
import api, { getErrorMessage } from '@/lib/api'

interface CrawlLogItem {
  id: number
  crawl_book_id: number
  book_id: number
  book_title: string
  chapter_num: number
  chapter_title: string | null
  status: string
  error_message: string | null
  crawled_at: string
}

interface CrawlConfigOption {
  crawl_book_id: number
  book_title: string
  source_name: string
}

interface LogsResponse {
  items: CrawlLogItem[]
  total: number
  limit: number
  offset: number
}

const PAGE_SIZE = 50
const ALL_CONFIGS = '__all__'

async function fetchConfigs(): Promise<CrawlConfigOption[]> {
  const res = await api.get('/admin/crawl/books', {
    params: { is_enabled: false },
  })
  return res.data
}

async function fetchLogs(params: {
  crawlBookId: string
  status: string
  page: number
}): Promise<LogsResponse> {
  const offset = (params.page - 1) * PAGE_SIZE
  const res = await api.get('/admin/crawl/logs', {
    params: {
      crawl_book_id:
        params.crawlBookId === ALL_CONFIGS ? undefined : params.crawlBookId,
      status: params.status === 'all' ? undefined : params.status,
      limit: PAGE_SIZE,
      offset,
    },
  })
  return res.data
}

function statusBadge(status: string) {
  if (status === 'success') return <Badge>成功</Badge>
  if (status === 'failed')
    return <Badge variant='destructive'>失敗</Badge>
  if (status === 'skipped')
    return <Badge variant='secondary'>跳過（已有正文）</Badge>
  return <Badge variant='secondary'>{status}</Badge>
}

export function CrawlLogs() {
  const queryClient = useQueryClient()
  const [crawlBookId, setCrawlBookId] = useState<string>(ALL_CONFIGS)
  const [status, setStatus] = useState('all')
  const [page, setPage] = useState(1)
  const [clearTarget, setClearTarget] = useState<'all' | number | null>(null)

  const { data: configs = [] } = useQuery({
    queryKey: ['crawl-logs-configs'],
    queryFn: fetchConfigs,
  })

  const { data, isLoading, error, refetch, isFetching } = useQuery({
    queryKey: ['crawl-logs', crawlBookId, status, page],
    queryFn: () => fetchLogs({ crawlBookId, status, page }),
  })

  const logs = data?.items ?? []
  const total = data?.total ?? 0
  const pageCount = Math.ceil(total / PAGE_SIZE) || 1

  const clearMutation = useMutation({
    mutationFn: (target: 'all' | number) =>
      api.delete('/admin/crawl/logs', {
        params: target === 'all' ? {} : { crawl_book_id: target },
      }),
    onSuccess: (res) => {
      toast.success(`已清除 ${res.data.deleted ?? 0} 筆日誌`)
      setClearTarget(null)
      setPage(1)
      queryClient.invalidateQueries({ queryKey: ['crawl-logs'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '清除日誌失敗')),
  })

  const selectedConfigName = () => {
    const c = configs.find((x) => String(x.crawl_book_id) === crawlBookId)
    return c ? `${c.book_title}（${c.source_name}）` : '此配置'
  }

  return (
    <div className='p-6'>
      <div className='mb-6 flex flex-wrap items-center justify-between gap-3'>
        <div>
          <h1 className='text-2xl font-bold'>爬取日誌</h1>
          <p className='text-muted-foreground'>
            查看與管理各爬取配置的執行記錄
          </p>
        </div>
        <div className='flex flex-wrap items-center gap-2'>
          <Button
            variant='outline'
            size='sm'
            onClick={() => refetch()}
            disabled={isFetching}
            title='重新整理'
          >
            <RefreshCw
              size={16}
              strokeWidth={2.5}
              className={isFetching ? 'animate-spin' : ''}
            />
          </Button>
          <Button
            variant='destructive'
            size='sm'
            onClick={() => setClearTarget('all')}
            disabled={total === 0}
          >
            <Trash2 size={16} strokeWidth={2.5} />
            清除全部
          </Button>
        </div>
      </div>

      <div className='mb-4 flex flex-wrap items-center gap-3'>
        <div className='flex items-center gap-2'>
          <span className='text-sm text-muted-foreground'>配置</span>
          <Select
            value={crawlBookId}
            onValueChange={(v) => {
              setCrawlBookId(v)
              setPage(1)
            }}
          >
            <SelectTrigger className='w-[280px]'>
              <SelectValue placeholder='全部配置' />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL_CONFIGS}>全部配置</SelectItem>
              {configs.map((c) => (
                <SelectItem
                  key={c.crawl_book_id}
                  value={String(c.crawl_book_id)}
                >
                  {c.book_title}（{c.source_name}）
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className='flex items-center gap-2'>
          <span className='text-sm text-muted-foreground'>狀態</span>
          <Select
            value={status}
            onValueChange={(v) => {
              setStatus(v)
              setPage(1)
            }}
          >
            <SelectTrigger className='w-[140px]'>
              <SelectValue placeholder='全部狀態' />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value='all'>全部狀態</SelectItem>
              <SelectItem value='success'>成功</SelectItem>
              <SelectItem value='failed'>失敗</SelectItem>
            </SelectContent>
          </Select>
        </div>
        {crawlBookId !== ALL_CONFIGS && (
          <Button
            variant='outline'
            size='sm'
            onClick={() => setClearTarget(Number(crawlBookId))}
          >
            <Trash2 size={16} strokeWidth={2.5} />
            清除此配置日誌
          </Button>
        )}
        <span className='ml-auto text-sm text-muted-foreground'>
          共 {total} 筆
        </span>
      </div>

      {error && (
        <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
          {getErrorMessage(error, '載入日誌失敗')}
        </div>
      )}

      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>時間</TableHead>
            <TableHead>書籍</TableHead>
            <TableHead>配置 ID</TableHead>
            <TableHead className='text-center'>章節號</TableHead>
            <TableHead>章節標題</TableHead>
            <TableHead>狀態</TableHead>
            <TableHead>錯誤訊息</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {isLoading ? (
            <TableRow>
              <TableCell
                colSpan={7}
                className='py-8 text-center text-muted-foreground'
              >
                載入中…
              </TableCell>
            </TableRow>
          ) : logs.length === 0 ? (
            <TableRow>
              <TableCell
                colSpan={7}
                className='py-12 text-center text-muted-foreground'
              >
                暫無日誌
              </TableCell>
            </TableRow>
          ) : (
            logs.map((log) => (
              <TableRow key={log.id}>
                <TableCell className='whitespace-nowrap text-xs text-muted-foreground'>
                  {log.crawled_at}
                </TableCell>
                <TableCell className='font-medium'>{log.book_title}</TableCell>
                <TableCell className='text-muted-foreground'>
                  {log.crawl_book_id}
                </TableCell>
                <TableCell className='text-center'>{log.chapter_num}</TableCell>
                <TableCell className='text-sm'>
                  {log.chapter_title ?? '—'}
                </TableCell>
                <TableCell>{statusBadge(log.status)}</TableCell>
                <TableCell className='max-w-[280px] break-all text-xs text-destructive'>
                  {log.error_message ?? '—'}
                </TableCell>
              </TableRow>
            ))
          )}
        </TableBody>
      </Table>

      <div className='mt-4 flex items-center justify-between text-sm'>
        <p className='text-muted-foreground'>
          第 {page} / {pageCount} 頁（共 {total} 筆）
        </p>
        <div className='flex items-center gap-2'>
          <Button
            variant='outline'
            size='sm'
            onClick={() => setPage((p) => Math.max(1, p - 1))}
            disabled={page <= 1 || isFetching}
          >
            上一頁
          </Button>
          <Button
            variant='outline'
            size='sm'
            onClick={() => setPage((p) => Math.min(pageCount, p + 1))}
            disabled={page >= pageCount || isFetching}
          >
            下一頁
          </Button>
        </div>
      </div>

      <ConfirmDialog
        open={clearTarget !== null}
        onOpenChange={(open) => !open && setClearTarget(null)}
        title='確認清除日誌'
        desc={
          clearTarget === 'all'
            ? '確定要清除全部爬取日誌嗎？此操作無法復原。'
            : `確定要清除「${selectedConfigName()}」的所有爬取日誌嗎？此操作無法復原。`
        }
        confirmText='清除'
        destructive
        isLoading={clearMutation.isPending}
        handleConfirm={() => {
          if (clearTarget !== null) clearMutation.mutate(clearTarget)
        }}
      />
    </div>
  )
}
