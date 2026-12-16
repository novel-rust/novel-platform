import { useState, useEffect } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'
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
import { Plus, Trash2, Save, Play, RefreshCw } from 'lucide-react'
import { BookCombobox } from '@/components/book-combobox'
import api, { getErrorMessage } from '@/lib/api'

interface CrawlBook {
  id: number
  book_id: number
  source_id: number
  source_book_id: string
  source_book_url: string | null
  start_chapter_title: string | null
  end_chapter_title: string | null
  is_enabled: boolean
  last_crawled_chapter_num: number
  last_crawled_at: string | null
  crawl_count: number
  /// 下次允許爬取時間（UTC ISO8601），空 = 立即可爬
  next_crawl_at: string | null
  /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發
  crawl_interval: string | null
  /// 是否啟用清洗（移除每行尾空格與自訂正則過濾）
  clean_enabled: boolean
  /// 清洗時套用的自訂正則表達式，空 = 不套用
  clean_regex: string | null
  /// 是否開啟簡體→繁體（臺灣）轉換
  convert_enabled: boolean
  created_at: string
  updated_at: string
}

interface CrawlStatus {
  crawl_book_id: number
  book_id: number
  book_title: string
  source_id: number
  source_name: string
  source_book_id: string
  source_book_url: string | null
  start_chapter_title: string | null
  end_chapter_title: string | null
  is_enabled: boolean
  last_crawled_chapter_num: number
  last_crawled_at: string | null
  crawl_count: number
  /// 下次允許爬取時間（UTC ISO8601），空 = 立即可爬
  next_crawl_at: string | null
  /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發
  crawl_interval: string | null
  /// 是否啟用清洗（移除每行尾空格與自訂正則過濾）
  clean_enabled: boolean
  /// 清洗時套用的自訂正則表達式，空 = 不套用
  clean_regex: string | null
  /// 是否開啟簡體→繁體（臺灣）轉換
  convert_enabled: boolean
}

interface SourceOption {
  id: number
  name: string
  is_enabled: boolean
}

interface CreateCrawlBookRequest {
  book_id: number
  source_id: number
  source_book_id: string
  source_book_url?: string | null
  start_chapter_title?: string | null
  end_chapter_title?: string | null
  is_enabled?: boolean
  /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發
  crawl_interval?: string | null
  /// 是否啟用清洗（移除每行尾空格與自訂正則過濾），空 = 啟用
  clean_enabled?: boolean
  /// 清洗時套用的自訂正則表達式，空 = 不套用
  clean_regex?: string | null
  /// 是否開啟簡體→繁體（臺灣）轉換，空 = 啟用
  convert_enabled?: boolean
}

interface UpdateCrawlBookRequest extends Partial<CreateCrawlBookRequest> {
  id: number
  book_id?: number
  source_id?: number
}

async function fetchCrawlBooks(enabledOnly: boolean): Promise<CrawlStatus[]> {
  const res = await api.get('/admin/crawl/books', {
    params: { is_enabled: enabledOnly },
  })
  return res.data
}

async function fetchSources(): Promise<SourceOption[]> {
  // 載入全部來源（含停用），確保編輯時能顯示已選來源名稱
  const res = await api.get('/admin/crawl/sources', {
    params: { is_enabled: false },
  })
  return res.data
}

export function CrawlBooks() {
  const queryClient = useQueryClient()
  // 預設顯示全部（啟用 + 停用）；停用只影響任務執行，不應讓資料從列表消失
  const [enabledOnly, setEnabledOnly] = useState(false)
  const [open, setOpen] = useState(false)
  const [editing, setEditing] = useState<CrawlBook | null>(null)
  // 手動爬取對話框：目標配置、起始章節、是否覆寫既有正文
  const [crawlTarget, setCrawlTarget] = useState<CrawlStatus | null>(null)
  const [crawlStart, setCrawlStart] = useState('')
  const [crawlOverwrite, setCrawlOverwrite] = useState(false)
  const [form, setForm] = useState<CreateCrawlBookRequest>({
    book_id: 0,
    source_id: 0,
    source_book_id: '',
    source_book_url: undefined,
    start_chapter_title: undefined,
    end_chapter_title: undefined,
    is_enabled: true,
    crawl_interval: undefined,
    clean_enabled: true,
    clean_regex: undefined,
    convert_enabled: true,
  })

  // 已選書籍標題（避免載入全部書籍；由可搜尋下拉回填）
  const [selectedBookTitle, setSelectedBookTitle] = useState('')
  const [sources, setSources] = useState<SourceOption[]>([])

  const { data: crawlBooks, isLoading, error } = useQuery({
    queryKey: ['crawl-books', enabledOnly],
    queryFn: () => fetchCrawlBooks(enabledOnly),
  })

  // 載入來源下拉選單（書籍改用 server-side 可搜尋下拉，不再載入全部書籍）
  useEffect(() => {
    fetchSources().then(setSources).catch(() => {})
  }, [])

  const createMutation = useMutation({
    mutationFn: (body: CreateCrawlBookRequest) =>
      api.post('/admin/crawl/books', body),
    onSuccess: () => {
      toast.success('爬取配置已新增')
      setOpen(false)
      setSelectedBookTitle('')
      setForm({
        book_id: 0,
        source_id: 0,
        source_book_id: '',
        source_book_url: undefined,
        start_chapter_title: undefined,
        end_chapter_title: undefined,
        is_enabled: true,
        crawl_interval: undefined,
        clean_enabled: true,
        clean_regex: undefined,
        convert_enabled: true,
      })
      queryClient.invalidateQueries({ queryKey: ['crawl-books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '新增爬取配置失敗')),
  })

  const updateMutation = useMutation({
    mutationFn: (body: UpdateCrawlBookRequest) =>
      api.put(`/admin/crawl/books/${body.id}`, body),
    onSuccess: () => {
      toast.success('爬取配置已更新')
      setOpen(false)
      setEditing(null)
      queryClient.invalidateQueries({ queryKey: ['crawl-books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新爬取配置失敗')),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/admin/crawl/books/${id}`),
    onSuccess: () => {
      toast.success('爬取配置已刪除')
      queryClient.invalidateQueries({ queryKey: ['crawl-books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除爬取配置失敗')),
  })

  const toggleMutation = useMutation({
    mutationFn: ({ id, is_enabled }: { id: number; is_enabled: boolean }) =>
      api.put(`/admin/crawl/books/${id}`, { is_enabled }),
    onSuccess: () => {
      toast.success('狀態已更新')
      queryClient.invalidateQueries({ queryKey: ['crawl-books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '狀態更新失敗')),
  })

  const manualCrawlMutation = useMutation({
    mutationFn: ({
      id,
      overwrite,
      start_chapter_num,
    }: {
      id: number
      overwrite: boolean
      start_chapter_num?: number
    }) =>
      api.post(`/admin/crawl/books/${id}/run`, null, {
        params: {
          overwrite: overwrite || undefined,
          start_chapter_num: start_chapter_num || undefined,
        },
      }),
    onSuccess: () => {
      toast.success('爬取任務已提交：先抓章節清單，再依清單逐章抓取內容')
      setCrawlTarget(null)
      queryClient.invalidateQueries({ queryKey: ['crawl-books'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '手動爬取失敗')),
  })

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    if (editing) {
      updateMutation.mutate({ ...form, id: editing.id })
    } else {
      createMutation.mutate(form)
    }
  }

  const handleDelete = (id: number) => {
    if (window.confirm('確定要刪除此爬取配置嗎？')) {
      deleteMutation.mutate(id)
    }
  }

  const handleToggle = (id: number, is_enabled: boolean) => {
    toggleMutation.mutate({ id, is_enabled })
  }

  const handleManualCrawl = (cb: CrawlStatus) => {
    setCrawlStart('')
    setCrawlOverwrite(false)
    setCrawlTarget(cb)
  }

  const submitManualCrawl = (e: React.FormEvent) => {
    e.preventDefault()
    if (!crawlTarget) return
    const start = Number(crawlStart)
    manualCrawlMutation.mutate({
      id: crawlTarget.crawl_book_id,
      overwrite: crawlOverwrite,
      start_chapter_num:
        Number.isFinite(start) && start > 0 ? Math.floor(start) : undefined,
    })
  }

  // 來源顯示名稱（含停用標記）；供 SelectValue 與下拉選項共用
  const sourceName = (id: number) => {
    const s = sources.find((x) => x.id === id)
    if (!s) return id ? `來源 #${id}` : ''
    return s.is_enabled ? s.name : `${s.name}（已停用）`
  }

  // 依字元數截斷（超過時加省略號）
  const truncate = (text: string, max: number) =>
    text.length > max ? `${text.slice(0, max)}…` : text

  // 章節範圍文字
  const chapterRange = (cb: CrawlStatus) =>
    `${cb.start_chapter_title ?? '全量'} → ${cb.end_chapter_title ?? '最新'}`

  if (isLoading) {
    return (
      <div className='p-6'>
        <div className='flex items-center gap-2 text-sm text-muted-foreground'>
          載入中…
        </div>
      </div>
    )
  }

  if (error) {
    return (
      <div className='p-6 text-destructive'>
        {getErrorMessage(error, '載入爬取配置失敗')}
      </div>
    )
  }

  return (
    <div className='p-6'>
      <div className='mb-6 flex items-center justify-between'>
        <div>
          <h1 className='text-2xl font-bold'>書籍爬取配置</h1>
          <p className='text-muted-foreground'>
            將書籍與來源網站關聯，設定章節範圍與新章節檢查間隔
          </p>
        </div>
        <Button
          onClick={() => {
            setEditing(null)
            setSelectedBookTitle('')
            setForm({
              book_id: 0,
              source_id: 0,
              source_book_id: '',
              source_book_url: undefined,
              start_chapter_title: undefined,
              end_chapter_title: undefined,
              is_enabled: true,
              crawl_interval: undefined,
              clean_enabled: true,
              clean_regex: undefined,
              convert_enabled: true,
            })
            setOpen(true)
          }}
        >
          <Plus size={18} strokeWidth={2.5} />
          新增配置
        </Button>
      </div>

      <div className='mb-4 flex items-center gap-2'>
        <Label htmlFor='enabled-only'>
          <Switch
            id='enabled-only'
            checked={enabledOnly}
            onCheckedChange={(v) => setEnabledOnly(v)}
          />
          僅顯示啟用配置
        </Label>
      </div>

      {error && (
        <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
          {getErrorMessage(error, '載入爬取配置失敗')}
        </div>
      )}

      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>書籍</TableHead>
            <TableHead>來源網站</TableHead>
            <TableHead>來源書籍 ID</TableHead>
            <TableHead>章節範圍</TableHead>
            <TableHead className='text-center'>檢查間隔</TableHead>
            <TableHead className='text-center'>下次爬取</TableHead>
            <TableHead className='text-center'>啟用</TableHead>
            <TableHead className='text-center'>最後爬取</TableHead>
            <TableHead className='text-center'>爬取次數</TableHead>
            <TableHead className='text-right'>操作</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {(crawlBooks ?? []).map((cb) => (
            <TableRow key={cb.crawl_book_id}>
              <TableCell className='font-medium'>{cb.book_title}</TableCell>
              <TableCell className='text-sm text-muted-foreground'>{cb.source_name}</TableCell>
              <TableCell
                className='text-sm text-muted-foreground'
                title={cb.source_book_id || undefined}
              >
                {truncate(cb.source_book_id || '—', 10)}
              </TableCell>
              <TableCell
                className='text-xs text-muted-foreground break-all max-w-[180px]'
                title={chapterRange(cb)}
              >
                {truncate(chapterRange(cb), 80)}
              </TableCell>
              <TableCell className='text-center text-xs'>
                  {cb.crawl_interval ?? (
                    <Badge variant='secondary'>手動</Badge>
                  )}
                </TableCell>
                <TableCell className='text-center text-xs'>
                  {cb.next_crawl_at ?? '—'}
                </TableCell>
              <TableCell className='text-center'>
                <Switch
                  checked={cb.is_enabled}
                  onCheckedChange={(v) => handleToggle(cb.crawl_book_id, v)}
                />
              </TableCell>
              <TableCell className='text-center text-sm'>
                {cb.last_crawled_chapter_num}
              </TableCell>
              <TableCell className='text-center text-sm'>
                {cb.crawl_count}
              </TableCell>
              <TableCell className='text-right'>
                <div className='flex items-center justify-end gap-2'>
                  <Button
                    size='sm'
                    variant='default'
                    onClick={() => handleManualCrawl(cb)}
                    disabled={manualCrawlMutation.isPending}
                  >
                    {manualCrawlMutation.isPending ? (
                      <RefreshCw size={14} strokeWidth={2.5} className='animate-spin' />
                    ) : (
                      <Play size={14} strokeWidth={2.5} />
                    )}
                    單次爬取
                  </Button>
                  <Button
                    size='sm'
                    variant='outline'
                    onClick={() => {
                      setEditing({
                        id: cb.crawl_book_id,
                        book_id: cb.book_id,
                        source_id: cb.source_id,
                        source_book_id: cb.source_book_id,
                        source_book_url: cb.source_book_url,
                        start_chapter_title: cb.start_chapter_title,
                        end_chapter_title: cb.end_chapter_title,
                        is_enabled: cb.is_enabled,
                        last_crawled_chapter_num: cb.last_crawled_chapter_num,
                        last_crawled_at: cb.last_crawled_at,
                        crawl_count: cb.crawl_count,
                        next_crawl_at: cb.next_crawl_at,
                        crawl_interval: cb.crawl_interval,
                        clean_enabled: cb.clean_enabled,
                        clean_regex: cb.clean_regex,
                        convert_enabled: cb.convert_enabled,
                        created_at: '',
                        updated_at: '',
                      })
                      setForm({
                        book_id: cb.book_id,
                        source_id: cb.source_id,
                        source_book_id: cb.source_book_id,
                        source_book_url: cb.source_book_url,
                        start_chapter_title: cb.start_chapter_title,
                        end_chapter_title: cb.end_chapter_title,
                        is_enabled: cb.is_enabled,
                        crawl_interval: cb.crawl_interval,
                        clean_enabled: cb.clean_enabled,
                        clean_regex: cb.clean_regex,
                        convert_enabled: cb.convert_enabled,
                      })
                      setSelectedBookTitle(cb.book_title)
                      setOpen(true)
                    }}
                  >
                    編輯
                  </Button>
                  <Button
                    size='sm'
                    variant='destructive'
                    onClick={() => handleDelete(cb.crawl_book_id)}
                  >
                    <Trash2 size={14} strokeWidth={2.5} />
                  </Button>
                </div>
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {editing ? '編輯爬取配置' : '新增爬取配置'}
            </DialogTitle>
            <DialogDescription>
              將書籍與來源網站關聯，設定爬取範圍
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit} className='grid gap-4 p-4'>
            <div className='grid gap-4'>
              <div className='grid gap-1'>
                <Label>書籍</Label>
                <BookCombobox
                  value={form.book_id}
                  valueTitle={selectedBookTitle}
                  onChange={(id, title) => {
                    setForm({ ...form, book_id: id })
                    setSelectedBookTitle(title)
                  }}
                />
              </div>
              <div className='grid gap-1'>
                <Label>來源網站</Label>
                <Select
                  value={form.source_id ? String(form.source_id) : ''}
                  onValueChange={(v) => setForm({ ...form, source_id: Number(v) })}
                >
                  <SelectTrigger className='w-full'>
                    <SelectValue placeholder='選擇來源'>
                      {sourceName(form.source_id)}
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    {sources.map((s) => (
                      <SelectItem key={s.id} value={String(s.id)}>
                        {s.is_enabled ? s.name : `${s.name}（已停用）`}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className='grid gap-1'>
                <Label>來源書籍 ID</Label>
                <Input
                  value={form.source_book_id}
                  onChange={(e) =>
                    setForm({ ...form, source_book_id: e.target.value })
                  }
                  placeholder='來源站點上的書籍 ID'
                />
              </div>
              <div className='grid gap-1'>
                <Label>來源書籍頁 URL（選填）</Label>
                <Input
                  value={form.source_book_url ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, source_book_url: e.target.value ?? undefined })
                  }
                  placeholder='https://example.com/book/123'
                />
              </div>
              <div className='grid gap-1'>
                <Label>開始章節標題（選填，空=全量）</Label>
                <Input
                  value={form.start_chapter_title ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, start_chapter_title: e.target.value ?? undefined })
                  }
                  placeholder='第一章'
                />
              </div>
              <div className='grid gap-1'>
                <Label>結束章節標題（選填，空=全量）</Label>
                <Input
                  value={form.end_chapter_title ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, end_chapter_title: e.target.value ?? undefined })
                  }
                  placeholder='第 XX 章'
                />
              </div>
              <div className='grid gap-1 items-center'>
                <Label>啟用自動爬取</Label>
                <Switch
                  checked={form.is_enabled ?? true}
                  onCheckedChange={(v) => setForm({ ...form, is_enabled: v })}
                />
              </div>
              <div className='grid gap-1'>
                <Label>檢查新章節間隔（例如 2H、1D、6H）</Label>
                <Input
                  value={form.crawl_interval ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, crawl_interval: e.target.value || undefined })
                  }
                  placeholder='2H'
                />
                <p className='text-xs text-muted-foreground'>
                  空白表示僅手動觸發；此間隔是本書全部章節爬完後，下次檢查新章節的時間
                </p>
              </div>
              <div className='grid gap-1 items-center'>
                <Label>啟用內容清洗</Label>
                <Switch
                  checked={form.clean_enabled ?? true}
                  onCheckedChange={(v) => setForm({ ...form, clean_enabled: v })}
                />
              </div>
              <div className='grid gap-1'>
                <Label>清洗正則表達式（選填，留空不套用）</Label>
                <Input
                  value={form.clean_regex ?? ''}
                  disabled={!(form.clean_enabled ?? true)}
                  onChange={(e) =>
                    setForm({ ...form, clean_regex: e.target.value || null })
                  }
                  placeholder='例如 www\.example\.com'
                />
                <p className='text-xs text-muted-foreground'>
                  僅在啟用清洗時生效；每行尾空格與內建廣告規則會一併過濾，不加段落縮進
                </p>
              </div>
              <div className='grid gap-1 items-center'>
                <Label>啟用簡繁轉換（簡體→臺灣繁體）</Label>
                <Switch
                  checked={form.convert_enabled ?? true}
                  onCheckedChange={(v) => setForm({ ...form, convert_enabled: v })}
                />
              </div>
            </div>
            <DialogFooter>
              <Button type='button' variant='outline' onClick={() => setOpen(false)}>
                取消
              </Button>
              <Button type='submit'>
                <Save size={16} strokeWidth={2.5} />
                {editing ? '儲存' : '新增'}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* 手動爬取：指定起始章節與是否覆寫既有正文 */}
      <Dialog
        open={crawlTarget !== null}
        onOpenChange={(next) => {
          if (!next) setCrawlTarget(null)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>手動爬取</DialogTitle>
            <DialogDescription>
              {crawlTarget ? `${crawlTarget.book_title}（#${crawlTarget.book_id}）` : ''}
              ，目前進度為第 {crawlTarget?.last_crawled_chapter_num ?? 0} 章。
              預設只抓取尚未有正文的章節。
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={submitManualCrawl}>
            <div className='grid gap-4 py-2'>
              <div className='grid gap-1'>
                <Label>起始章節（選填，數字）</Label>
                <Input
                  type='number'
                  min={1}
                  value={crawlStart}
                  onChange={(e) => setCrawlStart(e.target.value)}
                  placeholder='例如 87'
                />
                <p className='text-xs text-muted-foreground'>
                  空白 = 依爬取配置的「開始章節標題」與既有進度
                </p>
              </div>
              <div className='grid gap-1'>
                <Label>覆寫既有正文</Label>
                <Switch
                  checked={crawlOverwrite}
                  onCheckedChange={setCrawlOverwrite}
                />
                <p className='text-xs text-muted-foreground'>
                  開啟後會重新抓取並覆寫已有內容（含人工編輯），且忽略既有進度
                </p>
              </div>
            </div>
            <DialogFooter>
              <Button
                type='button'
                variant='outline'
                onClick={() => setCrawlTarget(null)}
              >
                取消
              </Button>
              <Button type='submit' disabled={manualCrawlMutation.isPending}>
                <Play size={16} strokeWidth={2.5} />
                開始爬取
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  )
}
