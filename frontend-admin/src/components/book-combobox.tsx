import { useEffect, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Check, ChevronsUpDown } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from '@/components/ui/command'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover'
import { cn } from '@/lib/utils'
import api from '@/lib/api'

interface BookHit {
  id: number
  title: string
  author: string
}

interface BookComboboxProps {
  /** 已選書籍 id（0 或 undefined 表示未選） */
  value: number | null | undefined
  /** 已選書籍標題（用於顯示；避免再載入全部書籍） */
  valueTitle?: string | null
  onChange: (id: number, title: string) => void
  placeholder?: string
  className?: string
}

/**
 * 可搜尋的書籍下拉框（server-side 搜尋，適合數萬本書籍）。
 * 使用 `/api/search` 依書名/作者模糊查詢，僅載入前 20 筆。
 */
export function BookCombobox({
  value,
  valueTitle,
  onChange,
  placeholder = '搜尋並選擇書籍…',
  className,
}: BookComboboxProps) {
  const [open, setOpen] = useState(false)
  const [search, setSearch] = useState('')
  const [debounced, setDebounced] = useState('')

  // 防抖，避免每次按鍵都打 API
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(search.trim()), 300)
    return () => clearTimeout(timer)
  }, [search])

  const { data: results = [], isFetching } = useQuery({
    queryKey: ['book-combobox-search', debounced],
    queryFn: async () => {
      const res = await api.get('/search', {
        params: { q: debounced, limit: 20 },
      })
      return res.data as BookHit[]
    },
    enabled: debounced.length > 0,
  })

  const handleSelect = (book: BookHit) => {
    onChange(book.id, book.title)
    setOpen(false)
  }

  const display = valueTitle || (value ? `書籍 #${value}` : placeholder)

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          type='button'
          variant='outline'
          role='combobox'
          aria-expanded={open}
          className={cn('w-full justify-between font-normal', className)}
        >
          <span className={cn('truncate', !valueTitle && !value && 'text-muted-foreground')}>
            {display}
          </span>
          <ChevronsUpDown className='ms-2 h-4 w-4 shrink-0 opacity-50' />
        </Button>
      </PopoverTrigger>
      <PopoverContent className='w-[380px] p-0' align='start'>
        <Command shouldFilter={false}>
          <CommandInput
            placeholder='輸入書名或作者搜尋…'
            value={search}
            onValueChange={setSearch}
          />
          <CommandList>
            {!isFetching && (
              <CommandEmpty>
                {debounced.length === 0 ? '請輸入關鍵字' : '查無結果'}
              </CommandEmpty>
            )}
            {isFetching && (
              <div className='py-6 text-center text-sm text-muted-foreground'>
                搜尋中…
              </div>
            )}
            {results.map((book) => (
              <CommandItem
                key={book.id}
                value={String(book.id)}
                onSelect={() => handleSelect(book)}
              >
                <Check
                  className={cn(
                    'me-2 h-4 w-4 shrink-0',
                    value === book.id ? 'opacity-100' : 'opacity-0'
                  )}
                />
                <div className='flex min-w-0 flex-col'>
                  <span className='truncate text-sm'>{book.title}</span>
                  <span className='truncate text-xs text-muted-foreground'>
                    {book.author}
                  </span>
                </div>
              </CommandItem>
            ))}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  )
}
