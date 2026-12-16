import {
  BookOpen,
  Book,
  Tag,
  Image,
  Crown,
  LayoutDashboard,
  Users,
  User,
  Database,
  Cpu,
  HardDrive,
  FileText,
  Activity,
  Timer,
  MessageSquare,
  Star,
  AlertTriangle,
  Settings,
} from 'lucide-react'
import { type SidebarData } from '../types'

export const sidebarData: SidebarData = {
  user: {
    name: '管理員',
    email: '',
    avatar: '/avatar/avatar_1.avif',
  },
  teams: [
    {
      name: '小說管理系統',
      logo: BookOpen,
      plan: 'Novel Admin',
    },
  ],
  navGroups: [
    {
      title: 'General',
      items: [
        {
          title: '儀表板',
          url: '/',
          icon: LayoutDashboard,
        },
        {
          title: '書籍管理',
          url: '/books',
          icon: Book,
        },
        {
          title: '標籤管理',
          url: '/tags',
          icon: Tag,
        },
        {
          title: '封面管理',
          url: '/covers',
          icon: Image,
        },
        {
          title: '輪播圖管理',
          url: '/banners',
          icon: Image,
        },
        {
          title: '精選榜單',
          url: '/curated',
          icon: Crown,
        },
        {
          title: '站點設置',
          url: '/settings',
          icon: Settings,
        },
        {
          title: '管理員管理',
          url: '/users',
          icon: Users,
        },
        {
          title: '會員管理',
          url: '/members',
          icon: User,
        },
        {
          title: '信息管理',
          url: '/messages',
          icon: MessageSquare,
        },
        {
          title: '推薦投稿',
          url: '/recommendations',
          icon: Star,
        },
        {
          title: '錯誤回報',
          url: '/error-reports',
          icon: AlertTriangle,
        },
        {
          title: '爬蟲管理',
          icon: Activity,
          items: [
            {
              title: '爬蟲任務',
              url: '/crawl-tasks',
            },
            {
              title: '書籍爬取配置',
              url: '/crawl-books',
            },
            {
              title: '來源網站管理',
              url: '/crawl-sources',
            },
            {
              title: '爬取日誌',
              url: '/crawl-logs',
            },
          ],
        },
        {
          title: 'Redb KV 管理',
          url: '/kv-management',
          icon: Database,
        },
        {
          title: 'Moka 快取管理',
          url: '/cache-management',
          icon: Cpu,
        },
        {
          title: '文本儲存管理',
          url: '/storage-management',
          icon: HardDrive,
        },
        {
          title: '提交排程管理',
          url: '/scheduler',
          icon: Timer,
        },
        {
          title: '系統日誌',
          url: '/system-logs',
          icon: FileText,
        },
      ],
    },
  ],
}
