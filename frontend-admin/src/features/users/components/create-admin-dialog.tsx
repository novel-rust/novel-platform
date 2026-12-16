import { z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Loader2, UserPlus } from 'lucide-react'
import { toast } from 'sonner'
import api, { getErrorMessage } from '@/lib/api'
import { Button } from '@/components/ui/button'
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
import { Input } from '@/components/ui/input'
import { PasswordInput } from '@/components/password-input'

const formSchema = z
  .object({
    username: z.string().min(3, '帳號至少需要 3 個字元'),
    email: z.string().email('Email 格式不正確').or(z.literal('')).optional(),
    password: z.string().min(6, '密碼至少需要 6 個字元'),
    confirmPassword: z.string().min(1, '請再次輸入密碼'),
  })
  .refine((data) => data.password === data.confirmPassword, {
    message: '兩次輸入的密碼不一致',
    path: ['confirmPassword'],
  })

type CreateAdminValues = z.infer<typeof formSchema>

interface CreateAdminDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function CreateAdminDialog({ open, onOpenChange }: CreateAdminDialogProps) {
  const queryClient = useQueryClient()

  const form = useForm<CreateAdminValues>({
    resolver: zodResolver(formSchema),
    defaultValues: {
      username: '',
      email: '',
      password: '',
      confirmPassword: '',
    },
  })

  const createMutation = useMutation({
    mutationFn: (values: CreateAdminValues) =>
      api.post('/admin/users', {
        username: values.username.trim(),
        password: values.password,
        email: values.email?.trim() ? values.email.trim() : null,
      }),
    onSuccess: (res) => {
      toast.success(`已新增後台管理員：${res.data.username}`)
      queryClient.invalidateQueries({ queryKey: ['users'] })
      form.reset()
      onOpenChange(false)
    },
    onError: (err) => toast.error(getErrorMessage(err, '新增管理員失敗')),
  })

  function onSubmit(values: CreateAdminValues) {
    createMutation.mutate(values)
  }

  function handleOpenChange(next: boolean) {
    if (createMutation.isPending) return
    if (!next) form.reset()
    onOpenChange(next)
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className='sm:max-w-md'>
        <DialogHeader>
          <DialogTitle className='flex items-center gap-2'>
            <UserPlus className='h-5 w-5' />
            新增後台管理員
          </DialogTitle>
          <DialogDescription>
            建立可登入後台的新管理員帳號。帳號與密碼由你設定。
          </DialogDescription>
        </DialogHeader>

        <Form {...form}>
          <form
            onSubmit={form.handleSubmit(onSubmit)}
            className='grid gap-3'
          >
            <FormField
              control={form.control}
              name='username'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>帳號</FormLabel>
                  <FormControl>
                    <Input placeholder='username' autoComplete='off' {...field} />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='email'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Email（選填）</FormLabel>
                  <FormControl>
                    <Input
                      type='email'
                      placeholder='name@example.com'
                      autoComplete='off'
                      {...field}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='password'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>密碼</FormLabel>
                  <FormControl>
                    <PasswordInput
                      placeholder='********'
                      autoComplete='new-password'
                      {...field}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='confirmPassword'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>確認密碼</FormLabel>
                  <FormControl>
                    <PasswordInput
                      placeholder='********'
                      autoComplete='new-password'
                      {...field}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <Button
              type='submit'
              className='mt-2'
              disabled={createMutation.isPending}
            >
              {createMutation.isPending ? (
                <Loader2 className='animate-spin' />
              ) : (
                <UserPlus />
              )}
              新增管理員
            </Button>
          </form>
        </Form>
      </DialogContent>
    </Dialog>
  )
}
