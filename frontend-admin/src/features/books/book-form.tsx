import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Tag as TagIcon } from 'lucide-react'
import {
  FormControl,
  FormDescription,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { ScrollArea } from '@/components/ui/scroll-area'
import { toast } from 'sonner'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { Switch } from '@/components/ui/switch'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import api, { getErrorMessage } from '@/lib/api'

export interface TagOption {
  id: number
  name: string
  group_name: string
}

async function fetchAllTags(): Promise<TagOption[]> {
  const res = await api.get('/tags', { params: { enabled_only: true } })
  return res.data
}

/** 標籤多選彈窗（按組列出，勾選後保存） */
function TagSelect({ value, onChange }: { value: number[]; onChange: (ids: number[]) => void }) {
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState<number[]>([])
  const selected = value ?? []
  const { data: tags = [] } = useQuery({
    queryKey: ['tags'],
    queryFn: fetchAllTags,
    enabled: open,
  })

  const grouped = (() => {
    const map = new Map<string, TagOption[]>()
    for (const tag of tags) {
      if (!map.has(tag.group_name)) map.set(tag.group_name, [])
      map.get(tag.group_name)!.push(tag)
    }
    return [...map.entries()]
  })()

  const toggle = (id: number) => {
    setDraft((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]))
  }

  return (
    <>
      <Button
        type='button'
        variant='outline'
        className='w-full justify-start'
        onClick={() => {
          setDraft(selected)
          setOpen(true)
        }}
      >
        <TagIcon className='mr-2 h-4 w-4' />
        {selected.length > 0 ? (
          <span className='flex flex-wrap gap-1'>
            {tags
              .filter((t) => selected.includes(t.id))
              .slice(0, 5)
              .map((t) => (
                <Badge key={t.id} variant='secondary'>
                  {t.name}
                </Badge>
              ))}
            {selected.length > 5 && <Badge variant='outline'>+{selected.length - 5}</Badge>}
          </span>
        ) : (
          <span className='text-muted-foreground'>選擇標籤（可多選）</span>
        )}
      </Button>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className='max-w-lg'>
          <DialogHeader>
            <DialogTitle>選擇標籤</DialogTitle>
            <DialogDescription>按分組勾選，可多選，已選 {draft.length} 個</DialogDescription>
          </DialogHeader>
          <ScrollArea className='h-80'>
            <div className='space-y-4 pr-4'>
              {grouped.map(([group, list]) => (
                <div key={group}>
                  <h4 className='mb-2 text-sm font-semibold'>{group}</h4>
                  <div className='grid grid-cols-3 gap-2'>
                    {list.map((tag) => (
                      <label
                        key={tag.id}
                        className='flex cursor-pointer items-center gap-2 rounded-md border px-2 py-1.5 text-sm hover:bg-accent'
                      >
                        <Checkbox
                          checked={draft.includes(tag.id)}
                          onCheckedChange={() => toggle(tag.id)}
                        />
                        {tag.name}
                      </label>
                    ))}
                  </div>
                </div>
              ))}
              {tags.length === 0 && (
                <p className='py-8 text-center text-sm text-muted-foreground'>暫無標籤，請先至標籤管理新增</p>
              )}
            </div>
          </ScrollArea>
          <div className='flex gap-2 pt-2'>
            <Button
              type='button'
              onClick={() => {
                onChange(draft)
                setOpen(false)
              }}
            >
              保存（{draft.length} 個）
            </Button>
            <Button type='button' variant='outline' onClick={() => setOpen(false)}>
              取消
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </>
  )
}

/** 封面上傳：預覽 + 選擇檔案上傳，新圖替換舊封面（寫入表單 cover URL） */
function CoverUpload({ value, onChange }: { value: string; onChange: (url: string) => void }) {
  const [uploading, setUploading] = useState(false)

  const handleFile = async (file: File | undefined) => {
    if (!file) return
    const formData = new FormData()
    formData.append('file', file)
    setUploading(true)
    try {
      const res = await api.post('/covers', formData, {
        headers: { 'Content-Type': 'multipart/form-data' },
      })
      onChange(res.data.url)
      toast.success('封面已上傳')
    } catch (err) {
      toast.error(getErrorMessage(err, '封面上傳失敗'))
    } finally {
      setUploading(false)
    }
  }

  return (
    <FormItem>
      <FormLabel>封面</FormLabel>
      <div className='flex items-start gap-4'>
        {value ? (
          <img
            src={value}
            alt='封面預覽'
            className='h-24 w-18 rounded-md border object-cover'
            onError={(e) => {
              ;(e.target as HTMLImageElement).style.display = 'none'
            }}
          />
        ) : (
          <div className='flex h-24 w-18 items-center justify-center rounded-md border bg-muted text-xs text-muted-foreground'>
            無封面
          </div>
        )}
        <div className='space-y-2'>
          <Input
            type='file'
            accept='image/jpeg,image/png,image/webp,image/gif,image/avif'
            disabled={uploading}
            onChange={(e) => handleFile(e.target.files?.[0])}
          />
          <p className='text-xs text-muted-foreground'>
            {uploading ? '上傳中...' : '支援 jpg/png/webp/gif/avif，5MB 以內；新圖會替換舊封面'}
          </p>
          {value && (
            <p className='max-w-xs truncate text-xs text-muted-foreground'>{value}</p>
          )}
        </div>
      </div>
      <FormMessage />
    </FormItem>
  )
}

export function BookFields() {
  return (
    <>
      <FormField
        name='title'
        render={({ field }) => (
          <FormItem>
            <FormLabel>書名</FormLabel>
            <FormControl>
              <Input placeholder='輸入書名' {...field} />
            </FormControl>
            <FormMessage />
          </FormItem>
        )}
      />
      <FormField
        name='author'
        render={({ field }) => (
          <FormItem>
            <FormLabel>作者</FormLabel>
            <FormControl>
              <Input placeholder='輸入作者' {...field} />
            </FormControl>
            <FormMessage />
          </FormItem>
        )}
      />
      <FormField
        name='cover'
        render={({ field }) => (
          <CoverUpload value={field.value ?? ''} onChange={field.onChange} />
        )}
      />
      <FormField
        name='description'
        render={({ field }) => (
          <FormItem>
            <FormLabel>簡介</FormLabel>
            <FormControl>
              <Textarea placeholder='輸入書籍簡介...' rows={4} {...field} />
            </FormControl>
            <FormDescription>選填</FormDescription>
            <FormMessage />
          </FormItem>
        )}
      />
      <div className='grid grid-cols-2 gap-4'>
        <FormField
          name='status'
          render={({ field }) => (
            <FormItem>
              <FormLabel>狀態</FormLabel>
              <Select onValueChange={field.onChange} value={field.value}>
                <FormControl>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                </FormControl>
                <SelectContent>
                  <SelectItem value='ongoing'>連載中</SelectItem>
                  <SelectItem value='completed'>已完結</SelectItem>
                </SelectContent>
              </Select>
              <FormMessage />
            </FormItem>
          )}
        />
      </div>
      <FormField
        name='is_adult'
        render={({ field }) => (
          <FormItem className='flex flex-row items-center justify-between rounded-lg border p-3'>
            <div className='space-y-0.5'>
              <FormLabel>18+ 內容</FormLabel>
              <FormDescription>
                開啟後前台封面預設顯示 18+ 遮罩，讀者需手動點開；會員可在用戶中心設定全部顯示。
              </FormDescription>
            </div>
            <FormControl>
              <Switch
                checked={!!field.value}
                onCheckedChange={field.onChange}
                aria-label='18+ 內容'
              />
            </FormControl>
          </FormItem>
        )}
      />
      <FormField
        name='tag_ids'
        render={({ field }) => (
          <FormItem>
            <FormLabel>標籤（多選）</FormLabel>
            <TagSelect value={field.value as number[]} onChange={(ids) => field.onChange(ids)} />
          </FormItem>
        )}
      />
    </>
  )
}
