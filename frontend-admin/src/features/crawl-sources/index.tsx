import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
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
import { Plus, Trash2, Save } from 'lucide-react'
import api, { getErrorMessage } from '@/lib/api'

interface CrawlSource {
  id: number
  name: string
  base_url: string
  content_selector: string
  title_selector: string | null
  list_selector: string | null
  chapter_url_pattern: string | null
  headers: string | null
  is_enabled: boolean
  use_sidecar: boolean
  created_at: string
  updated_at: string
}

interface CreateCrawlSourceRequest {
  name: string
  base_url: string
  content_selector: string
  title_selector?: string | null
  list_selector?: string | null
  chapter_url_pattern?: string | null
  headers?: string | null
  is_enabled?: boolean
  use_sidecar?: boolean
}

interface UpdateCrawlSourceRequest extends Partial<CreateCrawlSourceRequest> {
  id: number
}

async function fetchSources(enabledOnly: boolean): Promise<CrawlSource[]> {
  const res = await api.get('/admin/crawl/sources', {
    params: { is_enabled: enabledOnly },
  })
  return res.data
}

export function CrawlSources() {
  const queryClient = useQueryClient()
  // 預設顯示全部（啟用 + 停用）；停用只影響任務執行，不應讓資料從列表消失
  const [enabledOnly, setEnabledOnly] = useState(false)
  const [open, setOpen] = useState(false)
  const [editing, setEditing] = useState<CrawlSource | null>(null)
  const [form, setForm] = useState<CreateCrawlSourceRequest>({
    name: '',
    base_url: '',
    content_selector: '',
    title_selector: undefined,
    list_selector: undefined,
    chapter_url_pattern: undefined,
    headers: undefined,
    is_enabled: true,
    use_sidecar: false,
  })

  // 外部 Sidecar 服務位址（全域設定）
  const [sidecarUrl, setSidecarUrl] = useState('')
  const [sidecarDefault, setSidecarDefault] = useState(
    'http://127.0.0.1:3001'
  )

  const { data: sidecarConfig } = useQuery({
    queryKey: ['crawl-sidecar-config'],
    queryFn: async () => {
      const res = await api.get('/admin/crawl/sidecar')
      return res.data as { url: string; default_url?: string }
    },
  })

  useEffect(() => {
    if (sidecarConfig) {
      setSidecarUrl(sidecarConfig.url ?? '')
      if (sidecarConfig.default_url) setSidecarDefault(sidecarConfig.default_url)
    }
  }, [sidecarConfig])

  const saveSidecarMutation = useMutation({
    mutationFn: (url: string) => api.put('/admin/crawl/sidecar', { url }),
    onSuccess: (res) => {
      toast.success('Sidecar 服務位址已更新')
      setSidecarUrl(res.data.url ?? '')
      queryClient.invalidateQueries({ queryKey: ['crawl-sidecar-config'] })
    },
    onError: (err) =>
      toast.error(getErrorMessage(err, '更新 Sidecar 位址失敗')),
  })

  const { data: sources, isLoading, error } = useQuery({
    queryKey: ['crawl-sources', enabledOnly],
    queryFn: () => fetchSources(enabledOnly),
  })

  const createMutation = useMutation({
    mutationFn: (body: CreateCrawlSourceRequest) =>
      api.post('/admin/crawl/sources', body),
    onSuccess: () => {
      toast.success('來源網站已新增')
      setOpen(false)
      setForm({
        name: '',
        base_url: '',
        content_selector: '',
        title_selector: undefined,
        list_selector: undefined,
        chapter_url_pattern: undefined,
        headers: undefined,
        is_enabled: true,
        use_sidecar: false,
      })
      queryClient.invalidateQueries({ queryKey: ['crawl-sources'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '新增來源網站失敗')),
  })

  const updateMutation = useMutation({
    mutationFn: (body: UpdateCrawlSourceRequest) =>
      api.put(`/admin/crawl/sources/${body.id}`, body),
    onSuccess: () => {
      toast.success('來源網站已更新')
      setOpen(false)
      setEditing(null)
      queryClient.invalidateQueries({ queryKey: ['crawl-sources'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新來源網站失敗')),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/admin/crawl/sources/${id}`),
    onSuccess: () => {
      toast.success('來源網站已刪除')
      queryClient.invalidateQueries({ queryKey: ['crawl-sources'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除來源網站失敗')),
  })

  const toggleMutation = useMutation({
    mutationFn: ({ id, is_enabled }: { id: number; is_enabled: boolean }) =>
      api.put(`/admin/crawl/sources/${id}`, { is_enabled }),
    onSuccess: () => {
      toast.success('來源網站狀態已更新')
      queryClient.invalidateQueries({ queryKey: ['crawl-sources'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '狀態更新失敗')),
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
    if (window.confirm('確定要刪除此來源網站嗎？')) {
      deleteMutation.mutate(id)
    }
  }

  const handleToggle = (id: number, is_enabled: boolean) => {
    toggleMutation.mutate({ id, is_enabled })
  }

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
        {getErrorMessage(error, '載入來源網站失敗')}
      </div>
    )
  }

  return (
    <div className='p-6'>
      <div className='mb-6 flex items-center justify-between'>
        <div>
          <h1 className='text-2xl font-bold'>來源網站管理</h1>
          <p className='text-muted-foreground'>
            配置復數來源網站，供書籍爬取使用
          </p>
        </div>
        <Button
          onClick={() => {
            setEditing(null)
            setForm({
              name: '',
              base_url: '',
              content_selector: '',
              title_selector: undefined,
              list_selector: undefined,
              chapter_url_pattern: undefined,
              headers: undefined,
              is_enabled: true,
              use_sidecar: false,
            })
            setOpen(true)
          }}
        >
          <Plus size={18} strokeWidth={2.5} />
          新增來源
        </Button>
      </div>

      <div className='mb-4 rounded-md border p-3'>
        <Label className='mb-1 block'>外部 Sidecar 服務位址</Label>
        <div className='flex flex-wrap items-center gap-3'>
          <Input
            value={sidecarUrl}
            onChange={(e) => setSidecarUrl(e.target.value)}
            placeholder={sidecarDefault}
            className='min-w-[240px] flex-1'
          />
          <Button
            onClick={() => saveSidecarMutation.mutate(sidecarUrl)}
            disabled={saveSidecarMutation.isPending}
          >
            <Save size={16} strokeWidth={2.5} />
            儲存位址
          </Button>
        </div>
        <p className='mt-1 text-xs text-muted-foreground'>
          供已啟用 Sidecar 的來源使用；留空則使用預設（{sidecarDefault}）
        </p>
      </div>

      <div className='mb-4 flex items-center gap-2'>
        <Label htmlFor='enabled-only'>
          <Switch
            id='enabled-only'
            checked={enabledOnly}
            onCheckedChange={(v) => setEnabledOnly(v)}
          />
          僅顯示啟用來源
        </Label>
      </div>

      {error && (
        <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
          {getErrorMessage(error, '載入來源網站失敗')}
        </div>
      )}

      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>名稱</TableHead>
            <TableHead>基礎 URL</TableHead>
            <TableHead>正文選擇器</TableHead>
            <TableHead>章節列表選擇器</TableHead>
            <TableHead className='text-center'>啟用</TableHead>
            <TableHead className='text-center'>Sidecar</TableHead>
            <TableHead className='text-right'>操作</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {(sources ?? []).map((source) => (
            <TableRow key={source.id}>
              <TableCell className='font-medium'>{source.name}</TableCell>
              <TableCell className='text-sm text-muted-foreground truncate max-w-[200px]'>
                {source.base_url}
              </TableCell>
              <TableCell className='text-xs text-muted-foreground break-all max-w-[150px]'>
                {source.content_selector}
              </TableCell>
              <TableCell className='text-xs text-muted-foreground break-all max-w-[150px]'>
                {source.list_selector ?? '—'}
              </TableCell>
              <TableCell className='text-center'>
                <Switch
                  checked={source.is_enabled}
                  onCheckedChange={(v) => handleToggle(source.id, v)}
                />
              </TableCell>
              <TableCell className='text-center'>
                {source.use_sidecar ? (
                  <Badge>啟用</Badge>
                ) : (
                  <Badge variant='secondary'>停用</Badge>
                )}
              </TableCell>
              <TableCell className='text-right'>
                <div className='flex items-center justify-end gap-2'>
                  <Button
                    size='sm'
                    variant='outline'
                    onClick={() => {
                      setEditing(source)
                      setForm({
                        name: source.name,
                        base_url: source.base_url,
                        content_selector: source.content_selector,
                        title_selector: source.title_selector,
                        list_selector: source.list_selector,
                        chapter_url_pattern: source.chapter_url_pattern,
                        headers: source.headers,
                        is_enabled: source.is_enabled,
                        use_sidecar: source.use_sidecar,
                      })
                      setOpen(true)
                    }}
                  >
                    編輯
                  </Button>
                  <Button
                    size='sm'
                    variant='destructive'
                    onClick={() => handleDelete(source.id)}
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
              {editing ? '編輯來源網站' : '新增來源網站'}
            </DialogTitle>
            <DialogDescription>
              設定來源網站的抓取規則與 CSS 選擇器
            </DialogDescription>
          </DialogHeader>
          <form onSubmit={handleSubmit} className='grid gap-4 p-4'>
            <div className='grid gap-4'>
              <div className='grid gap-1'>
                <Label>來源名稱</Label>
                <Input
                  value={form.name}
                  onChange={(e) =>
                    setForm({ ...form, name: e.target.value })
                  }
                  placeholder='例如：起點中文網'
                  required
                />
              </div>
              <div className='grid gap-1'>
                <Label>基礎 URL</Label>
                <Input
                  value={form.base_url}
                  onChange={(e) =>
                    setForm({ ...form, base_url: e.target.value })
                  }
                  placeholder='https://www.example.com'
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
              <div className='grid gap-1'>
                <Label>標題選擇器（選填）</Label>
                <Input
                  value={form.title_selector ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, title_selector: e.target.value ?? undefined })
                  }
                  placeholder='h1.chapter-title'
                />
              </div>
              <div className='grid gap-1'>
                <Label>章節列表選擇器（選填）</Label>
                <Input
                  value={form.list_selector ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, list_selector: e.target.value ?? undefined })
                  }
                  placeholder='.chapter-list a'
                />
              </div>
              <div className='grid gap-1'>
                <Label>章節 URL 模板（選填）</Label>
                <Input
                  value={form.chapter_url_pattern ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, chapter_url_pattern: e.target.value ?? undefined })
                  }
                  placeholder='/book/{書籍id}/{章節id}.html'
                />
                <p className='text-xs text-muted-foreground'>
                  支援占位符：{'{書籍id}'}、{'{章節id}'}（或 {'{book_id}'}、{'{chapter_id}'}），id 可為字串或數字
                </p>
              </div>
              <div className='grid gap-1'>
                <Label>請求標頭 JSON（選填）</Label>
                <Textarea
                  value={form.headers ?? ''}
                  onChange={(e) =>
                    setForm({ ...form, headers: e.target.value ?? undefined })
                  }
                  placeholder='{"User-Agent": "..."}'
                  rows={2}
                />
              </div>
              <div className='grid gap-1 items-center'>
                <Label>啟用</Label>
                <Switch
                  checked={form.is_enabled ?? true}
                  onCheckedChange={(v) =>
                    setForm({ ...form, is_enabled: v })
                  }
                />
              </div>
              <div className='grid gap-1 items-center'>
                <Label>啟用 Sidecar（反爬網站走外部渲染通道）</Label>
                <Switch
                  checked={form.use_sidecar ?? false}
                  onCheckedChange={(v) =>
                    setForm({ ...form, use_sidecar: v })
                  }
                />
                <p className='text-xs text-muted-foreground'>
                  啟用後此來源的抓取將改走外部 Sidecar（Playwright 渲染），
                  適合已知反爬網站；需另行部署 Sidecar 服務
                </p>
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
    </div>
  )
}
