import { useEffect, useRef, useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useMutation, useQuery } from '@tanstack/react-query'
import { useNavigate, useParams } from '@tanstack/react-router'
import { z } from 'zod'
import { toast } from 'sonner'
import { ArrowLeft, Languages, Loader2, Upload } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Form } from '@/components/ui/form'
import { Label } from '@/components/ui/label'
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
import { ChapterFields } from './chapter-form'

const formSchema = z.object({
  book_id: z.string().optional(),
  chapter_num: z.string().optional(),
  chapter_title: z.string().min(1, '章節標題為必填'),
  volume_name: z.string().optional(),
  content: z.string().min(1, '章節內容為必填'),
})

export function ChapterEdit() {
  const { bookId, chapterNum } = useParams({
    from: '/_authenticated/chapters/$bookId/$chapterNum/edit',
  })
  const navigate = useNavigate()
  const form = useForm<z.infer<typeof formSchema>>({
    resolver: zodResolver(formSchema),
  })

  // 繁簡轉換模式（預設不處理）
  const [convertMode, setConvertMode] = useState<'none' | 's2twp' | 'tw2sp'>(
    'none'
  )
  const [isConverting, setIsConverting] = useState(false)

  const { data, isLoading, error } = useQuery({
    queryKey: ['chapter', bookId, chapterNum],
    queryFn: async () => {
      const [chapterRes, bookRes] = await Promise.all([
        api.get(`/chapters/${bookId}/${chapterNum}`),
        api.get(`/books/${bookId}`),
      ])
      return { chapter: chapterRes.data, book: bookRes.data }
    },
  })

  useEffect(() => {
    if (data) {
      form.reset({
        book_id: bookId,
        chapter_num: chapterNum,
        chapter_title: data.chapter.chapter_title ?? '',
        content: data.chapter.content ?? '',
        volume_name: data.chapter.volume_name ?? '',
      })
    }
  }, [data, form, bookId, chapterNum])

  const mutation = useMutation({
    mutationFn: (values: z.infer<typeof formSchema>) =>
      api.put(`/chapters/${bookId}/${chapterNum}`, {
        chapter_num: Number(values.chapter_num),
        chapter_title: values.chapter_title.trim(),
        content: values.content.trim(),
        volume_name: values.volume_name?.trim() ?? '',
      }),
    onSuccess: (res) => {
      toast.success(`章節已更新；成人內容 ${res.data?.adult_ratio ?? 0}%`)
      navigate({ to: '/chapters', search: { book_id: Number(bookId) } })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新章節失敗')),
  })

  const fileInputRef = useRef<HTMLInputElement>(null)

  const importChapter = async (file: File) => {
    const formData = new FormData()
    formData.append('book_id', bookId)
    formData.append('file', file)

    try {
      const res = await api.post('/chapters/import', formData, {
        headers: { 'Content-Type': 'multipart/form-data' },
      })
      const { chapter_title, content } = res.data
      form.setValue('chapter_title', chapter_title)
      form.setValue('content', content)
      toast.success('章節內容已導入')
    } catch (err) {
      toast.error(getErrorMessage(err, '導入章節內容失敗'))
    }
  }

  const handleFileSelect = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (file) {
      importChapter(file)
    }
    e.target.value = ''
  }

  // 對章節標題與內容套用 s2twp / tw2sp 轉換
  const applyConversion = async () => {
    if (convertMode === 'none') return
    setIsConverting(true)
    try {
      const [titleRes, contentRes] = await Promise.all([
        api.post('/tools/convert', {
          text: form.getValues('chapter_title') ?? '',
          mode: convertMode,
        }),
        api.post('/tools/convert', {
          text: form.getValues('content') ?? '',
          mode: convertMode,
        }),
      ])
      form.setValue('chapter_title', titleRes.data.text, { shouldDirty: true })
      form.setValue('content', contentRes.data.text, { shouldDirty: true })
      toast.success('已套用繁簡轉換，請確認內容後儲存')
    } catch (err) {
      toast.error(getErrorMessage(err, '轉換失敗'))
    } finally {
      setIsConverting(false)
    }
  }

  return (
    <>
      <Header>
        <ThemeSwitch />
        <ConfigDrawer />
        <ProfileDropdown />
      </Header>
      <Main>
        <div className='mb-2 flex items-center gap-4'>
          <Button variant='ghost' size='icon' onClick={() => navigate({ to: '/chapters', search: { book_id: Number(bookId) } })}>
            <ArrowLeft className='h-5 w-5' />
          </Button>
          <h1 className='text-2xl font-bold tracking-tight'>
            編輯章節
            {data?.book?.title && (
              <span className='ml-2 text-base font-normal text-muted-foreground'>
                - 《{data.book.title}》第 {chapterNum} 章
              </span>
            )}
          </h1>
          {data?.chapter?.adult_ratio !== undefined && (
            <Badge variant='outline'>
              成人內容 {data.chapter.adult_ratio}%
            </Badge>
          )}
        </div>
        <Card className='max-w-3xl'>
          <CardHeader>
            <CardTitle>章節資訊</CardTitle>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-4'>
                <Skeleton className='h-10 w-full' />
                <Skeleton className='h-64 w-full' />
              </div>
            ) : error ? (
              <p className='text-sm text-destructive'>{getErrorMessage(error, '載入章節失敗')}</p>
            ) : (
              <Form {...form}>
                <form onSubmit={form.handleSubmit((v) => mutation.mutate(v))} className='space-y-4'>
                  <ChapterFields />
                  <div className='flex flex-wrap items-end gap-3 rounded-md border p-3'>
                    <div className='grid gap-1'>
                      <Label>繁簡轉換</Label>
                      <Select
                        value={convertMode}
                        onValueChange={(v) =>
                          setConvertMode(v as 'none' | 's2twp' | 'tw2sp')
                        }
                      >
                        <SelectTrigger className='w-[260px]'>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value='none'>不處理（預設）</SelectItem>
                          <SelectItem value='s2twp'>簡體 → 繁體（臺灣）</SelectItem>
                          <SelectItem value='tw2sp'>繁體（臺灣）→ 簡體</SelectItem>
                        </SelectContent>
                      </Select>
                    </div>
                    <Button
                      type='button'
                      variant='outline'
                      onClick={applyConversion}
                      disabled={convertMode === 'none' || isConverting}
                    >
                      {isConverting ? (
                        <Loader2 className='mr-2 h-4 w-4 animate-spin' />
                      ) : (
                        <Languages className='mr-2 h-4 w-4' />
                      )}
                      套用轉換
                    </Button>
                    <p className='text-xs text-muted-foreground'>
                      對章節標題與內容套用轉換，套用後請確認再儲存
                    </p>
                  </div>
                  <div className='flex items-center justify-between pt-4'>
                    <div className='flex gap-2'>
                      <Button type='submit' disabled={mutation.isPending}>
                        {mutation.isPending ? '保存中...' : '保存'}
                      </Button>
                      <Button type='button' variant='outline' onClick={() => navigate({ to: '/chapters', search: { book_id: Number(bookId) } })}>
                        取消
                      </Button>
                    </div>
                    <div className='flex gap-2'>
                      <Button type='button' variant='outline' onClick={() => fileInputRef.current?.click()}>
                        <Upload className='mr-2 h-4 w-4' /> 導入內容
                      </Button>
                      <input
                        ref={fileInputRef}
                        type='file'
                        accept='.md,.txt'
                        className='hidden'
                        onChange={handleFileSelect}
                      />
                    </div>
                  </div>
                </form>
              </Form>
            )}
          </CardContent>
        </Card>
      </Main>
    </>
  )
}
