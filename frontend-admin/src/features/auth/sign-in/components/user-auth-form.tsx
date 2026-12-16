import { useState } from 'react'
import { z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useNavigate } from '@tanstack/react-router'
import { Loader2, LogIn } from 'lucide-react'
import { toast } from 'sonner'
import { useAuthStore } from '@/stores/auth-store'
import api, { getErrorMessage } from '@/lib/api'
import { ADMIN_BASE_PATH } from '@/config/app'
import { cn } from '@/lib/utils'
import { Button } from '@/components/ui/button'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { PasswordInput } from '@/components/password-input'

const formSchema = z.object({
  username: z
    .string()
    .min(1, 'Please enter your username.')
    .min(3, 'Username must be at least 3 characters long.'),
  password: z
    .string()
    .min(1, 'Please enter your password.')
    .min(6, 'Password must be at least 6 characters long.'),
})

interface UserAuthFormProps extends React.HTMLAttributes<HTMLFormElement> {
  redirectTo?: string
}

/**
 * 將 `redirect` 參數正規化為 router 相對路徑。
 *
 * 舊版 401 處理器可能寫入完整 URL 或含 `/admin` basepath 的路徑，
 * 直接交給 navigate 會變成 `/admin/admin/...` 或把 URL 當成路徑；
 * 這裡一律只取站內 pathname，並移除重複的 basepath。
 */
function normalizeRedirectPath(raw: string | undefined): string {
  if (!raw) return '/'

  let path = raw
  try {
    if (/^[a-z][a-z\d+.-]*:/i.test(path)) {
      const url = new URL(path, window.location.origin)
      if (url.origin !== window.location.origin) return '/'
      path = url.pathname
    }
  } catch {
    return '/'
  }

  // 丟棄 query / hash：navigate 的 to 只接受 pathname
  path = path.split(/[?#]/)[0] || '/'

  if (ADMIN_BASE_PATH !== '/') {
    if (path === ADMIN_BASE_PATH || path === `${ADMIN_BASE_PATH}/`) {
      path = '/'
    } else if (path.startsWith(`${ADMIN_BASE_PATH}/`)) {
      path = path.slice(ADMIN_BASE_PATH.length)
    }
  }

  // 僅允許站內絕對路徑，阻擋 //evil.com 等 protocol-relative URL
  if (!path.startsWith('/') || path.startsWith('//')) return '/'
  return path
}

export function UserAuthForm({
  className,
  redirectTo,
  ...props
}: UserAuthFormProps) {
  const [isLoading, setIsLoading] = useState(false)
  const navigate = useNavigate()
  const { auth } = useAuthStore()

  const form = useForm<z.infer<typeof formSchema>>({
    resolver: zodResolver(formSchema),
    defaultValues: {
      username: '',
      password: '',
    },
  })

  async function onSubmit(data: z.infer<typeof formSchema>) {
    setIsLoading(true)
    try {
      const res = await api.post('/auth/login', {
        username: data.username,
        password: data.password,
      })
      const { token, user } = res.data
      auth.setUser({
        accountNo: String(user.id),
        email: user.email ?? '',
        role: ['admin'],
        exp: Date.now() + 7 * 24 * 60 * 60 * 1000,
      })
      auth.setAccessToken(token)
      toast.success(`Welcome back, ${user.username}!`)
      const targetPath = normalizeRedirectPath(redirectTo)
      navigate({ to: targetPath, replace: true })
    } catch (err) {
      toast.error(getErrorMessage(err, '登入失敗，請稍後重試'))
    } finally {
      setIsLoading(false)
    }
  }

  return (
    <Form {...form}>
      <form
        onSubmit={form.handleSubmit(onSubmit)}
        className={cn('grid gap-3', className)}
        {...props}
      >
        <FormField
          control={form.control}
          name='username'
          render={({ field }) => (
            <FormItem>
              <FormLabel>Username</FormLabel>
              <FormControl>
                <Input placeholder='username' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <FormField
          control={form.control}
          name='password'
          render={({ field }) => (
            <FormItem className='relative'>
              <FormLabel>Password</FormLabel>
              <FormControl>
                <PasswordInput placeholder='********' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <Button className='mt-2' disabled={isLoading}>
          {isLoading ? <Loader2 className='animate-spin' /> : <LogIn />}
          Sign in
        </Button>
      </form>
    </Form>
  )
}
