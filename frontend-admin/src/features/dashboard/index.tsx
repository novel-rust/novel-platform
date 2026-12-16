import { useQuery } from '@tanstack/react-query'
import {
  Book,
  FileText,
  Users,
  HardDrive,
  Database,
  Activity,
} from 'lucide-react'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { ConfigDrawer } from '@/components/config-drawer'
import { Header } from '@/components/layout/header'
import { Main } from '@/components/layout/main'
import { ProfileDropdown } from '@/components/profile-dropdown'
import { ThemeSwitch } from '@/components/theme-switch'
import api, { getErrorMessage } from '@/lib/api'

interface Stats {
  books: number
  chapters: number
  users: number
  sqlite_size: number
  redb_size: number
  moka_memory: number
  zstd_size: number
  memory_rss: number
}

async function fetchStats(): Promise<Stats> {
  const res = await api.get('/stats')
  return res.data
}

/// 位元組格式化為易讀字串（KB / MB / GB）
function formatBytes(bytes: number): string {
  if (!bytes && bytes !== 0) return '-'
  if (bytes < 1024) return `${bytes} B`
  const kb = bytes / 1024
  if (kb < 1024) return `${kb.toFixed(1)} KB`
  const mb = kb / 1024
  if (mb < 1024) return `${mb.toFixed(1)} MB`
  const gb = mb / 1024
  return `${gb.toFixed(1)} GB`
}

export function Dashboard() {
  const { data, isLoading, error } = useQuery({
    queryKey: ['stats'],
    queryFn: fetchStats,
  })

  const cards = [
    {
      icon: Book,
      label: '書籍總數',
      value: data?.books ?? 0,
      color: 'text-blue-600',
      unit: '',
    },
    {
      icon: FileText,
      label: '章節總數',
      value: data?.chapters ?? 0,
      color: 'text-green-600',
      unit: '',
    },
    {
      icon: Users,
      label: '用戶總數',
      value: data?.users ?? 0,
      color: 'text-purple-600',
      unit: '',
    },
    {
      icon: HardDrive,
      label: 'SQLite 資料庫',
      value: data?.sqlite_size ?? 0,
      color: 'text-red-600',
      unit: 'B',
    },
    {
      icon: Database,
      label: 'Redb KV 資料庫',
      value: data?.redb_size ?? 0,
      color: 'text-orange-600',
      unit: 'B',
    },
    {
      icon: HardDrive,
      label: 'Moka 快取記憶體',
      value: data?.moka_memory ?? 0,
      color: 'text-indigo-600',
      unit: 'B',
    },
    {
      icon: Database,
      label: 'zstd 壓縮檔案',
      value: data?.zstd_size ?? 0,
      color: 'text-cyan-600',
      unit: 'B',
    },
    {
      icon: Activity,
      label: '系統記憶體佔用',
      value: data?.memory_rss ?? 0,
      color: 'text-pink-600',
      unit: 'B',
    },
  ]

  return (
    <>
      {/* ===== Top Heading ===== */}
      <Header>
        <div className='me-auto' />
        <ThemeSwitch />
        <ConfigDrawer />
        <ProfileDropdown />
      </Header>

      {/* ===== Main ===== */}
      <Main>
        <div className='mb-2 flex items-center justify-between space-y-2'>
          <h1 className='text-2xl font-bold tracking-tight'>儀表板</h1>
        </div>

        {error && (
          <div className='mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive'>
            {getErrorMessage(error, '載入統計資料失敗')}
          </div>
        )}

        {isLoading ? (
          <div className='grid gap-4 sm:grid-cols-2 lg:grid-cols-4'>
            {[1, 2, 3, 4, 5, 6, 7, 8].map((i) => (
              <Card key={i}>
                <CardHeader className='flex flex-row items-center justify-between space-y-0 pb-2'>
                  <Skeleton className='h-4 w-20' />
                </CardHeader>
                <CardContent>
                  <Skeleton className='h-8 w-16' />
                </CardContent>
              </Card>
            ))}
          </div>
        ) : (
          <div className='grid gap-4 sm:grid-cols-2 lg:grid-cols-4'>
            {cards.map((card) => {
              const Icon = card.icon
              return (
                <Card key={card.label}>
                  <CardHeader className='flex flex-row items-center justify-between space-y-0 pb-2'>
                    <CardTitle className='text-sm font-medium'>{card.label}</CardTitle>
                    <Icon className={`h-4 w-4 ${card.color}`} />
                  </CardHeader>
                  <CardContent>
                    <div className='text-2xl font-bold'>
                      {formatBytes(card.value)}
                    </div>
                    {card.unit === 'B' ? null : (
                      <CardDescription className='text-xs text-muted-foreground'>
                        {card.value}
                      </CardDescription>
                    )}
                  </CardContent>
                </Card>
              )
            })}
          </div>
        )}

        <Card className='mt-4'>
          <CardHeader>
            <CardTitle>系統資訊</CardTitle>
            <CardDescription>
              統一入口（8080）· SQLite (WAL) + Redb KV · Moka 快取
            </CardDescription>
          </CardHeader>
        </Card>
      </Main>
    </>
  )
}
