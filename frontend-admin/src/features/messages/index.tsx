import { useMemo, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Megaphone, Plus, Send, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { ConfigDrawer } from '@/components/config-drawer'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { Textarea } from '@/components/ui/textarea'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

interface AdminMessage {
  id: number
  isBroadcast: boolean
  userId: number | null
  username: string | null
  type: string
  title: string
  content: string
  isRead: boolean
  createdAt: string
}

interface Member {
  id: number
  username: string
  nickname: string | null
  email: string | null
}

interface MessagePage {
  items: AdminMessage[]
  pagination: { page: number; pageSize: number; total: number; totalPages: number }
}

const PAGE_SIZE = 20

const TYPE_OPTIONS = [
  { value: 'system', label: '系統訊息' },
  { value: 'notice', label: '公告提醒' },
  { value: 'reply', label: '回覆通知' },
] as const

function typeLabel(type: string) {
  return TYPE_OPTIONS.find((item) => item.value === type)?.label ?? type
}

async function fetchMessages(page: number): Promise<MessagePage> {
  const res = await api.get('/messages', {
    params: { page, pageSize: PAGE_SIZE },
  })
  return res.data
}

async function fetchMembers(): Promise<Member[]> {
  const res = await api.get('/users', { params: { limit: 100, offset: 0 } })
  return res.data
}

export function Messages() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [broadcast, setBroadcast] = useState(true)
  const [msgType, setMsgType] = useState('system')
  const [title, setTitle] = useState('')
  const [content, setContent] = useState('')
  const [selectedUserIds, setSelectedUserIds] = useState<number[]>([])
  const [memberFilter, setMemberFilter] = useState('')
  const [confirmDelete, setConfirmDelete] = useState<AdminMessage | null>(null)

  const { data, isLoading, error } = useQuery({
    queryKey: ['admin-messages', page],
    queryFn: () => fetchMessages(page),
  })

  const { data: members = [] } = useQuery({
    queryKey: ['admin-message-members'],
    queryFn: fetchMembers,
    enabled: dialogOpen && !broadcast,
  })

  const filteredMembers = useMemo(() => {
    const keyword = memberFilter.trim().toLowerCase()
    if (!keyword) return members
    return members.filter((member) =>
      `${member.username} ${member.nickname ?? ''} ${member.email ?? ''}`
        .toLowerCase()
        .includes(keyword)
    )
  }, [members, memberFilter])

  const createMutation = useMutation({
    mutationFn: () =>
      api.post('/messages', {
        broadcast,
        userIds: broadcast ? [] : selectedUserIds,
        type: msgType,
        title: title.trim(),
        content: content.trim(),
      }),
    onSuccess: (res) => {
      toast.success(
        res.data?.broadcast
          ? '群發訊息已送出'
          : `已發送給 ${res.data?.created ?? selectedUserIds.length} 位會員`
      )
      setDialogOpen(false)
      setTitle('')
      setContent('')
      setSelectedUserIds([])
      setBroadcast(true)
      setMsgType('system')
      queryClient.invalidateQueries({ queryKey: ['admin-messages'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '發送訊息失敗')),
  })

  const deleteMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/messages/${id}`),
    onSuccess: () => {
      toast.success('訊息已刪除')
      setConfirmDelete(null)
      queryClient.invalidateQueries({ queryKey: ['admin-messages'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '刪除訊息失敗')),
  })

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (!title.trim()) {
      toast.error('請輸入訊息標題')
      return
    }
    if (!content.trim()) {
      toast.error('請輸入訊息內容')
      return
    }
    if (!broadcast && selectedUserIds.length === 0) {
      toast.error('請至少選擇一位會員')
      return
    }
    createMutation.mutate()
  }

  function toggleMember(id: number) {
    setSelectedUserIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    )
  }

  const messages = data?.items ?? []
  const pagination = data?.pagination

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
          <div>
            <h1 className='flex items-center gap-2 text-2xl font-bold tracking-tight'>
              <Megaphone className='h-6 w-6' /> 信息管理
            </h1>
            <p className='mt-1 text-sm text-muted-foreground'>
              群發系統訊息僅能由管理員刪除；會員在前台刪除只會從自己的信箱移除。
            </p>
          </div>
          <Button onClick={() => setDialogOpen(true)}>
            <Plus className='mr-2 h-4 w-4' /> 新增訊息
          </Button>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入訊息失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardDescription>
              共 {pagination?.total ?? 0} 則（第 {pagination?.page ?? page}／
              {Math.max(1, pagination?.totalPages ?? 1)} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3, 4, 5].map((i) => (
                  <Skeleton key={i} className='h-12 w-full' />
                ))}
              </div>
            ) : messages.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>暫無訊息</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID</TableHead>
                    <TableHead>類型</TableHead>
                    <TableHead>對象</TableHead>
                    <TableHead>標題</TableHead>
                    <TableHead>內容</TableHead>
                    <TableHead className='text-center'>已讀</TableHead>
                    <TableHead>時間</TableHead>
                    <TableHead className='text-right'>操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {messages.map((message) => (
                    <TableRow key={message.id}>
                      <TableCell className='text-muted-foreground'>{message.id}</TableCell>
                      <TableCell>
                        <Badge variant={message.type === 'notice' ? 'default' : 'secondary'}>
                          {typeLabel(message.type)}
                        </Badge>
                      </TableCell>
                      <TableCell>
                        {message.isBroadcast ? (
                          <Badge variant='outline'>全體會員</Badge>
                        ) : (
                          <span>
                            {message.username ?? `#${message.userId}`}
                            <span className='ml-1 text-xs text-muted-foreground'>
                              (#{message.userId})
                            </span>
                          </span>
                        )}
                      </TableCell>
                      <TableCell className='max-w-[180px] truncate font-medium'>
                        {message.title}
                      </TableCell>
                      <TableCell className='max-w-[260px] truncate text-muted-foreground'>
                        {message.content}
                      </TableCell>
                      <TableCell className='text-center text-xs'>
                        {message.isBroadcast ? (
                          <span className='text-muted-foreground'>—</span>
                        ) : message.isRead ? (
                          <span className='text-emerald-600'>已讀</span>
                        ) : (
                          <span className='text-muted-foreground'>未讀</span>
                        )}
                      </TableCell>
                      <TableCell className='whitespace-nowrap text-muted-foreground'>
                        {new Date(message.createdAt).toLocaleString('zh-TW')}
                      </TableCell>
                      <TableCell>
                        <div className='flex justify-end'>
                          <Button
                            variant='ghost'
                            size='icon'
                            className='text-destructive'
                            title='刪除訊息'
                            onClick={() => setConfirmDelete(message)}
                          >
                            <Trash2 className='h-4 w-4' />
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}

            <div className='mt-4 flex items-center justify-between'>
              <p className='text-sm text-muted-foreground'>第 {page} 頁</p>
              <div className='flex gap-2'>
                <Button
                  variant='outline'
                  size='sm'
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  disabled={page <= 1 || isLoading}
                >
                  上一頁
                </Button>
                <Button
                  variant='outline'
                  size='sm'
                  onClick={() => setPage((p) => p + 1)}
                  disabled={
                    isLoading || page >= Math.max(1, pagination?.totalPages ?? 1)
                  }
                >
                  下一頁
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>

        <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
          <DialogContent className='max-w-2xl'>
            <DialogHeader>
              <DialogTitle>新增訊息</DialogTitle>
            </DialogHeader>
            <form className='space-y-4' onSubmit={handleSubmit}>
              <div className='flex items-center justify-between rounded-lg border p-3'>
                <div>
                  <Label>群發系統訊息</Label>
                  <p className='mt-1 text-xs text-muted-foreground'>
                    開啟後會發送給所有會員；關閉則可指定會員。
                  </p>
                </div>
                <Switch checked={broadcast} onCheckedChange={setBroadcast} />
              </div>

              <div className='grid grid-cols-2 gap-4'>
                <div className='space-y-2'>
                  <Label>訊息類型</Label>
                  <Select value={msgType} onValueChange={setMsgType}>
                    <SelectTrigger>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {TYPE_OPTIONS.map((option) => (
                        <SelectItem key={option.value} value={option.value}>
                          {option.label}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <div className='space-y-2'>
                  <Label>訊息標題</Label>
                  <Input
                    value={title}
                    onChange={(e) => setTitle(e.target.value)}
                    placeholder='輸入訊息標題'
                  />
                </div>
              </div>

              <div className='space-y-2'>
                <Label>訊息內容</Label>
                <Textarea
                  value={content}
                  onChange={(e) => setContent(e.target.value)}
                  placeholder='輸入訊息內容...'
                  rows={4}
                />
              </div>

              {!broadcast && (
                <div className='space-y-2'>
                  <div className='flex items-center justify-between'>
                    <Label>指定會員（已選 {selectedUserIds.length} 位）</Label>
                    <Input
                      value={memberFilter}
                      onChange={(e) => setMemberFilter(e.target.value)}
                      placeholder='搜尋會員...'
                      className='h-8 w-48'
                    />
                  </div>
                  <ScrollArea className='h-56 rounded-md border p-2'>
                    {filteredMembers.length === 0 ? (
                      <p className='py-8 text-center text-sm text-muted-foreground'>
                        沒有符合的會員
                      </p>
                    ) : (
                      <div className='grid grid-cols-2 gap-2'>
                        {filteredMembers.map((member) => (
                          <label
                            key={member.id}
                            className='flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-accent'
                          >
                            <Checkbox
                              checked={selectedUserIds.includes(member.id)}
                              onCheckedChange={() => toggleMember(member.id)}
                            />
                            <span className='truncate'>
                              {member.nickname || member.username}
                              <span className='ml-1 text-xs text-muted-foreground'>
                                (#{member.id})
                              </span>
                            </span>
                          </label>
                        ))}
                      </div>
                    )}
                  </ScrollArea>
                </div>
              )}

              <div className='flex justify-end gap-2 pt-2'>
                <Button type='button' variant='outline' onClick={() => setDialogOpen(false)}>
                  取消
                </Button>
                <Button type='submit' disabled={createMutation.isPending}>
                  <Send className='mr-2 h-4 w-4' />
                  {createMutation.isPending ? '發送中...' : '發送訊息'}
                </Button>
              </div>
            </form>
          </DialogContent>
        </Dialog>

        <ConfirmDialog
          open={!!confirmDelete}
          onOpenChange={(open) => !open && setConfirmDelete(null)}
          title='確認刪除訊息'
          desc={
            confirmDelete?.isBroadcast
              ? '刪除後所有會員都將不再看到此群發訊息，確定要刪除嗎？'
              : '刪除後該會員將不再看到此訊息，確定要刪除嗎？'
          }
          confirmText='刪除'
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() => confirmDelete && deleteMutation.mutate(confirmDelete.id)}
        />
      </Main>
    </>
  )
}
