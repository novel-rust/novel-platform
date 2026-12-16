import { useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { z } from 'zod'
import { toast } from 'sonner'
import { Pencil, Plus, Trash2, ArrowUp, ArrowDown, Database } from 'lucide-react'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Checkbox } from '@/components/ui/checkbox'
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
import { Skeleton } from '@/components/ui/skeleton'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { ConfigDrawer } from '@/components/config-drawer'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

export interface Tag {
  id: number
  name: string
  group_name: string
  group_sort_order: number
  sort_order: number
  is_featured: boolean
  is_enabled: boolean
  created_at: string
}

const formSchema = z.object({
  name: z.string().min(1, '標籤名稱為必填'),
  group_name: z.string().optional(),
})

async function fetchTags(): Promise<Tag[]> {
  const res = await api.get('/tags')
  return res.data
}

export function Tags() {
  const queryClient = useQueryClient()
  const [dialogOpen, setDialogOpen] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState<Tag | null>(null)
  const [editing, setEditing] = useState<Tag | null>(null)
  const [customGroup, setCustomGroup] = useState(false)

  const { data: tags = [], isLoading, error } = useQuery({
    queryKey: ['tags'],
    queryFn: fetchTags,
  })

  const form = useForm<z.infer<typeof formSchema>>({
    resolver: zodResolver(formSchema),
    defaultValues: { name: '', group_name: '' },
  })

  const saveMutation = useMutation({
    mutationFn: (values: z.infer<typeof formSchema>) => {
      const payload = {
        name: values.name.trim(),
        group_name: values.group_name?.trim() ? values.group_name.trim() : '其他',
      }
      return editing
        ? api.put(`/tags/${editing.id}`, payload)
        : api.post('/tags', payload)
    },
    onSuccess: () => {
      toast.success(editing ? '標籤已更新' : '標籤已新增')
      setDialogOpen(false)
      setEditing(null)
      queryClient.invalidateQueries({ queryKey: ['tags'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '提交失敗')),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/tags/${id}`),
    onSuccess: () => {
      toast.success('標籤已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['tags'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除失敗')),
  })

  const openCreate = () => {
    setEditing(null)
    form.reset({ name: '', group_name: '' })
    setCustomGroup(false)
    setDialogOpen(true)
  }

  const openEdit = (tag: Tag) => {
    setEditing(tag)
    form.reset({ name: tag.name, group_name: tag.group_name })
    // 如果標籤的分組不在已有分組列表中，顯示自訂輸入
    const existingGroups = [...new Set(tags.map((t) => t.group_name))]
    setCustomGroup(!existingGroups.includes(tag.group_name))
    setDialogOpen(true)
  }

  const handleDelete = (tag: Tag) => setConfirmDelete(tag)

  // 依分組分組顯示（按 group_sort_order 排序，組內按 sort_order 排序）
  const grouped = (() => {
    const map = new Map<string, Tag[]>()
    for (const tag of tags) {
      if (!map.has(tag.group_name)) map.set(tag.group_name, [])
      map.get(tag.group_name)!.push(tag)
    }
    for (const [, list] of map) {
      list.sort((a, b) => {
        if (a.sort_order !== b.sort_order) return a.sort_order - b.sort_order
        return a.id - b.id
      })
    }
    return [...map.entries()].sort((a, b) => {
      const sa = a[1][0]?.group_sort_order ?? 0
      const sb = b[1][0]?.group_sort_order ?? 0
      if (sa !== sb) return sa - sb
      return a[0].localeCompare(b[0])
    })
  })()

  const sortMutation = useMutation({
    mutationFn: (groups: { group_name: string; sort_order: number }[]) =>
      api.put('/tags/groups/sort', { groups }),
    onSuccess: () => {
      toast.success('分組排序已更新')
      queryClient.invalidateQueries({ queryKey: ['tags'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '排序更新失敗')),
  })

  const moveGroup = (index: number, direction: 'up' | 'down') => {
    const newGrouped = [...grouped]
    const targetIndex = direction === 'up' ? index - 1 : index + 1
    if (targetIndex < 0 || targetIndex >= newGrouped.length) return
    // swap
    ;[newGrouped[index], newGrouped[targetIndex]] = [newGrouped[targetIndex], newGrouped[index]]
    const groups = newGrouped.map(([name], i) => ({ group_name: name, sort_order: i }))
    sortMutation.mutate(groups)
  }

  const tagSortMutation = useMutation({
    mutationFn: (tags: { id: number; sort_order: number }[]) =>
      api.put('/tags/sort', { tags }),
    onSuccess: () => {
      toast.success('標籤排序已更新')
      queryClient.invalidateQueries({ queryKey: ['tags'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '排序更新失敗')),
  })

  const featuredMutation = useMutation({
    mutationFn: ({ id, is_featured }: { id: number; is_featured: boolean }) =>
      api.put(`/tags/${id}`, { is_featured }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['tags'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新精選狀態失敗')),
  })

  const enabledMutation = useMutation({
    mutationFn: ({ id, is_enabled }: { id: number; is_enabled: boolean }) =>
      api.put(`/tags/${id}`, { is_enabled }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['tags'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '更新啟用狀態失敗')),
  })

  const generateCacheMutation = useMutation({
    mutationFn: () => api.post('/tags/generate-cache'),
    onSuccess: (res) => {
      toast.success(
        `已生成快取：精選 ${res.data.featured_count} 個，已啟用 ${res.data.enabled_count} 個`,
      )
    },
    onError: (err) => toast.error(getErrorMessage(err, '生成快取失敗')),
  })

  const moveTag = (groupIndex: number, tagIndex: number, direction: 'up' | 'down') => {
    const group = grouped[groupIndex]
    if (!group) return
    const list = [...group[1]]
    const targetIndex = direction === 'up' ? tagIndex - 1 : tagIndex + 1
    if (targetIndex < 0 || targetIndex >= list.length) return
    ;[list[tagIndex], list[targetIndex]] = [list[targetIndex], list[tagIndex]]
    const tags = list.map((t, i) => ({ id: t.id, sort_order: i }))
    tagSortMutation.mutate(tags)
  }

  return (
    <>
      <Header>
        <div className='me-auto' />
        <ThemeSwitch />
        <ConfigDrawer />
        <ProfileDropdown />
      </Header>

      <Main>
        <div className='mb-2 flex items-center justify-between space-y-2'>
          <h1 className='text-2xl font-bold tracking-tight'>標籤管理</h1>
          <div className='flex gap-2'>
            <Button
              variant='outline'
              onClick={() => generateCacheMutation.mutate()}
              disabled={generateCacheMutation.isPending}
            >
              <Database className='mr-2 h-4 w-4' />
              {generateCacheMutation.isPending ? '生成中...' : '一鍵生成快取'}
            </Button>
            <Button onClick={openCreate}>
              <Plus className='mr-2 h-4 w-4' /> 新增標籤
            </Button>
          </div>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入標籤失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardDescription>共 {tags.length} 個標籤，分 {grouped.length} 組</CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3, 4, 5].map((i) => (
                  <Skeleton key={i} className='h-12 w-full' />
                ))}
              </div>
            ) : tags.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>暫無標籤資料</p>
            ) : (
              <div className='space-y-6'>
                {grouped.map(([group, list], index) => (
                  <div key={group}>
                    <div className='mb-2 flex items-center gap-2'>
                      <h3 className='text-base font-semibold'>
                        {group}（{list.length} 個）
                      </h3>
                      <div className='flex gap-1'>
                        <Button
                          variant='ghost'
                          size='icon'
                          className='h-7 w-7'
                          onClick={() => moveGroup(index, 'up')}
                          disabled={index === 0 || sortMutation.isPending}
                        >
                          <ArrowUp className='h-3.5 w-3.5' />
                        </Button>
                        <Button
                          variant='ghost'
                          size='icon'
                          className='h-7 w-7'
                          onClick={() => moveGroup(index, 'down')}
                          disabled={index === grouped.length - 1 || sortMutation.isPending}
                        >
                          <ArrowDown className='h-3.5 w-3.5' />
                        </Button>
                      </div>
                    </div>
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <TableHead>ID</TableHead>
                          <TableHead>標籤</TableHead>
                          <TableHead>分組</TableHead>
                          <TableHead>排序</TableHead>
                          <TableHead>精選</TableHead>
                          <TableHead>啟用</TableHead>
                          <TableHead>建立時間</TableHead>
                          <TableHead className='text-right'>操作</TableHead>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {list.map((tag, tagIndex) => (
                          <TableRow key={tag.id}>
                            <TableCell className='text-muted-foreground'>{tag.id}</TableCell>
                            <TableCell className='font-medium'>{tag.name}</TableCell>
                            <TableCell className='text-muted-foreground'>{tag.group_name}</TableCell>
                            <TableCell>
                              <div className='flex gap-1'>
                                <Button
                                  variant='ghost'
                                  size='icon'
                                  className='h-7 w-7'
                                  onClick={() => moveTag(index, tagIndex, 'up')}
                                  disabled={tagIndex === 0 || tagSortMutation.isPending}
                                >
                                  <ArrowUp className='h-3.5 w-3.5' />
                                </Button>
                                <Button
                                  variant='ghost'
                                  size='icon'
                                  className='h-7 w-7'
                                  onClick={() => moveTag(index, tagIndex, 'down')}
                                  disabled={tagIndex === list.length - 1 || tagSortMutation.isPending}
                                >
                                  <ArrowDown className='h-3.5 w-3.5' />
                                </Button>
                              </div>
                            </TableCell>
                            <TableCell>
                              <Checkbox
                                checked={tag.is_featured}
                                onCheckedChange={(checked) =>
                                  featuredMutation.mutate({ id: tag.id, is_featured: !!checked })
                                }
                                disabled={featuredMutation.isPending}
                              />
                            </TableCell>
                            <TableCell>
                              <Checkbox
                                checked={tag.is_enabled}
                                onCheckedChange={(checked) =>
                                  enabledMutation.mutate({ id: tag.id, is_enabled: !!checked })
                                }
                                disabled={enabledMutation.isPending}
                              />
                            </TableCell>
                            <TableCell className='text-muted-foreground'>{tag.created_at}</TableCell>
                            <TableCell>
                              <div className='flex justify-end gap-2'>
                                <Button variant='ghost' size='icon' onClick={() => openEdit(tag)}>
                                  <Pencil className='h-4 w-4' />
                                </Button>
                                <Button
                                  variant='ghost'
                                  size='icon'
                                  onClick={() => handleDelete(tag)}
                                  className='text-destructive'
                                >
                                  <Trash2 className='h-4 w-4' />
                                </Button>
                              </div>
                            </TableCell>
                          </TableRow>
                        ))}
                      </TableBody>
                    </Table>
                  </div>
                ))}
              </div>
            )}
          </CardContent>
        </Card>

        <Dialog
          open={dialogOpen}
          onOpenChange={(open) => {
            setDialogOpen(open)
            if (!open) {
              setEditing(null)
              setCustomGroup(false)
            }
          }}
        >
          <DialogContent>
            <DialogHeader>
              <DialogTitle>{editing ? '編輯標籤' : '新增標籤'}</DialogTitle>
              <DialogDescription>{editing ? '編輯標籤資訊' : '新增一個書籍標籤'}</DialogDescription>
            </DialogHeader>
            <Form {...form}>
              <form onSubmit={form.handleSubmit((v) => saveMutation.mutate(v))} className='space-y-4'>
                <FormField
                  control={form.control}
                  name='name'
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>標籤名稱</FormLabel>
                      <FormControl>
                        <Input placeholder='輸入標籤名稱' {...field} />
                      </FormControl>
                      <FormMessage />
                    </FormItem>
                  )}
                />
                <FormField
                  control={form.control}
                  name='group_name'
                  render={({ field }) => {
                    const existingGroups = [...new Set(tags.map((t) => t.group_name))].sort()
                    return (
                      <FormItem>
                        <FormLabel>分組</FormLabel>
                        <FormControl>
                          {customGroup ? (
                            <div className='flex gap-2'>
                              <Input
                                placeholder='輸入新分組名稱'
                                {...field}
                                className='flex-1'
                              />
                              <Button
                                type='button'
                                variant='outline'
                                size='sm'
                                onClick={() => {
                                  setCustomGroup(false)
                                  form.setValue('group_name', existingGroups[0] ?? '其他')
                                }}
                              >
                                返回選擇
                              </Button>
                            </div>
                          ) : (
                            <Select
                              value={field.value || '其他'}
                              onValueChange={(v) => {
                                if (v === '__custom__') {
                                  setCustomGroup(true)
                                  form.setValue('group_name', '')
                                } else {
                                  field.onChange(v)
                                }
                              }}
                            >
                              <SelectTrigger className='w-full'>
                                <SelectValue placeholder='選擇分組' />
                              </SelectTrigger>
                              <SelectContent>
                                {existingGroups.map((g) => (
                                  <SelectItem key={g} value={g}>
                                    {g}
                                  </SelectItem>
                                ))}
                                <SelectItem value='其他'>其他</SelectItem>
                                <SelectItem value='__custom__'>＋ 新增分組...</SelectItem>
                              </SelectContent>
                            </Select>
                          )}
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )
                  }}
                />
                <div className='flex gap-2 pt-2'>
                  <Button type='submit' disabled={saveMutation.isPending}>
                    {saveMutation.isPending ? '提交中...' : editing ? '保存' : '新增'}
                  </Button>
                  <Button type='button' variant='outline' onClick={() => setDialogOpen(false)}>
                    取消
                  </Button>
                </div>
              </form>
            </Form>
          </DialogContent>
        </Dialog>
        <ConfirmDialog
          open={!!confirmDelete}
          onOpenChange={(open) => !open && setConfirmDelete(null)}
          title='確認刪除'
          desc={"確定要刪除標籤「" + (confirmDelete?.name ?? '') + "」嗎？（同時移除書籍關聯）"}
          confirmText='刪除'
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.id)}
        />
      </Main>
    </>
  )
}

