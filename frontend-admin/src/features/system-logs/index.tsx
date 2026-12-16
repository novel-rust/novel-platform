import { useMemo, useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Download, FileText, RefreshCw } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import { ConfigDrawer } from '@/components/config-drawer'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

interface LogFileInfo {
  date: string
  filename: string
  compressed: boolean
  size_bytes: number
  modified_at?: string
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export function SystemLogs() {
  const queryClient = useQueryClient()
  const [selectedDate, setSelectedDate] = useState<string>('')
  const [tail, setTail] = useState<string>('2000')

  const listQuery = useQuery({
    queryKey: ['system-logs'],
    queryFn: async () => {
      const res = await api.get('/admin/logs')
      return (res.data?.files ?? []) as LogFileInfo[]
    },
  })

  const files = useMemo(() => listQuery.data ?? [], [listQuery.data])

  // 自動選擇最新日期
  const activeDate =
    selectedDate && files.some((f) => f.date === selectedDate)
      ? selectedDate
      : files[0]?.date ?? ''

  const contentQuery = useQuery({
    queryKey: ['system-log-content', activeDate, tail],
    enabled: !!activeDate,
    queryFn: async () => {
      const res = await api.get(`/admin/logs/${activeDate}`, {
        params: { tail: Number(tail) },
        responseType: 'text',
        transformResponse: [(d) => d],
      })
      return typeof res.data === 'string' ? res.data : String(res.data ?? '')
    },
  })

  const download = async (format: 'raw' | 'zst') => {
    if (!activeDate) return
    try {
      const res = await api.get(`/admin/logs/${activeDate}/download`, {
        params: { format },
        responseType: 'blob',
      })
      const blob = res.data as Blob
      const url = window.URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download =
        format === 'zst'
          ? `server-${activeDate}.log.zst`
          : `server-${activeDate}.log`
      document.body.appendChild(a)
      a.click()
      a.remove()
      window.URL.revokeObjectURL(url)
    } catch (err) {
      toast.error(getErrorMessage(err, '下載日誌失敗'))
    }
  }

  return (
    <>
      <Header>
        <div className='ms-auto flex items-center gap-4'>
          <ThemeSwitch />
          <ConfigDrawer />
          <ProfileDropdown />
        </div>
      </Header>
      <Main>
        <div className='mb-4 flex flex-wrap items-center justify-between gap-2'>
          <div>
            <h1 className='text-2xl font-bold tracking-tight'>系統日誌</h1>
            <p className='text-muted-foreground text-sm'>
              伺服器日誌按日期保存（data/logs），歷史日誌以 zstd 壓縮，保留 30 天。
            </p>
          </div>
          <Button
            variant='outline'
            size='sm'
            onClick={() => {
              queryClient.invalidateQueries({ queryKey: ['system-logs'] })
              queryClient.invalidateQueries({ queryKey: ['system-log-content'] })
            }}
          >
            <RefreshCw className='mr-2 h-4 w-4' />
            重新整理
          </Button>
        </div>

        <div className='grid gap-4 lg:grid-cols-[320px_1fr]'>
          <Card>
            <CardHeader>
              <CardTitle className='text-base'>日誌日期</CardTitle>
              <CardDescription>選擇要檢視的日期</CardDescription>
            </CardHeader>
            <CardContent>
              {listQuery.isLoading ? (
                <div className='space-y-2'>
                  {[1, 2, 3, 4, 5].map((i) => (
                    <Skeleton key={i} className='h-10 w-full' />
                  ))}
                </div>
              ) : files.length === 0 ? (
                <p className='text-muted-foreground py-8 text-center text-sm'>
                  尚無日誌檔案
                </p>
              ) : (
                <div className='max-h-[520px] space-y-1 overflow-auto pr-1'>
                  {files.map((f) => (
                    <button
                      key={f.date}
                      type='button'
                      onClick={() => setSelectedDate(f.date)}
                      className={`w-full rounded-md border px-3 py-2 text-left text-sm transition-colors ${
                        f.date === activeDate
                          ? 'bg-accent border-primary/40'
                          : 'hover:bg-accent/50'
                      }`}
                    >
                      <div className='flex items-center justify-between gap-2'>
                        <span className='font-medium'>{f.date}</span>
                        <Badge variant={f.compressed ? 'secondary' : 'outline'}>
                          {f.compressed ? 'zst' : 'log'}
                        </Badge>
                      </div>
                      <div className='text-muted-foreground mt-1 text-xs'>
                        {formatBytes(f.size_bytes)}
                        {f.modified_at ? ` · ${f.modified_at}` : ''}
                      </div>
                    </button>
                  ))}
                </div>
              )}
            </CardContent>
          </Card>

          <Card className='min-w-0'>
            <CardHeader className='gap-3'>
              <div className='flex flex-wrap items-center justify-between gap-2'>
                <div>
                  <CardTitle className='flex items-center gap-2 text-base'>
                    <FileText className='h-4 w-4' />
                    {activeDate ? `server-${activeDate}` : '日誌內容'}
                  </CardTitle>
                  <CardDescription>顯示最後 N 行</CardDescription>
                </div>
                <div className='flex flex-wrap items-center gap-2'>
                  <Select value={tail} onValueChange={setTail}>
                    <SelectTrigger className='w-[130px]'>
                      <SelectValue placeholder='行數' />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value='500'>最後 500 行</SelectItem>
                      <SelectItem value='1000'>最後 1000 行</SelectItem>
                      <SelectItem value='2000'>最後 2000 行</SelectItem>
                      <SelectItem value='5000'>最後 5000 行</SelectItem>
                    </SelectContent>
                  </Select>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={!activeDate}
                    onClick={() => download('raw')}
                  >
                    <Download className='mr-2 h-4 w-4' />
                    下載文字
                  </Button>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={!activeDate}
                    onClick={() => download('zst')}
                  >
                    <Download className='mr-2 h-4 w-4' />
                    下載 zst
                  </Button>
                </div>
              </div>
            </CardHeader>
            <CardContent>
              {!activeDate ? (
                <p className='text-muted-foreground py-12 text-center text-sm'>
                  請從左側選擇日期
                </p>
              ) : contentQuery.isLoading ? (
                <div className='space-y-2'>
                  {[1, 2, 3, 4, 5, 6].map((i) => (
                    <Skeleton key={i} className='h-4 w-full' />
                  ))}
                </div>
              ) : contentQuery.isError ? (
                <p className='text-destructive text-sm'>
                  {getErrorMessage(contentQuery.error, '讀取日誌失敗')}
                </p>
              ) : (
                <pre className='bg-muted max-h-[520px] overflow-auto rounded-md p-3 text-xs leading-relaxed whitespace-pre-wrap break-all'>
                  {contentQuery.data || '（無內容）'}
                </pre>
              )}
            </CardContent>
          </Card>
        </div>
      </Main>
    </>
  )
}
