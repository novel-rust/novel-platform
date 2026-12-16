import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Eye, BookOpen, Key } from "lucide-react";
import { toast } from "sonner";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ConfirmDialog } from "@/components/confirm-dialog";
import { ConfigDrawer } from "@/components/config-drawer";
import { Header } from "@/components/layout/header";
import { Main } from "@/components/layout/main";
import { ProfileDropdown } from "@/components/profile-dropdown";
import { ThemeSwitch } from "@/components/theme-switch";
import api, { getErrorMessage } from "@/lib/api";

export interface Member {
  id: number;
  username: string;
  email: string | null;
  avatar_url: string | null;
  created_at: string;
  updated_at: string;
  status: string;
}

async function fetchMembers(page: number): Promise<Member[]> {
  const pageSize = 20;
  const offset = (page - 1) * pageSize;
  const res = await api.get("/users", { params: { limit: pageSize, offset } });
  return res.data;
}

export function Members() {
  const queryClient = useQueryClient();
  const [page, setPage] = useState(1);
  const [detailMember, setDetailMember] = useState<Member | null>(null);
  const [confirmTarget, setConfirmTarget] = useState<{
    member: Member;
    status: string;
  } | null>(null);
  const [confirmResetTarget, setConfirmResetTarget] = useState<Member | null>(
    null,
  );
  const [resetPasswordDialog, setResetPasswordDialog] = useState<{
    member: Member;
    newPassword: string;
  } | null>(null);
  const pageSize = 20;

  const {
    data: members = [],
    isLoading,
    error,
  } = useQuery({
    queryKey: ["members", page],
    queryFn: () => fetchMembers(page),
  });

  const toggleMutation = useMutation({
    mutationFn: ({ id, status }: { id: number; status: string }) =>
      api.put(`/users/${id}/status`, { status }),
    onSuccess: () => {
      toast.success("會員狀態已更新");
      setConfirmTarget(null);
      queryClient.invalidateQueries({ queryKey: ["members"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "切換狀態失敗")),
  });

  const resetPasswordMutation = useMutation({
    mutationFn: (id: number) => api.put(`/users/${id}/reset-password`),
    onSuccess: (res) => {
      if (confirmResetTarget) {
        setResetPasswordDialog({
          member: confirmResetTarget,
          newPassword: res.data.new_password,
        });
      }
      setConfirmResetTarget(null);
      queryClient.invalidateQueries({ queryKey: ["members"] });
    },
    onError: (err) => {
      setConfirmResetTarget(null);
      toast.error(getErrorMessage(err, "重置密碼失敗"));
    },
  });

  const handleViewDetail = (member: Member) => {
    setDetailMember(member);
  };

  const handleToggleStatus = (member: Member) => {
    const newStatus = member.status === "disabled" ? "active" : "disabled";
    setConfirmTarget({ member, status: newStatus });
  };

  const handleResetPassword = (member: Member) => {
    setConfirmResetTarget(member);
  };

  return (
    <>
      <Header>
        <div className="me-auto" />
        <ThemeSwitch />
        <ConfigDrawer />
        <ProfileDropdown />
      </Header>

      <Main>
        <div className="mb-2 flex items-center justify-between space-y-2">
          <h1 className="text-2xl font-bold tracking-tight">會員管理</h1>
        </div>

        {error && (
          <div className="mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive">
            {getErrorMessage(error, "載入會員失敗")}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardDescription>
              共 {members.length} 位會員（第 {page} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className="space-y-2">
                {[1, 2, 3, 4, 5].map((i) => (
                  <Skeleton key={i} className="h-12 w-full" />
                ))}
              </div>
            ) : members.length === 0 ? (
              <p className="py-12 text-center text-muted-foreground">
                暫無會員資料
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>ID</TableHead>
                    <TableHead>頭像</TableHead>
                    <TableHead>會員名</TableHead>
                    <TableHead>郵箱</TableHead>
                    <TableHead>狀態</TableHead>
                    <TableHead>建立時間</TableHead>
                    <TableHead>更新時間</TableHead>
                    <TableHead className="text-right">操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {members.map((member) => (
                    <TableRow key={member.id}>
                      <TableCell className="text-muted-foreground">
                        {member.id}
                      </TableCell>
                      <TableCell>
                        {member.avatar_url ? (
                          <img
                            src={member.avatar_url}
                            alt={member.username}
                            className="h-8 w-8 rounded-full object-cover border border-border"
                            onError={(e) => {
                              (e.target as HTMLImageElement).src =
                                '/avatar/avatar_1.avif';
                            }}
                          />
                        ) : null}
                      </TableCell>
                      <TableCell className="font-medium">
                        {member.username}
                      </TableCell>
                      <TableCell className="text-muted-foreground">
                        {member.email || "-"}
                      </TableCell>
                      <TableCell>
                        <Badge
                          variant={
                            member.status === "disabled"
                              ? "destructive"
                              : "default"
                          }
                        >
                          {member.status === "disabled" ? "已禁用" : "正常"}
                        </Badge>
                      </TableCell>
                      <TableCell className="text-muted-foreground">
                        {member.created_at}
                      </TableCell>
                      <TableCell className="text-muted-foreground">
                        {member.updated_at}
                      </TableCell>
                      <TableCell>
                        <div className="flex justify-end gap-2">
                          <Button
                            variant="ghost"
                            size="icon"
                            onClick={() => handleViewDetail(member)}
                          >
                            <Eye className="h-4 w-4" />
                          </Button>
                          <Link
                            to="/members/$id/bookshelf"
                            params={{ id: String(member.id) }}
                          >
                            <Button
                              variant="ghost"
                              size="icon"
                              title="查看書架收藏"
                            >
                              <BookOpen className="h-4 w-4" />
                            </Button>
                          </Link>
                          <Button
                            variant="outline"
                            size="sm"
                            onClick={() => handleToggleStatus(member)}
                            disabled={toggleMutation.isPending}
                          >
                            {member.status === "disabled" ? "啟用" : "禁用"}
                          </Button>
                          <Button
                            variant="destructive"
                            size="sm"
                            onClick={() => handleResetPassword(member)}
                            disabled={resetPasswordMutation.isPending}
                          >
                            <Key className="h-3 w-3 mr-1" />
                            重置密碼
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}

            <div className="mt-4 flex items-center justify-between">
              <p className="text-sm text-muted-foreground">第 {page} 頁</p>
              <div className="flex gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  disabled={page <= 1 || isLoading}
                >
                  上一頁
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => setPage((p) => p + 1)}
                  disabled={members.length < pageSize || isLoading}
                >
                  下一頁
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>

        <Dialog
          open={!!detailMember}
          onOpenChange={(open) => !open && setDetailMember(null)}
        >
          <DialogContent>
            <DialogHeader>
              <DialogTitle>會員詳情</DialogTitle>
              <DialogDescription>會員基本資訊（不含密碼）</DialogDescription>
            </DialogHeader>
            {detailMember && (
              <dl className="grid grid-cols-1 gap-4 text-sm md:grid-cols-2">
                <div>
                  <dt className="text-muted-foreground">ID</dt>
                  <dd className="font-medium">{detailMember.id}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">會員名</dt>
                  <dd className="font-medium">{detailMember.username}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">郵箱</dt>
                  <dd className="font-medium">{detailMember.email || "-"}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">狀態</dt>
                  <dd className="font-medium">
                    {detailMember.status === "disabled" ? "已禁用" : "正常"}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">建立時間</dt>
                  <dd className="font-medium">{detailMember.created_at}</dd>
                </div>
                <div>
                  <dt className="text-muted-foreground">更新時間</dt>
                  <dd className="font-medium">{detailMember.updated_at}</dd>
                </div>
              </dl>
            )}
          </DialogContent>
        </Dialog>
        <ConfirmDialog
          open={!!confirmTarget}
          onOpenChange={(open) => !open && setConfirmTarget(null)}
          title="確認操作"
          desc={
            "確定要" +
            (confirmTarget?.status === "disabled" ? "禁用" : "啟用") +
            "會員「" +
            (confirmTarget?.member.username ?? "") +
            "」嗎？"
          }
          confirmText={confirmTarget?.status === "disabled" ? "禁用" : "啟用"}
          destructive={confirmTarget?.status === "disabled"}
          isLoading={toggleMutation.isPending}
          handleConfirm={() =>
            confirmTarget &&
            toggleMutation.mutate({
              id: confirmTarget.member.id,
              status: confirmTarget.status,
            })
          }
        />
        <ConfirmDialog
          open={!!confirmResetTarget}
          onOpenChange={(open) => !open && setConfirmResetTarget(null)}
          title="確認重置密碼"
          desc={
            "確定要重置會員「" +
            (confirmResetTarget?.username ?? "") +
            "」的密碼嗎？重置後將生成新的隨機密碼。"
          }
          confirmText="重置密碼"
          destructive
          isLoading={resetPasswordMutation.isPending}
          handleConfirm={() =>
            confirmResetTarget &&
            resetPasswordMutation.mutate(confirmResetTarget.id)
          }
        />
        {resetPasswordDialog && (
          <Dialog
            open={true}
            onOpenChange={(open) => !open && setResetPasswordDialog(null)}
          >
            <DialogContent>
              <DialogHeader>
                <DialogTitle>密碼已重置</DialogTitle>
                <DialogDescription>
                  新密碼如下，請立即複製並妥善保管，關閉後將無法再次查看。
                </DialogDescription>
              </DialogHeader>
              <div className="space-y-4">
                <div>
                  <dt className="text-sm text-muted-foreground">會員名</dt>
                  <dd className="font-medium">
                    {resetPasswordDialog.member.username}
                  </dd>
                </div>
                <div>
                  <dt className="text-sm text-muted-foreground">新密碼</dt>
                  <div className="flex items-center gap-2">
                    <input
                      type="text"
                      value={resetPasswordDialog.newPassword}
                      readOnly
                      className="w-full flex-1 px-3 py-2 bg-muted border border-input rounded-md text-sm font-mono select-all"
                      onSelect={(e) => {
                        (e.target as HTMLInputElement).select();
                      }}
                    />
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        navigator.clipboard.writeText(
                          resetPasswordDialog.newPassword,
                        );
                        toast.success("已複製到剪貼簿");
                      }}
                    >
                      複製
                    </Button>
                  </div>
                </div>
              </div>
              <div className="flex justify-end">
                <Button
                  variant="outline"
                  onClick={() => setResetPasswordDialog(null)}
                >
                  確定
                </Button>
              </div>
            </DialogContent>
          </Dialog>
        )}
      </Main>
    </>
  );
}
