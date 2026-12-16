import { useQuery } from '@tanstack/react-query'
import {
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import api from '@/lib/api'
import type { Book } from '@/features/books'

async function fetchBooks(): Promise<Book[]> {
  const res = await api.get('/books', { params: { limit: 100 } })
  return res.data
}

export function ChapterFields({ showBookSelect }: { showBookSelect?: boolean }) {
  const { data: books = [] } = useQuery({
    queryKey: ['books-for-chapter-form'],
    queryFn: fetchBooks,
    enabled: !!showBookSelect,
  })

  return (
    <>
      {showBookSelect && (
        <FormField
          name='book_id'
          render={({ field }) => (
            <FormItem>
              <FormLabel>書籍</FormLabel>
              <Select
                onValueChange={(v) => field.onChange(v === 'none' ? '' : v)}
                value={field.value || 'none'}
              >
                <FormControl>
                  <SelectTrigger>
                    <SelectValue placeholder='請選擇書籍' />
                  </SelectTrigger>
                </FormControl>
                <SelectContent>
                  <SelectItem value='none'>請選擇書籍</SelectItem>
                  {books.map((book) => (
                    <SelectItem key={book.id} value={String(book.id)}>
                      {book.title} - {book.author}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <FormMessage />
            </FormItem>
          )}
        />
      )}
      <div className='grid grid-cols-2 gap-4'>
        <FormField
          name='chapter_num'
          render={({ field }) => (
            <FormItem>
              <FormLabel>章節號</FormLabel>
              <FormControl>
                <Input type='number' min={1} placeholder='例如：1' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <FormField
          name='chapter_title'
          render={({ field }) => (
            <FormItem>
              <FormLabel>章節標題</FormLabel>
              <FormControl>
                <Input placeholder='例如：第一章 意外的開始' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
      </div>
      <FormField
        name='volume_name'
        render={({ field }) => (
          <FormItem>
            <FormLabel>卷名（選填，未分卷留空）</FormLabel>
            <FormControl>
              <Input placeholder='例如：第一卷（留空表示未分卷）' list='volume-suggestions' {...field} />
            </FormControl>
            <datalist id='volume-suggestions'>
              <option value='第一卷' />
              <option value='第二卷' />
              <option value='第三卷' />
              <option value='第四卷' />
              <option value='第五卷' />
            </datalist>
            <FormMessage />
          </FormItem>
        )}
      />
      <FormField
        name='content'
        render={({ field }) => (
          <FormItem>
            <FormLabel>章節內容</FormLabel>
            <FormControl>
              <Textarea
                placeholder='輸入章節正文內容...'
                rows={15}
                className='font-mono'
                {...field}
              />
            </FormControl>
            <FormMessage />
          </FormItem>
        )}
      />
    </>
  )
}
