import { useState } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Eye, UserPlus } from 'lucide-react'
import { toast } from 'sonner'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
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
import { ConfigDrawer } from '@/components/config-drawer'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'
import { CreateAdminDialog } from './components/create-admin-dialog'

export interface User {
  id: number
  username: string
  email: string | null
  avatar_url: string | null
  created_at: string
  updated_at: string
  status: string
}

async function fetchUsers(page: number): Promise<User[]> {
  const pageSize = 20
  const offset = (page - 1) * pageSize
  const res = await api.get('/admin/users', { params: { limit: pageSize, offset } })
  return res.data
}

export function Users() {
  const queryClient = useQueryClient()
  const [page, setPage] = useState(1)
  const [detailUser, setDetailUser] = useState<User | null>(null)
  const [confirmTarget, setConfirmTarget] = useState<{ user: User; status: string } | null>(null)
  const [createOpen, setCreateOpen] = useState(false)
  const pageSize = 20

  const { data: users = [], isLoading, error } = useQuery({
    queryKey: ['users', page],
    queryFn: () => fetchUsers(page),
  })

  const toggleMutation = useMutation({
    mutationFn: ({ id, status }: { id: number; status: string }) =>
      api.put(`/admin/users/${id}/status`, { status }),
    onSuccess: () => {
      toast.success('後台管理員狀態已更新')
      setConfirmTarget(null)
      queryClient.invalidateQueries({ queryKey: ['users'] })
    },
    onError: (err) => toast.error(getErrorMessage(err, '切換狀態失敗')),
  })

  const handleToggleStatus = (user: User) => {
    const newStatus = user.status === 'disabled' ? 'active' : 'disabled'
    setConfirmTarget({ user, status: newStatus })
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
          <h1 className='text-2xl font-bold tracking-tight'>後台管理員管理</h1>
          <Button onClick={() => setCreateOpen(true)}>
            <UserPlus className='mr-2 h-4 w-4' />
            新增管理員
          </Button>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入用戶失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardDescription>共 {users.length} 位後台管理員（第 {page} 頁）</CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className='space-y-2'>
                {[1, 2, 3, 4, 5].map((i) => (
                  <Skeleton key={i} className='h-12 w-full' />
                ))}
              </div>
            ) : users.length === 0 ? (
              <p className='py-12 text-center text-muted-foreground'>暫無後台管理員資料</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID</TableHead>
                    <TableHead>頭像</TableHead>
                    <TableHead>後台管理員名</TableHead>
                    <TableHead>郵箱</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead>建立時間</TableHead>
                    <TableHead>更新時間</TableHead>
                    <TableHead className='text-right'>操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {users.map((user) => (
                    <TableRow key={user.id}>
                      <TableCell className='text-muted-foreground'>{user.id}</TableCell>
                      <TableCell>
                        {user.avatar_url ? (
                          <img
                            src={user.avatar_url}
                            alt={user.username}
                            className='h-8 w-8 rounded-full object-cover border border-border'
                            onError={(e) => {
                              (e.target as HTMLImageElement).src =
                                '/avatar/avatar_1.avif';
                            }}
                          />
                        ) : null}
                      </TableCell>
                      <TableCell className='font-medium'>{user.username}</TableCell>
                      <TableCell className='text-muted-foreground'>{user.email || '-'}</TableCell>
                      <TableCell>
                        <Badge variant={user.status === 'disabled' ? 'destructive' : 'default'}>
                          {user.status === 'disabled' ? '已禁用' : '正常'}
                        </Badge>
                      </TableCell>
                      <TableCell className='text-muted-foreground'>{user.created_at}</TableCell>
                      <TableCell className='text-muted-foreground'>{user.updated_at}</TableCell>
                      <TableCell>
                        <div className='flex justify-end gap-2'>
                          <Button variant='ghost' size='icon' onClick={() => setDetailUser(user)}>
                            <Eye className='h-4 w-4' />
                          </Button>
                          <Button
                            variant='outline'
                            size='sm'
                            onClick={() => handleToggleStatus(user)}
                            disabled={toggleMutation.isPending}
                          >
                            {user.status === 'disabled' ? '啟用' : '禁用'}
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
                  disabled={users.length < pageSize || isLoading}
                >
                  下一頁
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>

        <Dialog open={!!detailUser} onOpenChange={(open) => !open && setDetailUser(null)}>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>後台管理員詳情</DialogTitle>
              <DialogDescription>後台管理員基本資訊（不含密碼）</DialogDescription>
            </DialogHeader>
            {detailUser && (
              <dl className='grid grid-cols-1 gap-4 text-sm md:grid-cols-2'>
                <div>
                  <dt className='text-muted-foreground'>ID</dt>
                  <dd className='font-medium'>{detailUser.id}</dd>
                </div>
                <div>
                  <dt className='text-muted-foreground'>後台管理員名</dt>
                  <dd className='font-medium'>{detailUser.username}</dd>
                </div>
                <div>
                  <dt className='text-muted-foreground'>郵箱</dt>
                  <dd className='font-medium'>{detailUser.email || '-'}</dd>
                </div>
                <div>
                  <dt className='text-muted-foreground'>狀態</dt>
                  <dd className='font-medium'>
                    {detailUser.status === 'disabled' ? '已禁用' : '正常'}
                  </dd>
                </div>
                <div>
                  <dt className='text-muted-foreground'>建立時間</dt>
                  <dd className='font-medium'>{detailUser.created_at}</dd>
                </div>
                <div>
                  <dt className='text-muted-foreground'>更新時間</dt>
                  <dd className='font-medium'>{detailUser.updated_at}</dd>
                </div>
              </dl>
            )}
          </DialogContent>
        </Dialog>
        <ConfirmDialog
          open={!!confirmTarget}
          onOpenChange={(open) => !open && setConfirmTarget(null)}
          title='確認操作'
          desc={"確定要" + (confirmTarget?.status === 'disabled' ? '禁用' : '啟用') + "後台管理員「" + (confirmTarget?.user.username ?? '') + "」嗎？"}
          confirmText={confirmTarget?.status === 'disabled' ? '禁用' : '啟用'}
          destructive={confirmTarget?.status === 'disabled'}
          isLoading={toggleMutation.isPending}
          handleConfirm={() =>
            confirmTarget &&
            toggleMutation.mutate({ id: confirmTarget.user.id, status: confirmTarget.status })
          }
        />
        <CreateAdminDialog open={createOpen} onOpenChange={setCreateOpen} />
      </Main>
    </>
  )
}

