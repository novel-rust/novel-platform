import React, { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'
import {
  Plus,
  RefreshCw,
  Play,
  Gauge,
  RotateCcw,
  Trash2,
  Wifi,
  WifiOff,
  ShieldOff,
  ShieldCheck,
} from 'lucide-react'

import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { BookCombobox } from '@/components/book-combobox'
import api, { getErrorMessage } from '@/lib/api'
import { cn } from '@/lib/utils'

const PAGE_SIZE = 50

interface CrawlTaskItem {
  id: number
  book_id: number
  chapter_index: number
  target_url: string
  content_selector: string
  crawl_book_id: number | null
  use_sidecar: boolean
  via_sidecar: boolean
  status: 'queued' | 'running' | 'success' | 'failed'
  /** list = 章節列表任務；chapter = 章節內容任務 */
  task_type: 'list' | 'chapter'
  error_message: string | null
  created_at: string
  started_at: string | null
  finished_at: string | null
}

interface TasksResponse {
  items: CrawlTaskItem[]
  total: number
  limit: number
  offset: number
}

interface SidecarHealth {
  url: string
  enabled: boolean
  healthy: boolean
  circuit_open: boolean
  consecutive_failures: number
  failure_threshold: number
  cooldown_secs: number
  last_seen_at: string | null
  last_render_ok_at: string | null
  last_failure_at: string | null
  last_error: string | null
  total_successes: number
  total_failures: number
  fast_path_failures: number
}

/// Sidecar 代理設定
interface SidecarProxyConfig {
  url: string | null
  enabled: boolean
}

interface CreateTaskForm {
  book_id: number
  chapter_index: number
  target_url: string
  content_selector: string
  use_sidecar: boolean
}

/// 章節列表任務（兩階段：先抓清單 → 再逐章抓內容）
interface ListTaskForm {
  book_id: number
  list_url: string
  list_selector: string
  content_selector: string
  title_selector: string
  use_sidecar: boolean
  /// 指定起始章節（省略 = 依爬取配置與既有進度）
  start_chapter_num?: number
  /// 是否覆寫已有正文（預設 false：跳過）
  overwrite: boolean
}

type TaskMode = 'chapter' | 'list'

const emptyForm: CreateTaskForm = {
  book_id: 0,
  chapter_index: 1,
  target_url: '',
  content_selector: '#content',
  use_sidecar: false,
}

const emptyListForm: ListTaskForm = {
  book_id: 0,
  list_url: '',
  list_selector: '.mulu_list li a',
  content_selector: '.j_readContent',
  title_selector: '',
  use_sidecar: false,
  start_chapter_num: undefined,
  overwrite: false,
}

function statusBadge(status: CrawlTaskItem['status']) {
  switch (status) {
    case 'queued':
      return <Badge variant='secondary'>排隊中</Badge>
    case 'running':
      return (
        <Badge className='animate-pulse bg-blue-600 text-white'>執行中</Badge>
      )
    case 'success':
      return <Badge className='bg-emerald-600 text-white'>已完成</Badge>
    case 'failed':
      return <Badge variant='destructive'>失敗</Badge>
    default:
      return <Badge variant='outline'>{status}</Badge>
  }
}

export function CrawlTasks() {
  const queryClient = useQueryClient()

  const [status, setStatus] = useState('all')
  const [page, setPage] = useState(1)
  const [open, setOpen] = useState(false)
  const [bookTitle, setBookTitle] = useState('')
  const [taskMode, setTaskMode] = useState<TaskMode>('chapter')
  const [form, setForm] = useState<CreateTaskForm>(emptyForm)
  const [listForm, setListForm] = useState<ListTaskForm>(emptyListForm)
  const [circuitTarget, setCircuitTarget] = useState<boolean | null>(null)
  const [clearTasksOpen, setClearTasksOpen] = useState(false)
  const [proxyUrlInput, setProxyUrlInput] = useState('')
  const [concurrencyInput, setConcurrencyInput] = useState('')

  // 自動排程器狀態與開關
  interface SchedulerStatus {
    enabled: boolean
    scan_interval_secs: number
    last_scan_at: string | null
    due_count: number
  }

  const {
    data: schedulerStatus,
    refetch: refetchScheduler,
  } = useQuery<SchedulerStatus>({
    queryKey: ['crawl-scheduler-status'],
    queryFn: async () => {
      const res = await api.get('/admin/crawl/scheduler/status')
      return res.data as SchedulerStatus
    },
    refetchInterval: 10_000,
    refetchIntervalInBackground: true,
  })

  const toggleSchedulerMutation = useMutation({
    mutationFn: (enabled: boolean) =>
      api.put('/admin/crawl/scheduler/toggle', { enabled }),
    onSuccess: () => {
      toast.success(
        schedulerStatus?.enabled
          ? '自動排程已關閉'
          : '自動排程已啟用'
      )
      refetchScheduler()
      queryClient.invalidateQueries({ queryKey: ['crawl-scheduler-status'] })
    },
    onError: (err) =>
      toast.error(getErrorMessage(err, '切換自動排程失敗')),
  })

  // 爬取並發數
  interface ConcurrencyConfig {
    concurrency: number
    min: number
    max: number
  }

  const {
    data: concurrencyConfig,
    refetch: refetchConcurrency,
  } = useQuery<ConcurrencyConfig>({
    queryKey: ['crawl-concurrency'],
    queryFn: async () => {
      const res = await api.get('/admin/crawl/concurrency')
      return res.data as ConcurrencyConfig
    },
  })

  const updateConcurrencyMutation = useMutation({
    mutationFn: (concurrency: number) =>
      api.put('/admin/crawl/concurrency', { concurrency }),
    onSuccess: (res) => {
      toast.success(`爬取並發數已更新為 ${res.data?.concurrency ?? ''}`)
      setConcurrencyInput('')
      refetchConcurrency()
      queryClient.invalidateQueries({ queryKey: ['crawl-concurrency'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新並發數失敗')),
  })

  // Sidecar 代理設定
  const {
    data: proxyStatus,
    refetch: refetchProxy,
  } = useQuery<SidecarProxyConfig>({
    queryKey: ['crawl-sidecar-proxy'],
    queryFn: async () => {
      const res = await api.get('/admin/crawl/sidecar/proxy')
      return res.data as SidecarProxyConfig
    },
    refetchInterval: 10_000,
    refetchIntervalInBackground: true,
  })

  const toggleProxyMutation = useMutation({
    mutationFn: (body: { url: string | null; enabled: boolean }) =>
      api.put('/admin/crawl/sidecar/proxy', body),
    onSuccess: (_, variables) => {
      toast.success(
        variables.enabled ? 'Sidecar 代理已啟用' : 'Sidecar 代理已停用'
      )
      // 重新抓取後，同步輸入框
      refetchProxy().then(() => {
        // refetch 會觸發 useEffect 同步 proxyUrlInput
      })
      queryClient.invalidateQueries({ queryKey: ['crawl-sidecar-proxy'] })
    },
    onError: (err) =>
      toast.error(getErrorMessage(err, '切換 Sidecar 代理失敗')),
  })

  const toggleProxy = (enabled: boolean) => {
    toggleProxyMutation.mutate({
      enabled,
      url: enabled ? proxyUrlInput : null,
    })
  }

  // 當後端回傳新的 proxy URL 時，同步到本地輸入框
  React.useEffect(() => {
    if (proxyStatus?.url) {
      setProxyUrlInput(proxyStatus.url)
    }
  }, [proxyStatus?.url])

  const offset = (page - 1) * PAGE_SIZE

  const {
    data: health,
    isLoading: healthLoading,
    error: healthError,
  } = useQuery({
    queryKey: ['crawl-sidecar-health'],
    queryFn: async () => {
      const res = await api.get('/admin/crawl/sidecar/health')
      return res.data as SidecarHealth
    },
    refetchInterval: 10_000,
    refetchIntervalInBackground: true,
  })

  const {
    data,
    isLoading,
    error,
    refetch,
    isFetching,
  } = useQuery({
    queryKey: ['crawl-tasks', status, page],
    queryFn: async () => {
      const res = await api.get('/admin/crawl/tasks', {
        params: {
          status: status === 'all' ? undefined : status,
          limit: PAGE_SIZE,
          offset,
        },
      })
      return res.data as TasksResponse
    },
    refetchInterval: 5_000,
    refetchIntervalInBackground: true,
  })

  const tasks = data?.items ?? []
  const total = data?.total ?? 0
  const pageCount = Math.ceil(total / PAGE_SIZE) || 1

  const createMutation = useMutation({
    mutationFn: (body: CreateTaskForm | ListTaskForm) =>
      taskMode === 'list'
        ? api.post('/admin/crawl/list', body)
        : api.post('/admin/crawl', body),
    onSuccess: (res) => {
      toast.success(`爬蟲任務已提交（#${res.data?.task_id ?? '—'}）`)
      setOpen(false)
      setForm(emptyForm)
      setListForm(emptyListForm)
      setBookTitle('')
      setPage(1)
      queryClient.invalidateQueries({ queryKey: ['crawl-tasks'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '提交爬蟲任務失敗')),
  })

  const circuitMutation = useMutation({
    mutationFn: (enabled: boolean) =>
      api.put('/admin/crawl/sidecar/circuit', { enabled }),
    onSuccess: (_res, enabled) => {
      toast.success(enabled ? 'Sidecar Slow Path 已啟用' : 'Sidecar Slow Path 已熔斷')
      setCircuitTarget(null)
      queryClient.invalidateQueries({ queryKey: ['crawl-sidecar-health'] })
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, '切換熔斷開關失敗'))
      setCircuitTarget(null)
    },
  })

  const clearTasksMutation = useMutation({
    mutationFn: () => api.delete('/admin/crawl/tasks'),
    onSuccess: (res) => {
      toast.success(`已清除 ${res.data?.deleted ?? 0} 筆已完成／失敗任務`)
      setClearTasksOpen(false)
      setPage(1)
      queryClient.invalidateQueries({ queryKey: ['crawl-tasks'] })
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, '清除任務失敗'))
      setClearTasksOpen(false)
    },
  })

  const retryTaskMutation = useMutation({
    mutationFn: (id: number) => api.post(`/admin/crawl/tasks/${id}/retry`),
    onSuccess: (_res, id) => {
      toast.success(`任務 #${id} 已重新排入佇列`)
      queryClient.invalidateQueries({ queryKey: ['crawl-tasks'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '重試任務失敗')),
  })

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    if (taskMode === 'list') {
      if (!listForm.book_id) {
        toast.error('請先選擇書籍')
        return
      }
      createMutation.mutate(listForm)
      return
    }
    if (!form.book_id) {
      toast.error('請先選擇書籍')
      return
    }
    createMutation.mutate(form)
  }

  return (
    <div className='p-6'>
      <div className='mb-6 flex flex-wrap items-center justify-between gap-3'>
        <div>
          <h1 className='text-2xl font-bold'>爬蟲任務</h1>
          <p className='text-muted-foreground'>
            提交單章任務並追蹤 Fast Path / Sidecar Slow Path 執行狀態
          </p>
        </div>
        <div className='flex items-center gap-2'>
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
            variant='outline'
            size='sm'
            onClick={() => setClearTasksOpen(true)}
            disabled={clearTasksMutation.isPending}
            title='清除已完成／失敗任務'
          >
            <Trash2 size={16} strokeWidth={2.5} />
            清除任務
          </Button>
          <Button
            size='sm'
            onClick={() => {
              setForm(emptyForm)
              setListForm(emptyListForm)
              setBookTitle('')
              setOpen(true)
            }}
          >
            <Plus size={16} strokeWidth={2.5} />
            新增任務
          </Button>
        </div>
      </div>

      {/* 自動排程器開關卡片 */}
      <div className='mb-4 rounded-md border p-4 flex items-center justify-between gap-4'>
        <div className='flex items-center gap-3'>
          {schedulerStatus?.enabled ? (
            <Wifi size={24} className='text-emerald-500' />
          ) : (
            <WifiOff size={24} className='text-muted-foreground' />
          )}
          <div>
            <h2 className='text-sm font-semibold'>自動排程（Scheduler）</h2>
            <p className='text-xs text-muted-foreground'>
              {schedulerStatus?.enabled
                ? `已啟用，每 60 秒檢查到期書籍；一次派發全部待爬章節，最多 ${concurrencyConfig?.concurrency ?? 8} 併發`
                : '已關閉，僅支援手動觸發'}
            </p>
          </div>
        </div>
        <div className='flex items-center gap-2'>
          <Switch
            checked={schedulerStatus?.enabled ?? false}
            disabled={toggleSchedulerMutation.isPending}
            onCheckedChange={(enabled) =>
              toggleSchedulerMutation.mutate(enabled)
            }
          />
          {toggleSchedulerMutation.isPending && (
            <span className='text-xs text-muted-foreground'>切換中…</span>
          )}
        </div>
      </div>

      {/* 爬取並發數 */}
      <div className='mb-4 rounded-md border p-4 flex items-center justify-between gap-4'>
        <div className='flex items-center gap-3'>
          <Gauge size={24} className='text-muted-foreground' />
          <div>
            <h2 className='text-sm font-semibold'>爬取並發數</h2>
            <p className='text-xs text-muted-foreground'>
              同時執行的章節任務上限（
              {concurrencyConfig?.min ?? 1}–{concurrencyConfig?.max ?? 32}），
              目前為 {concurrencyConfig?.concurrency ?? '—'}
            </p>
          </div>
        </div>
        <div className='flex items-center gap-2'>
          <Input
            type='number'
            min={concurrencyConfig?.min ?? 1}
            max={concurrencyConfig?.max ?? 32}
            value={
              concurrencyInput !== ''
                ? concurrencyInput
                : String(concurrencyConfig?.concurrency ?? '')
            }
            onChange={(e) => setConcurrencyInput(e.target.value)}
            className='w-24'
          />
          <Button
            size='sm'
            onClick={() =>
              updateConcurrencyMutation.mutate(
                Number(
                  concurrencyInput ||
                    concurrencyConfig?.concurrency ||
                    8
                )
              )
            }
            disabled={updateConcurrencyMutation.isPending}
          >
            套用
          </Button>
        </div>
      </div>

      {/* Sidecar 代理設定 */}
      <div className='mb-4 rounded-md border p-4 flex items-center justify-between gap-4'>
        <div className='flex items-center gap-3'>
          {proxyStatus?.enabled ? (
            <Wifi size={24} className='text-emerald-500' />
          ) : (
            <WifiOff size={24} className='text-muted-foreground' />
          )}
          <div>
            <h2 className='text-sm font-semibold'>Sidecar 代理</h2>
            <p className='text-xs text-muted-foreground'>
              {proxyStatus?.enabled
                ? `啟用，代理：${proxyStatus?.url || '—'}`
                : '已停用，直連來源網站'}
            </p>
          </div>
        </div>
        <div className='flex items-center gap-4 w-full max-w-xs'>
          <div className='flex items-center gap-2 w-auto'>
            <Switch
              checked={proxyStatus?.enabled ?? false}
              disabled={toggleProxyMutation.isPending}
              onCheckedChange={(enabled) =>
                toggleProxy(enabled)}
            />
            <Label className='text-sm whitespace-nowrap'>啟用代理</Label>
            {toggleProxyMutation.isPending && (
              <span className='text-xs text-muted-foreground'>切換中…</span>
            )}
          </div>
          <div className='flex items-center gap-2 w-full'>
            <Label className='text-sm whitespace-nowrap'>代理 URL</Label>
            <Input
              value={proxyUrlInput}
              onChange={(e) => setProxyUrlInput(e.target.value)}
              placeholder='http://user:pass@host:port'
              disabled={!(proxyStatus?.enabled ?? false) ||
                toggleProxyMutation.isPending}
            />
          </div>
        </div>
      </div>

      {/* Sidecar 狀態與一鍵熔斷 */}
      <Card className='mb-5'>
        <CardHeader className='flex flex-wrap items-start justify-between gap-3'>
          <div>
            <CardTitle className='flex items-center gap-2 text-base'>
              {health?.healthy ? (
                <Wifi size={18} className='text-emerald-600' />
              ) : (
                <WifiOff size={18} className='text-red-600' />
              )}
              Sidecar Slow Path
              <span
                className={cn(
                  'ml-1 inline-block size-2 rounded-full',
                  health?.healthy ? 'bg-emerald-500' : 'bg-red-500',
                )}
              />
            </CardTitle>
            <CardDescription className='mt-1 break-all'>
              {health?.url ?? '—'} · 每 10 秒自動更新
            </CardDescription>
          </div>

          <div className='flex items-center gap-3'>
            <div className='text-right'>
              <p className='text-xs text-muted-foreground'>啟用 Slow Path</p>
              <p className='text-xs'>
                {health?.enabled ? '已啟用' : '已停用（熔斷）'}
              </p>
            </div>
            <Switch
              checked={health?.enabled ?? true}
              disabled={healthLoading}
              onCheckedChange={(checked) => setCircuitTarget(checked)}
            />
          </div>
        </CardHeader>
        <CardContent>
          {healthError ? (
            <p className='text-sm text-destructive'>
              {getErrorMessage(healthError, '無法取得 Sidecar 狀態')}
            </p>
          ) : (
            <div className='grid gap-3 text-sm sm:grid-cols-2 lg:grid-cols-4'>
              <div>
                <p className='text-xs text-muted-foreground'>狀態</p>
                <p className='flex items-center gap-1 font-medium'>
                  {health?.healthy ? (
                    <>
                      <ShieldCheck size={14} className='text-emerald-600' />
                      線上
                    </>
                  ) : (
                    <>
                      <ShieldOff size={14} className='text-red-600' />
                      離線 / 異常
                    </>
                  )}
                </p>
              </div>
              <div>
                <p className='text-xs text-muted-foreground'>最後響應</p>
                <p className='font-medium'>{health?.last_seen_at ?? '—'}</p>
              </div>
              <div>
                <p className='text-xs text-muted-foreground'>
                  連續失敗 / 熔斷門檻
                </p>
                <p className='font-medium'>
                  {health?.consecutive_failures ?? 0} /{' '}
                  {health?.failure_threshold ?? 0}
                  {health?.circuit_open && (
                    <Badge variant='destructive' className='ml-2'>
                      熔斷中
                    </Badge>
                  )}
                </p>
              </div>
              <div>
                <p className='text-xs text-muted-foreground'>累計成功 / 失敗</p>
                <p className='font-medium'>
                  {health?.total_successes ?? 0} / {health?.total_failures ?? 0}
                </p>
              </div>
              {health?.last_error && (
                <div className='sm:col-span-2 lg:col-span-4'>
                  <p className='text-xs text-muted-foreground'>最後錯誤</p>
                  <p className='break-all text-xs text-destructive'>
                    {health.last_error}
                  </p>
                </div>
              )}
            </div>
          )}
        </CardContent>
      </Card>

      <div className='mb-4 flex flex-wrap items-center gap-3'>
        <div className='flex items-center gap-2'>
          <span className='text-sm text-muted-foreground'>狀態</span>
          <Select
            value={status}
            onValueChange={(v) => {
              setStatus(v)
              setPage(1)
            }}
          >
            <SelectTrigger className='w-[150px]'>
              <SelectValue placeholder='全部狀態' />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value='all'>全部狀態</SelectItem>
              <SelectItem value='queued'>排隊中</SelectItem>
              <SelectItem value='running'>執行中</SelectItem>
              <SelectItem value='success'>已完成</SelectItem>
              <SelectItem value='failed'>失敗</SelectItem>
            </SelectContent>
          </Select>
        </div>
        <span className='ml-auto text-sm text-muted-foreground'>
          共 {total} 筆 · 每 5 秒自動更新
        </span>
      </div>

      {error && (
        <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
          {getErrorMessage(error, '載入爬蟲任務失敗')}
        </div>
      )}

      <Table>
        <TableHeader>
          <TableRow>
            <TableHead className='w-[70px]'>ID</TableHead>
            <TableHead>書籍</TableHead>
            <TableHead className='text-center'>章節</TableHead>
            <TableHead>目標 URL</TableHead>
            <TableHead className='text-center'>模式</TableHead>
            <TableHead className='text-center'>實際路徑</TableHead>
            <TableHead>狀態</TableHead>
            <TableHead>建立時間</TableHead>
            <TableHead>錯誤訊息</TableHead>
            <TableHead className='text-right'>操作</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {isLoading ? (
            <TableRow>
              <TableCell
                colSpan={10}
                className='py-8 text-center text-muted-foreground'
              >
                載入中…
              </TableCell>
            </TableRow>
          ) : tasks.length === 0 ? (
            <TableRow>
              <TableCell
                colSpan={10}
                className='py-12 text-center text-muted-foreground'
              >
                暫無任務
              </TableCell>
            </TableRow>
          ) : (
            tasks.map((task) => (
              <TableRow key={task.id}>
                <TableCell className='text-muted-foreground'>
                  #{task.id}
                </TableCell>
                <TableCell className='font-medium'>#{task.book_id}</TableCell>
                <TableCell className='text-center'>
                  {task.task_type === 'list' ? (
                    <Badge variant='outline'>清單</Badge>
                  ) : (
                    task.chapter_index
                  )}
                </TableCell>
                <TableCell className='max-w-[260px] truncate text-xs text-muted-foreground'>
                  {task.target_url}
                </TableCell>
                <TableCell className='text-center text-xs'>
                  {task.use_sidecar ? '直接 Sidecar' : 'Fast + 自動升級'}
                </TableCell>
                <TableCell className='text-center'>
                  {task.via_sidecar ? (
                    <Badge variant='outline'>Sidecar</Badge>
                  ) : (
                    <Badge variant='secondary'>Fast</Badge>
                  )}
                </TableCell>
                <TableCell>{statusBadge(task.status)}</TableCell>
                <TableCell className='whitespace-nowrap text-xs text-muted-foreground'>
                  {task.created_at}
                </TableCell>
                <TableCell className='max-w-[280px] break-all text-xs text-destructive'>
                  {task.error_message ?? '—'}
                </TableCell>
                <TableCell className='text-right'>
                  {task.status === 'failed' ? (
                    <Button
                      size='sm'
                      variant='outline'
                      onClick={() => retryTaskMutation.mutate(task.id)}
                      disabled={retryTaskMutation.isPending}
                    >
                      <RotateCcw size={14} strokeWidth={2.5} />
                      重試
                    </Button>
                  ) : (
                    <span className='text-xs text-muted-foreground'>—</span>
                  )}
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

      {/* 提交任務 */}
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>新增爬蟲任務</DialogTitle>
            <DialogDescription>
              單章任務直接抓取指定網址；章節列表任務會先抓清單，再依清單逐章抓取內容
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit} className='grid gap-4 p-4'>
            <div className='grid gap-1'>
              <Label>任務模式</Label>
              <Select
                value={taskMode}
                onValueChange={(v) => setTaskMode(v as TaskMode)}
              >
                <SelectTrigger>
                  <SelectValue placeholder='任務模式' />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value='chapter'>單章內容</SelectItem>
                  <SelectItem value='list'>章節列表 → 章節內容</SelectItem>
                </SelectContent>
              </Select>
            </div>

            {taskMode === 'chapter' ? (
              <>
                <div className='grid gap-1'>
                  <Label>書籍</Label>
                  <BookCombobox
                    value={form.book_id}
                    valueTitle={bookTitle}
                    onChange={(id, title) => {
                      setForm({ ...form, book_id: id })
                      setBookTitle(title)
                    }}
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>章節序號</Label>
                  <Input
                    type='number'
                    min={1}
                    value={form.chapter_index}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        chapter_index: Number(e.target.value) || 1,
                      })
                    }
                    required
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>目標 URL</Label>
                  <Input
                    value={form.target_url}
                    onChange={(e) =>
                      setForm({ ...form, target_url: e.target.value })
                    }
                    placeholder='https://example.com/book/1/chapter/2'
                    required
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>正文 CSS 選擇器</Label>
                  <Input
                    value={form.content_selector}
                    onChange={(e) =>
                      setForm({ ...form, content_selector: e.target.value })
                    }
                    placeholder='#content'
                    required
                  />
                </div>
              </>
            ) : (
              <>
                <div className='grid gap-1'>
                  <Label>書籍</Label>
                  <BookCombobox
                    value={listForm.book_id}
                    valueTitle={bookTitle}
                    onChange={(id, title) => {
                      setListForm({ ...listForm, book_id: id })
                      setBookTitle(title)
                    }}
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>章節列表 URL</Label>
                  <Input
                    value={listForm.list_url}
                    onChange={(e) =>
                      setListForm({ ...listForm, list_url: e.target.value })
                    }
                    placeholder='https://example.com/book/1/chapters'
                    required
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>章節列表 CSS 選擇器</Label>
                  <Input
                    value={listForm.list_selector}
                    onChange={(e) =>
                      setListForm({ ...listForm, list_selector: e.target.value })
                    }
                    placeholder='.mulu_list li a'
                    required
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>章節正文 CSS 選擇器</Label>
                  <Input
                    value={listForm.content_selector}
                    onChange={(e) =>
                      setListForm({
                        ...listForm,
                        content_selector: e.target.value,
                      })
                    }
                    placeholder='.j_readContent'
                    required
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>章節標題 CSS 選擇器（選填）</Label>
                  <Input
                    value={listForm.title_selector}
                    onChange={(e) =>
                      setListForm({
                        ...listForm,
                        title_selector: e.target.value,
                      })
                    }
                    placeholder='h1.title'
                  />
                </div>
                <div className='grid gap-1'>
                  <Label>起始章節（選填，數字）</Label>
                  <Input
                    type='number'
                    min={1}
                    value={listForm.start_chapter_num ?? ''}
                    onChange={(e) => {
                      const value = Number(e.target.value)
                      setListForm({
                        ...listForm,
                        start_chapter_num:
                          Number.isFinite(value) && value > 0
                            ? Math.floor(value)
                            : undefined,
                      })
                    }}
                    placeholder='例如 87'
                  />
                  <p className='text-xs text-muted-foreground'>
                    空白 = 依爬取配置的開始章節標題與既有進度
                  </p>
                </div>
                <div className='grid gap-1'>
                  <Label>覆寫既有正文</Label>
                  <Switch
                    checked={listForm.overwrite}
                    onCheckedChange={(v) =>
                      setListForm({ ...listForm, overwrite: v })
                    }
                  />
                  <p className='text-xs text-muted-foreground'>
                    開啟後會重新抓取並覆寫已有內容（含人工編輯），且忽略既有進度
                  </p>
                </div>
              </>
            )}

            <div className='grid gap-1 items-center'>
              <Label>直接使用 Sidecar（已知反爬網站）</Label>
              <Switch
                checked={
                  taskMode === 'chapter' ? form.use_sidecar : listForm.use_sidecar
                }
                onCheckedChange={(v) =>
                  taskMode === 'chapter'
                    ? setForm({ ...form, use_sidecar: v })
                    : setListForm({ ...listForm, use_sidecar: v })
                }
              />
              <p className='text-xs text-muted-foreground'>
                關閉時優先走 Fast Path，失敗才自動升級 Sidecar
              </p>
            </div>
            <DialogFooter>
              <Button
                type='button'
                variant='outline'
                onClick={() => setOpen(false)}
              >
                取消
              </Button>
              <Button type='submit' disabled={createMutation.isPending}>
                <Play size={16} strokeWidth={2.5} />
                提交任務
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* 一鍵熔斷確認 */}
      <ConfirmDialog
        open={circuitTarget !== null}
        onOpenChange={(next) => !next && setCircuitTarget(null)}
        title={circuitTarget ? '啟用 Sidecar Slow Path' : '熔斷 Sidecar Slow Path'}
        desc={
          circuitTarget
            ? '啟用後，Fast Path 失敗時會自動改走 Sidecar；同時會重置熔斷計數。'
            : '停用後，所有來源都不再嘗試 Sidecar；直接設定 use_sidecar 的任務會失敗。'
        }
        confirmText={circuitTarget ? '啟用' : '熔斷'}
        destructive={circuitTarget === false}
        isLoading={circuitMutation.isPending}
        handleConfirm={() => {
          if (circuitTarget !== null) circuitMutation.mutate(circuitTarget)
        }}
      />

      {/* 清除已完成／失敗任務確認 */}
      <ConfirmDialog
        open={clearTasksOpen}
        onOpenChange={setClearTasksOpen}
        title='清除已完成／失敗任務'
        desc='將刪除所有狀態為「已完成」或「失敗」的爬蟲任務記錄；排隊中與執行中的任務會保留。'
        confirmText='清除'
        destructive
        isLoading={clearTasksMutation.isPending}
        handleConfirm={() => clearTasksMutation.mutate()}
      />
    </div>
  )
}
