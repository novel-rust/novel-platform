import { useState } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Link, useSearch } from '@tanstack/react-router'
import { ArrowLeft, ChevronDown, Eye, EyeOff, Pencil, Plus, Trash2, Upload } from 'lucide-react'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { Skeleton } from '@/components/ui/skeleton'
import { ConfigDrawer } from '@/components/config-drawer'
import { ConfirmDialog } from '@/components/confirm-dialog'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'
import { toast } from 'sonner'

export interface Chapter {
  id: number
  book_id: number
  chapter_num: number
  chapter_title: string
  /// 是否隱藏（true = 前台不顯示）
  is_hidden: boolean
  content_offset: number
  content_length: number
  word_count: number
  /// 成人內容佔比（整數百分比）
  adult_ratio: number
  /// 有效字元數
  effective_char_count: number
  /// 成人段落有效字元數
  adult_effective_char_count: number
  created_at: string
  volume_name: string
}

/**
 * 章節管理（僅由書籍頁「章節」入口進入，URL 必帶 ?book_id=）
 * 不另設獨立入口，避免書籍眾多時下拉選擇器無法顯示。
 */
export function Chapters() {
  const search = useSearch({ from: '/_authenticated/chapters/' })
  const bookId = search.book_id ? String(search.book_id) : ''
  const queryClient = useQueryClient()
  const [confirmDelete, setConfirmDelete] = useState<Chapter | null>(null)
  const [renameVolumeTarget, setRenameVolumeTarget] = useState<string | null>(null)
  const [renameVolumeInput, setRenameVolumeInput] = useState('')
  const [selectedChapterIds, setSelectedChapterIds] = useState<Set<number>>(new Set())
  const [batchDeleteOpen, setBatchDeleteOpen] = useState(false)
  const [moveVolumeOpen, setMoveVolumeOpen] = useState(false)
  const [moveVolumeVolume, setMoveVolumeVolume] = useState('')

  const { data: book } = useQuery({
    queryKey: ['book', bookId],
    queryFn: async () => {
      const res = await api.get(`/books/${bookId}`)
      return res.data
    },
    enabled: !!bookId,
  })

  const {
    data: chapters = [],
    isLoading,
    error,
  } = useQuery({
    queryKey: ['chapters', bookId],
    queryFn: async () => {
      const res = await api.get(`/books/${bookId}/chapters`)
      return res.data as Chapter[]
    },
    enabled: !!bookId,
  })

  const deleteMutation = useMutation({
    mutationFn: (chapterNum: number) =>
      api.delete(`/chapters/${bookId}/${chapterNum}`),
    onSuccess: () => {
      toast.success('章節已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['chapters', bookId] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除章節失敗')),
  })

  const hideMutation = useMutation({
    mutationFn: ({ chapterNum, is_hidden }: { chapterNum: number; is_hidden: boolean }) =>
      api.put(`/chapters/${bookId}/${chapterNum}`, { is_hidden }),
    onSuccess: (_data, variables) => {
      toast.success(variables.is_hidden ? '章節已隱藏' : '章節已顯示')
      queryClient.invalidateQueries({ queryKey: ['chapters', bookId] })
      queryClient.invalidateQueries({ queryKey: ['book', bookId] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '切換隱藏狀態失敗')),
  })

  const renameVolumeMutation = useMutation({
    mutationFn: ({ oldName, newName }: { oldName: string; newName: string }) =>
      api.put(`/books/${bookId}/volumes`, {
        old_name: oldName,
        new_name: newName,
      }),
    onSuccess: (res) => {
      toast.success(
        `已將卷「${renameVolumeTarget}」重新命名為「${res.data?.new_name ?? ''}」`
      )
      setRenameVolumeTarget(null)
      setRenameVolumeInput('')
      queryClient.invalidateQueries({ queryKey: ['chapters', bookId] })
      queryClient.invalidateQueries({ queryKey: ['book', bookId] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '重新命名卷失敗')),
  })

  const batchMutation = useMutation({
    mutationFn: ({
      action,
      ids,
    }: {
      action: 'hide' | 'show' | 'delete'
      ids: number[]
    }) => api.post('/chapters/batch', { action, ids }),
    onSuccess: (res, variables) => {
      const label =
        variables.action === 'hide'
          ? '隱藏'
          : variables.action === 'show'
            ? '顯示'
            : '刪除'
      toast.success(`已${label} ${res.data?.affected ?? 0} 章`)
      setSelectedChapterIds(new Set())
      setBatchDeleteOpen(false)
      queryClient.invalidateQueries({ queryKey: ['chapters', bookId] })
      queryClient.invalidateQueries({ queryKey: ['book', bookId] })
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, '批量操作失敗'))
      setBatchDeleteOpen(false)
    },
  })

  const moveVolumeMutation = useMutation({
    mutationFn: ({
      ids,
      volume_name,
    }: {
      ids: number[]
      volume_name: string
    }) => api.post('/chapters/batch/move-volume', { ids, volume_name }),
    onSuccess: (res) => {
      toast.success(`已將 ${res.data?.affected ?? 0} 章遷移至卷「${res.data?.volume_name ?? ''}」`)
      setSelectedChapterIds(new Set())
      setMoveVolumeOpen(false)
      queryClient.invalidateQueries({ queryKey: ['chapters', bookId] })
      queryClient.invalidateQueries({ queryKey: ['book', bookId] })
    },
    onError: (err) => {
      toast.error(getErrorMessage(err, '批量遷移失敗'))
      setMoveVolumeOpen(false)
    },
  })

  const clearSelection = () => setSelectedChapterIds(new Set())

  const toggleChapterSelection = (id: number, checked: boolean) => {
    setSelectedChapterIds((prev) => {
      const next = new Set(prev)
      if (checked) next.add(id)
      else next.delete(id)
      return next
    })
  }

  const toggleVolumeSelection = (list: Chapter[], checked: boolean) => {
    setSelectedChapterIds((prev) => {
      const next = new Set(prev)
      for (const ch of list) {
        if (checked) next.add(ch.id)
        else next.delete(ch.id)
      }
      return next
    })
  }

  const handleDelete = (chapter: Chapter) => setConfirmDelete(chapter)

  const handleToggleHidden = (chapter: Chapter) => {
    hideMutation.mutate({
      chapterNum: chapter.chapter_num,
      is_hidden: !chapter.is_hidden,
    })
  }

  // 批量導入
  const [importOpen, setImportOpen] = useState(false)
  const [importFiles, setImportFiles] = useState<File[]>([])
  const [importVolume, setImportVolume] = useState('')
  const [importing, setImporting] = useState(false)
  const [collapsedVolumes, setCollapsedVolumes] = useState<Set<string>>(new Set())

  const importBatchMutation = useMutation({
    mutationFn: async () => {
      const formData = new FormData()
      formData.append('book_id', bookId)
      if (importVolume.trim()) {
        formData.append('volume_name', importVolume.trim())
      }
      for (const f of importFiles) {
        formData.append('files', f)
      }
      const res = await api.post('/chapters/import-batch', formData)
      return res.data
    },
    onSuccess: (res: any) => {
      toast.success(`已匯入 ${res.imported} 章`)
      setImportOpen(false)
      setImportFiles([])
      setImportVolume('')
      setImporting(false)
      queryClient.invalidateQueries({ queryKey: ['chapters', bookId] })
    },
    onError: (err: any) => {
      setImporting(false)
      toast.error(getErrorMessage(err, '批量匯入失敗'))
    },
  })

  const handleImportFileSelect = (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files ?? [])
    if (files.length > 200) {
      toast.error(`最多只能上傳 200 個檔案，已自動截取前 200 個（共選擇 ${files.length} 個）`)
      setImportFiles(files.slice(0, 200))
    } else {
      setImportFiles(files)
    }
    e.target.value = ''
  }

  // 按卷分組（保持章節號順序，卷按首次出現排序；空卷名顯示「未分卷」）
  const grouped = (() => {
    const map = new Map<string, Chapter[]>()
    for (const ch of chapters) {
      const key = ch.volume_name || ''
      if (!map.has(key)) map.set(key, [])
      map.get(key)!.push(ch)
    }
    return [...map.entries()]
  })()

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
          <div className='flex items-center gap-4'>
            <Link to='/books'>
              <Button variant='ghost' size='icon'>
                <ArrowLeft className='h-5 w-5' />
              </Button>
            </Link>
            <h1 className='text-2xl font-bold tracking-tight'>
              章節管理{book ? <span className='ml-2 text-base font-normal text-muted-foreground'>- 《{book.title}》</span> : ''}
            </h1>
          </div>
          <div className='flex items-center gap-4'>
            <Link to='/chapters/create' search={{ book_id: bookId ? Number(bookId) : undefined }}>
              <Button disabled={!bookId}>
                <Plus className='mr-2 h-4 w-4' /> 新增章節
              </Button>
            </Link>
            <Button
              variant='outline'
              onClick={() => setImportOpen(true)}
              disabled={!bookId}
            >
              <Upload className='mr-2 h-4 w-4' /> 批量導入
            </Button>
          </div>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入章節失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardDescription>
              {!bookId
                ? '請從書籍管理頁面點擊「章節」入口進入'
                : `共 ${chapters.length} 章`}
            </CardDescription>
          </CardHeader>
          <CardContent>
            {selectedChapterIds.size > 0 && (
              <div className='mb-4 flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/40 px-3 py-2'>
                <span className='text-sm'>已選 {selectedChapterIds.size} 章</span>
                <div className='flex flex-wrap gap-2'>
                  <Button
                    size='sm'
                    variant='outline'
                    onClick={() =>
                      batchMutation.mutate({
                        action: 'hide',
                        ids: [...selectedChapterIds],
                      })
                    }
                    disabled={batchMutation.isPending}
                  >
                    隱藏
                  </Button>
                  <Button
                    size='sm'
                    variant='outline'
                    onClick={() =>
                      batchMutation.mutate({
                        action: 'show',
                        ids: [...selectedChapterIds],
                      })
                    }
                    disabled={batchMutation.isPending}
                  >
                    顯示
                  </Button>
                  <Button
                    size='sm'
                    variant='destructive'
                    onClick={() => setBatchDeleteOpen(true)}
                    disabled={batchMutation.isPending}
                  >
                    刪除
                  </Button>
                  <Button
                    size='sm'
                    variant='outline'
                    onClick={() => {
                      setMoveVolumeVolume('')
                      setMoveVolumeOpen(true)
                    }}
                    disabled={moveVolumeMutation.isPending}
                  >
                    遷移卷
                  </Button>
                  <Button size='sm' variant='ghost' onClick={clearSelection}>
                    取消選取
                  </Button>
                </div>
              </div>
            )}
            {!bookId ? (
              <div className='py-12 text-center'>
                <p className='mb-4 text-muted-foreground'>請先至書籍管理頁面選擇書籍</p>
                <Link to='/books'>
                  <Button>前往書籍管理</Button>
                </Link>
              </div>
            ) : isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3, 4, 5].map((i) => (
                  <Skeleton key={i} className='h-12 w-full' />
                ))}
              </div>
            ) : chapters.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>
                《{book?.title}》暫無章節
              </p>
            ) : (
              <div className='space-y-6'>
                {grouped.map(([volume, list]) => {
                  const volumeKey = volume || 'none'
                  const isCollapsed = collapsedVolumes.has(volumeKey)
                  return (
                    <div key={volumeKey} className='mb-4'>
                      <div className='flex items-center gap-2 mb-1 cursor-pointer' onClick={() => {
                        const newSet = new Set(collapsedVolumes)
                        if (newSet.has(volumeKey)) {
                          newSet.delete(volumeKey)
                        } else {
                          newSet.add(volumeKey)
                        }
                        setCollapsedVolumes(newSet)
                      }}>
                        <Checkbox
                          checked={list.every((ch) =>
                            selectedChapterIds.has(ch.id)
                          )}
                          onCheckedChange={(checked) =>
                            toggleVolumeSelection(list, checked === true)
                          }
                          onClick={(e) => e.stopPropagation()}
                          aria-label='選取本卷全部章節'
                        />
                        <span className='text-sm font-semibold'>
                          {volume || '未分卷'}
                        </span>
                        <span className='text-xs text-muted-foreground'>{list.length} 章</span>
                        {volume && (
                          <Button
                            variant='ghost'
                            size='icon'
                            className='h-6 w-6'
                            title='重新命名卷'
                            onClick={(e) => {
                              e.stopPropagation()
                              setRenameVolumeTarget(volume)
                              setRenameVolumeInput(volume)
                            }}
                          >
                            <Pencil className='h-3.5 w-3.5' />
                          </Button>
                        )}
                        <span className={`text-xs transition-transform duration-200 ${!isCollapsed ? 'rotate-180' : ''}`}>
                          <ChevronDown className='h-3 w-3' />
                        </span>
                      </div>
                      {!isCollapsed && (
                        <div className='mt-2 space-y-1'>
                          <Table>
                            <TableHeader>
                              <TableRow>
                                <TableHead className='w-10'></TableHead>
                                <TableHead>章節號</TableHead>
                                <TableHead>章節標題</TableHead>
                                <TableHead>字數</TableHead>
                                <TableHead className='text-center'>成人內容</TableHead>
                                <TableHead>建立時間</TableHead>
                                <TableHead className='text-right'>操作</TableHead>
                              </TableRow>
                            </TableHeader>
                            <TableBody>
                              {list.map((chapter) => (
                                <TableRow key={chapter.id}>
                                  <TableCell className='w-10'>
                                    <Checkbox
                                      checked={selectedChapterIds.has(
                                        chapter.id
                                      )}
                                      onCheckedChange={(checked) =>
                                        toggleChapterSelection(
                                          chapter.id,
                                          checked === true
                                        )
                                      }
                                      aria-label='選取章節'
                                    />
                                  </TableCell>
                                  <TableCell className='text-muted-foreground'>
                                    第 {chapter.chapter_num} 章
                                  </TableCell>
                                  <TableCell className='font-medium'>
                                    <span
                                      className={
                                        chapter.is_hidden
                                          ? 'text-muted-foreground line-through'
                                          : undefined
                                      }
                                    >
                                      {chapter.chapter_title}
                                    </span>
                                    {chapter.is_hidden && (
                                      <Badge variant='outline' className='ml-2'>
                                        已隱藏
                                      </Badge>
                                    )}
                                  </TableCell>
                                  <TableCell className='text-muted-foreground'>
                                    {chapter.word_count.toLocaleString()} 字
                                  </TableCell>
                                  <TableCell className='text-center text-xs'>
                                    <span
                                      className={
                                        chapter.adult_ratio > 0
                                          ? 'font-medium text-destructive'
                                          : 'text-muted-foreground'
                                      }
                                    >
                                      {chapter.adult_ratio}%
                                    </span>
                                  </TableCell>
                                  <TableCell className='text-muted-foreground'>{chapter.created_at}</TableCell>
                                  <TableCell>
                                    <div className='flex justify-end gap-1'>
                                      <Link
                                        to='/chapters/$bookId/$chapterNum/edit'
                                        params={{
                                          bookId: String(bookId),
                                          chapterNum: String(chapter.chapter_num),
                                        }}
                                      >
                                        <Button variant='ghost' size='icon'>
                                          <Pencil className='h-4 w-4' />
                                        </Button>
                                      </Link>
                                      <Button
                                        variant='ghost'
                                        size='icon'
                                        onClick={() => handleToggleHidden(chapter)}
                                        title={chapter.is_hidden ? '顯示' : '隱藏'}
                                        disabled={hideMutation.isPending}
                                      >
                                        {chapter.is_hidden ? (
                                          <Eye className='h-4 w-4' />
                                        ) : (
                                          <EyeOff className='h-4 w-4' />
                                        )}
                                      </Button>
                                      <Button
                                        variant='ghost'
                                        size='icon'
                                        onClick={() => handleDelete(chapter)}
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
                      )}
                    </div>
                  )
                })}
              </div>
            )}
          </CardContent>
        </Card>
      </Main>

      {/* 批量導入對話框 */}
      <Dialog open={importOpen} onOpenChange={setImportOpen}>
        <DialogContent className='max-w-md'>
          <DialogHeader>
            <DialogTitle>批量導入章節</DialogTitle>
          </DialogHeader>
          <div className='space-y-4'>
            <div className='space-y-2'>
              <label className='text-sm font-medium'>卷名（選填）</label>
              <Input
                placeholder='例如：第一卷（留空表示未分卷）'
                list='volume-suggestions'
                value={importVolume}
                onChange={(e) => setImportVolume(e.target.value)}
              />
              <datalist id='volume-suggestions'>
                <option value='第一卷' />
                <option value='第二卷' />
                <option value='第三卷' />
                <option value='第四卷' />
                <option value='第五卷' />
              </datalist>
            </div>
            <div className='space-y-2'>
              <label className='text-sm font-medium'>章節檔案（.md / .txt）</label>
              <input
                type='file'
                multiple
                accept='.md,.txt'
                onChange={handleImportFileSelect}
              />
              {importFiles.length > 0 && (
                <div className='mt-2 space-y-1 text-xs text-muted-foreground max-h-40 overflow-y-auto border border-input rounded p-2'>
                  {importFiles.map((f) => (
                    <div key={f.name} className='truncate'>
                      📄 {f.name}
                    </div>
                  ))}
                </div>
              )}
              {importFiles.length > 200 && (
                <p className='text-xs text-destructive mt-1'>
                  最多只能上傳 200 個檔案，目前已選 {importFiles.length} 個，請先移除多餘檔案。
                </p>
              )}
            </div>
            <p className='text-xs text-muted-foreground'>
              每個檔案第一行請以 ## 標題 開頭，其餘為章節內容。章節號將自動遞增。
            </p>
            <div className='flex justify-end gap-2 pt-4'>
              <Button variant='outline' onClick={() => setImportOpen(false)}>
                取消
              </Button>
              <Button
                type='button'
                onClick={() => {
                  if (importFiles.length === 0) return
                  setImporting(true)
                  importBatchMutation.mutate()
                }}
                disabled={importing || importFiles.length === 0}
              >
                {importing ? '匯入中...' : '開始匯入'}
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      {/* 整卷重新命名 */}
      <Dialog
        open={renameVolumeTarget !== null}
        onOpenChange={(open) => {
          if (!open) {
            setRenameVolumeTarget(null)
            setRenameVolumeInput('')
          }
        }}
      >
        <DialogContent className='max-w-md'>
          <DialogHeader>
            <DialogTitle>重新命名卷</DialogTitle>
          </DialogHeader>
          <div className='space-y-4'>
            <div className='space-y-2'>
              <label className='text-sm font-medium'>目前卷名</label>
              <Input value={renameVolumeTarget ?? ''} disabled />
            </div>
            <div className='space-y-2'>
              <label className='text-sm font-medium'>新卷名</label>
              <Input
                value={renameVolumeInput}
                onChange={(e) => setRenameVolumeInput(e.target.value)}
                placeholder='例如：第二卷'
              />
            </div>
            <div className='flex justify-end gap-2 pt-2'>
              <Button
                variant='outline'
                onClick={() => {
                  setRenameVolumeTarget(null)
                  setRenameVolumeInput('')
                }}
              >
                取消
              </Button>
              <Button
                onClick={() => {
                  if (!renameVolumeTarget) return
                  const newName = renameVolumeInput.trim()
                  if (!newName) {
                    toast.error('請輸入新卷名')
                    return
                  }
                  if (newName === renameVolumeTarget) {
                    toast.error('新卷名與目前相同')
                    return
                  }
                  renameVolumeMutation.mutate({
                    oldName: renameVolumeTarget,
                    newName,
                  })
                }}
                disabled={renameVolumeMutation.isPending}
              >
                儲存
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={batchDeleteOpen}
        onOpenChange={setBatchDeleteOpen}
        title='確認批量刪除章節'
        desc={`確定要刪除已選取的 ${selectedChapterIds.size} 章嗎？此操作無法復原。`}
        confirmText='刪除'
        destructive
        isLoading={batchMutation.isPending}
        handleConfirm={() =>
          batchMutation.mutate({
            action: 'delete',
            ids: [...selectedChapterIds],
          })
        }
      />

      <Dialog
        open={moveVolumeOpen}
        onOpenChange={setMoveVolumeOpen}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>遷移章節卷</DialogTitle>
          </DialogHeader>
          <div className='space-y-4'>
            <div className='space-y-2'>
              <label className='text-sm font-medium'>新卷名</label>
              <Input
                value={moveVolumeVolume}
                onChange={(e) => setMoveVolumeVolume(e.target.value)}
                placeholder='例如：第二卷（留空表示未分卷）'
              />
            </div>
            <p className='text-xs text-muted-foreground'>
              將已選 {selectedChapterIds.size} 章遷移至指定卷名。留空表示未分卷。
            </p>
            <div className='flex justify-end gap-2 pt-2'>
              <Button
                variant='outline'
                onClick={() => setMoveVolumeOpen(false)}
              >
                取消
              </Button>
              <Button
                onClick={() => {
                  moveVolumeMutation.mutate({
                    ids: [...selectedChapterIds],
                    volume_name: moveVolumeVolume.trim(),
                  })
                }}
                disabled={moveVolumeMutation.isPending || !moveVolumeVolume.trim()}
              >
                確認遷移
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={!!confirmDelete}
        onOpenChange={(open) => !open && setConfirmDelete(null)}
        title='確認刪除章節'
        desc={`確定要刪除《${confirmDelete?.chapter_title ?? ''}》嗎？此操作無法復原。`}
        confirmText='刪除'
        destructive
        isLoading={deleteMutation.isPending}
        handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.chapter_num)}
      />
    </>
  )
}
