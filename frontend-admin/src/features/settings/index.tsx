import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'
import { ShieldCheck } from 'lucide-react'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import { ConfigDrawer } from '@/components/config-drawer'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

/** `settings` 表中的內容分級開關鍵 */
const CONTENT_RATING_ENABLED_KEY = 'content_rating_enabled'

type SiteSettings = Record<string, string>

async function fetchSiteSettings(): Promise<SiteSettings> {
  const res = await api.get<SiteSettings>('/settings')
  return res.data
}

function isEnabled(value: string | undefined): boolean {
  const normalized = value?.trim().toLowerCase()
  return normalized === '1' || normalized === 'true' || normalized === 'on'
}

export function SiteSettings() {
  const queryClient = useQueryClient()
  const [contentRatingEnabled, setContentRatingEnabled] = useState(false)
  const [dirty, setDirty] = useState(false)

  const { data, isLoading, error } = useQuery({
    queryKey: ['site-settings'],
    queryFn: fetchSiteSettings,
  })

  // 伺服器資料載入／更新後同步表單狀態
  useEffect(() => {
    if (!data) return
    setContentRatingEnabled(isEnabled(data[CONTENT_RATING_ENABLED_KEY]))
    setDirty(false)
  }, [data])

  const saveMutation = useMutation({
    mutationFn: () =>
      api.put<SiteSettings>('/settings', {
        [CONTENT_RATING_ENABLED_KEY]: contentRatingEnabled ? '1' : '0',
      }),
    onSuccess: (res) => {
      queryClient.setQueryData(['site-settings'], res.data)
      setDirty(false)
      toast.success('站點設置已儲存')
    },
    onError: (err) => toast.error(getErrorMessage(err, '儲存失敗，請稍後重試')),
  })

  return (
    <>
      <Header fixed>
        <div className='ms-auto flex items-center space-x-4'>
          <ThemeSwitch />
          <ConfigDrawer />
          <ProfileDropdown />
        </div>
      </Header>
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div>
          <h2 className='text-2xl font-bold tracking-tight'>站點設置</h2>
          <p className='text-muted-foreground'>
            管理讀者前台的站點層級功能與顯示設定。
          </p>
        </div>

        {error && (
          <div className='text-red-500 text-sm'>
            {getErrorMessage(error, '載入設置失敗')}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardTitle className='flex items-center gap-2'>
              <ShieldCheck className='h-5 w-5' />
              內容分級
            </CardTitle>
            <CardDescription>
              啟用後，讀者每次開啟瀏覽器首次進入前台時，都會看到成人內容提示，
              必須確認已滿 18 歲才能繼續瀏覽。
            </CardDescription>
          </CardHeader>
          <CardContent className='space-y-4'>
            {isLoading ? (
              <Skeleton className='h-16 w-full' />
            ) : (
              <>
                <div className='flex items-center justify-between gap-4 rounded-lg border p-4'>
                  <div className='space-y-1'>
                    <div className='font-medium'>啟用內容分級提示</div>
                    <p className='text-muted-foreground text-sm'>
                      關閉時前台不會顯示任何年齡確認視窗。
                    </p>
                  </div>
                  <Switch
                    checked={contentRatingEnabled}
                    onCheckedChange={(checked) => {
                      setContentRatingEnabled(checked)
                      setDirty(true)
                    }}
                    aria-label='啟用內容分級提示'
                  />
                </div>

                <div className='flex items-center gap-3'>
                  <Button
                    onClick={() => saveMutation.mutate()}
                    disabled={!dirty || saveMutation.isPending}
                  >
                    {saveMutation.isPending ? '儲存中…' : '儲存設置'}
                  </Button>
                  <Button
                    variant='outline'
                    onClick={() => {
                      setContentRatingEnabled(
                        isEnabled(data?.[CONTENT_RATING_ENABLED_KEY])
                      )
                      setDirty(false)
                    }}
                    disabled={!dirty || saveMutation.isPending}
                  >
                    還原
                  </Button>
                  {dirty && (
                    <span className='text-muted-foreground text-sm'>
                      有未儲存的變更
                    </span>
                  )}
                </div>

                <p className='text-muted-foreground text-xs'>
                  提示只在每個瀏覽器工作階段顯示一次（跨分頁共用）；關閉瀏覽器後再開啟會重新詢問。
                </p>
              </>
            )}
          </CardContent>
        </Card>
      </Main>
    </>
  )
}
