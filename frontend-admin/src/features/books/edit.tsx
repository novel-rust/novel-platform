import { useEffect, useRef } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useMutation, useQuery } from '@tanstack/react-query'
import { useNavigate, useParams } from '@tanstack/react-router'
import { z } from 'zod'
import { toast } from 'sonner'
import { ArrowLeft, Upload } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Form } from '@/components/ui/form'
import { Skeleton } from '@/components/ui/skeleton'
import { ConfigDrawer } from '@/components/config-drawer'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'
import { BookFields } from './book-form'

const formSchema = z.object({
  title: z.string().min(1, '書名為必填'),
  author: z.string().min(1, '作者為必填'),
  cover: z.string().optional(),
  description: z.string().optional(),
  status: z.string().min(1),
  is_adult: z.boolean(),
  tag_ids: z.array(z.number()).optional(),
})

export function BookEdit() {
  const { id } = useParams({ from: '/_authenticated/books/$id/edit' })
  const navigate = useNavigate()
  const form = useForm<z.infer<typeof formSchema>>({
    resolver: zodResolver(formSchema),
    defaultValues: { is_adult: false, tag_ids: [] },
  })

  const { data: book, isLoading, error } = useQuery({
    queryKey: ['book', id],
    queryFn: async () => {
      const [bookRes, tagsRes] = await Promise.all([
        api.get(`/books/${id}`),
        api.get(`/books/${id}/tags`),
      ])
      return { ...bookRes.data, tag_ids: (tagsRes.data as { id: number }[]).map((t) => t.id) }
    },
  })

  useEffect(() => {
    if (book) {
      form.reset({
        title: book.title ?? '',
        author: book.author ?? '',
        cover: book.cover ?? '',
        description: book.description ?? '',
        status: book.status ?? 'ongoing',
        is_adult: (book as { is_adult?: boolean }).is_adult ?? false,
        tag_ids: (book as { tag_ids?: number[] }).tag_ids ?? [],
      })
    }
  }, [book, form])

  const mutation = useMutation({
    mutationFn: async (values: z.infer<typeof formSchema>) => {
      const bookRes = await api.put(`/books/${id}`, {
        title: values.title.trim(),
        author: values.author.trim(),
        cover: values.cover?.trim() ? values.cover.trim() : null,
        description: values.description?.trim() ? values.description.trim() : null,
        status: values.status,
        is_adult: values.is_adult,
      })
      await api.put(`/books/${id}/tags`, { tag_ids: values.tag_ids ?? [] })
      return bookRes
    },
    onSuccess: () => {
      toast.success('書籍已更新')
      navigate({ to: '/books' })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新書籍失敗')),
  })

  const fileInputRef = useRef<HTMLInputElement>(null)

  const importBook = async (file: File) => {
    const formData = new FormData()
    formData.append('file', file)

    try {
      const res = await api.post('/books/import', formData, {
        headers: { 'Content-Type': 'multipart/form-data' },
      })
      const { title, author, description } = res.data
      form.setValue('title', title, { shouldDirty: true })
      form.setValue('author', author, { shouldDirty: true })
      form.setValue('description', description ?? '', { shouldDirty: true })
      toast.success('已導入書名、作者與簡介')
    } catch (err) {
      toast.error(getErrorMessage(err, '導入書籍內容失敗'))
    }
  }

  const handleFileSelect = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (file) {
      importBook(file)
    }
    e.target.value = ''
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
          <Button variant='ghost' size='icon' onClick={() => navigate({ to: '/books' })}>
            <ArrowLeft className='h-5 w-5' />
          </Button>
          <h1 className='text-2xl font-bold tracking-tight'>編輯書籍</h1>
        </div>
        <Card className='max-w-2xl'>
          <CardHeader>
            <CardTitle>書籍資訊</CardTitle>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-4'>
                <Skeleton className='h-10 w-full' />
                <Skeleton className='h-10 w-full' />
                <Skeleton className='h-24 w-full' />
              </div>
            ) : error ? (
              <p className='text-sm text-destructive'>{getErrorMessage(error, '載入書籍失敗')}</p>
            ) : (
              <Form {...form}>
                <form onSubmit={form.handleSubmit((v) => mutation.mutate(v))} className='space-y-4'>
                  <BookFields />
                  <div className='flex items-center justify-between pt-4'>
                    <div className='flex gap-2'>
                      <Button type='submit' disabled={mutation.isPending}>
                        {mutation.isPending ? '保存中...' : '保存'}
                      </Button>
                      <Button type='button' variant='outline' onClick={() => navigate({ to: '/books' })}>
                        取消
                      </Button>
                    </div>
                    <div className='flex gap-2'>
                      <Button
                        type='button'
                        variant='outline'
                        onClick={() => fileInputRef.current?.click()}
                      >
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
