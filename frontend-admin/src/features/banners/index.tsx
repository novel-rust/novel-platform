import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Trash2, Edit2 } from "lucide-react";
import { toast } from "sonner";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
import { ConfigDrawer } from "@/components/config-drawer";
import { ConfirmDialog } from "@/components/confirm-dialog";
import { Header } from "@/components/layout/header";
import { Main } from "@/components/layout/main";
import { ProfileDropdown } from "@/components/profile-dropdown";
import { ThemeSwitch } from "@/components/theme-switch";
import { Input } from "@/components/ui/input";
import api, { getErrorMessage } from "@/lib/api";

export interface Banner {
  id: number;
  image_url: string;
  title: string | null;
  link_url: string | null;
  sort_order: number;
  is_enabled: boolean;
}

async function fetchAdminBanners(): Promise<Banner[]> {
  const res = await api.get("/banners/admin");
  return res.data;
}

async function createBanner(formData: FormData): Promise<Banner> {
  const res = await api.post("/banners", formData, {
    headers: { "Content-Type": "multipart/form-data" },
  });
  return res.data;
}

async function updateBannerSort(
  id: number,
  sortOrder: number,
): Promise<Banner> {
  const res = await api.put(`/banners/${id}/sort`, { sort_order: sortOrder });
  return res.data;
}

async function updateBannerStatus(
  id: number,
  isEnabled: boolean,
): Promise<Banner> {
  const res = await api.put(`/banners/${id}/status`, { is_enabled: isEnabled });
  return res.data;
}

async function deleteBanner(id: number): Promise<void> {
  await api.delete(`/banners/${id}`);
}

async function updateBanner(
  id: number,
  data: { title?: string; link_url?: string; sort_order?: number },
): Promise<Banner> {
  const res = await api.put(`/banners/${id}`, data);
  return res.data;
}

export function Banners() {
  const queryClient = useQueryClient();
  const [isUploading, setIsUploading] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const [newLinkUrl, setNewLinkUrl] = useState("");
  const [newSortOrder, setNewSortOrder] = useState("0");
  const [uploadFile, setUploadFile] = useState<File | null>(null);
  const [editingBanner, setEditingBanner] = useState<Banner | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [editLinkUrl, setEditLinkUrl] = useState("");
  const [editSortOrder, setEditSortOrder] = useState("");
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
  const [deleteTargetId, setDeleteTargetId] = useState<number | null>(null);

  const {
    data: banners = [],
    isLoading,
    error,
  } = useQuery({
    queryKey: ["banners"],
    queryFn: fetchAdminBanners,
  });

  const createMutation = useMutation({
    mutationFn: createBanner,
    onSuccess: () => {
      toast.success("輪播圖已新增");
      setIsUploading(false);
      setNewTitle("");
      setNewLinkUrl("");
      setNewSortOrder("0");
      setUploadFile(null);
      queryClient.invalidateQueries({ queryKey: ["banners"] });
    },
    onError: (err) => {
      setIsUploading(false);
      toast.error(getErrorMessage(err, "新增失敗"));
    },
  });

  const sortMutation = useMutation({
    mutationFn: ({ id, sortOrder }: { id: number; sortOrder: number }) =>
      updateBannerSort(id, sortOrder),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["banners"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "排序更新失敗")),
  });

  const statusMutation = useMutation({
    mutationFn: ({ id, isEnabled }: { id: number; isEnabled: boolean }) =>
      updateBannerStatus(id, isEnabled),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ["banners"] });
      toast.success(
        data.is_enabled ? "輪播圖已啟用" : "輪播圖已禁用"
      );
    },
    onError: (err) => toast.error(getErrorMessage(err, "狀態更新失敗")),
  });

  const editMutation = useMutation({
    mutationFn: ({
      id,
      data,
    }: {
      id: number;
      data: { title?: string; link_url?: string; sort_order?: number };
    }) => updateBanner(id, data),
    onSuccess: () => {
      setEditingBanner(null);
      setEditTitle("");
      setEditLinkUrl("");
      setEditSortOrder("");
      queryClient.invalidateQueries({ queryKey: ["banners"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "編輯失敗")),
  });

  const deleteMutation = useMutation({
    mutationFn: deleteBanner,
    onSuccess: () => {
      toast.success("輪播圖已刪除");
      queryClient.invalidateQueries({ queryKey: ["banners"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "刪除失敗")),
  });

  const handleSortChange = (
    id: number,
    e: React.ChangeEvent<HTMLInputElement>,
  ) => {
    const val = parseInt(e.target.value, 10) || 0;
    sortMutation.mutate({ id, sortOrder: val });
  };

  const handleStatusToggle = (banner: Banner) => {
    statusMutation.mutate({ id: banner.id, isEnabled: !banner.is_enabled });
  };

  const handleDelete = (id: number) => {
    setDeleteTargetId(id);
    setDeleteConfirmOpen(true);
  };

  const handleUpload = (e: React.FormEvent) => {
    e.preventDefault();
    if (!uploadFile) return;
    setIsUploading(true);
    const formData = new FormData();
    formData.append("file", uploadFile);
    formData.append("title", newTitle);
    formData.append("link_url", newLinkUrl);
    formData.append("sort_order", newSortOrder);
    createMutation.mutate(formData);
  };

  const handleEditSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!editingBanner) return;
    const data: { title?: string; link_url?: string; sort_order?: number } = {};
    if (editTitle !== editingBanner.title) data.title = editTitle;
    if (editLinkUrl !== editingBanner.link_url) data.link_url = editLinkUrl;
    const newSortOrderNum = parseInt(editSortOrder, 10) || 0;
    if (newSortOrderNum !== editingBanner.sort_order)
      data.sort_order = newSortOrderNum;
    if (Object.keys(data).length > 0) {
      editMutation.mutate({ id: editingBanner.id, data });
    } else {
      setEditingBanner(null);
    }
  };

  const sortedBanners = [...banners].sort(
    (a, b) => a.sort_order - b.sort_order,
  );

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
          <h1 className="text-2xl font-bold tracking-tight">輪播圖管理</h1>
        </div>

        {error && (
          <div className="mb-4 rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive">
            {getErrorMessage(error, "載入輪播圖失敗")}
          </div>
        )}

        {/* 新增輪播圖表單 */}
        <Card>
          <CardHeader>
            <CardTitle>新增輪播圖</CardTitle>
          </CardHeader>
          <CardContent>
            <form
              onSubmit={handleUpload}
              className="grid grid-cols-1 md:grid-cols-3 gap-4 items-end"
            >
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  圖片檔案
                </label>
                <Input
                  type="file"
                  accept="image/jpeg,image/png,image/webp,image/gif,image/avif"
                  onChange={(e) => {
                    if (e.target.files?.[0]) setUploadFile(e.target.files[0]);
                  }}
                  disabled={isUploading}
                />
              </div>
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  標題
                </label>
                <Input
                  value={newTitle}
                  onChange={(e) => setNewTitle(e.target.value)}
                  placeholder="標題（選填）"
                  disabled={isUploading}
                />
              </div>
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  連結網址
                </label>
                <Input
                  value={newLinkUrl}
                  onChange={(e) => setNewLinkUrl(e.target.value)}
                  placeholder="點擊後跳轉網址（選填）"
                  disabled={isUploading}
                />
              </div>
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  排序（數字越小越前面）
                </label>
                <Input
                  type="number"
                  value={newSortOrder}
                  onChange={(e) => setNewSortOrder(e.target.value)}
                  disabled={isUploading}
                />
              </div>
              <div className="flex flex-col gap-2">
                <Button
                  type="submit"
                  disabled={isUploading || !uploadFile}
                  className="col-span-1 md:col-span-1"
                >
                  {isUploading ? "上傳中..." : "新增輪播圖"}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        {/* 輪播圖列表 */}
        <Card className="mt-6">
          <CardHeader>
            <CardTitle>輪播圖列表（共 {banners.length} 張）</CardTitle>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className="space-y-4">
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} className="h-96 w-full" />
                ))}
              </div>
            ) : banners.length === 0 ? (
              <p className="py-12 text-center text-muted-foreground">
                暫無輪播圖
              </p>
            ) : (
              <div className="overflow-x-auto">
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>排序</TableHead>
                      <TableHead>封面預覽</TableHead>
                      <TableHead>標題</TableHead>
                      <TableHead>連結網址</TableHead>
                      <TableHead>狀態</TableHead>
                      <TableHead className="text-right">操作</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {sortedBanners.map((banner) => (
                      <TableRow key={banner.id}>
                        <TableCell className="text-muted-foreground">
                          <Input
                            type="number"
                            value={banner.sort_order}
                            onChange={(e) => handleSortChange(banner.id, e)}
                            className="w-16 text-center bg-transparent border-0 focus:ring-0"
                          />
                        </TableCell>
                        <TableCell className="w-48">
                          <div className="flex items-center gap-3">
                            <img
                              src={banner.image_url}
                              alt={banner.title ?? ""}
                              className="w-32 h-16 object-cover rounded border border-border"
                            />
                            <span className="text-xs text-muted-foreground truncate max-w-[120px]">
                              {banner.image_url.split("/").pop()}
                            </span>
                          </div>
                        </TableCell>
                        <TableCell className="text-sm">
                          {banner.title ?? "(無標題)"}
                        </TableCell>
                        <TableCell className="text-sm text-muted-foreground truncate max-w-[200px]">
                          {banner.link_url ?? "(無連結)"}
                        </TableCell>
                        <TableCell>
                          <Badge
                            variant={
                              banner.is_enabled ? "default" : "secondary"
                            }
                            onClick={() => handleStatusToggle(banner)}
                            className="cursor-pointer"
                          >
                            {banner.is_enabled ? "已啟用" : "已禁用"}
                          </Badge>
                        </TableCell>
                        <TableCell>
                          <div className="flex justify-end gap-2">
                            <Button
                              variant="outline"
                              size="icon"
                              onClick={() => {
                                setEditTitle(banner.title ?? "");
                                setEditLinkUrl(banner.link_url ?? "");
                                setEditSortOrder(String(banner.sort_order));
                                setEditingBanner(banner);
                              }}
                            >
                              <Edit2 className="h-4 w-4" />
                            </Button>
                            <Button
                              variant="destructive"
                              size="icon"
                              onClick={() => handleDelete(banner.id)}
                              disabled={deleteMutation.isPending}
                            >
                              <Trash2 className="h-4 w-4" />
                            </Button>
                          </div>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </div>
            )}
          </CardContent>
        </Card>
      </Main>

      {/* 編輯輪播圖對話框 */}
      {editingBanner && (
        <Dialog
          open={true}
          onOpenChange={(open) => !open && setEditingBanner(null)}
        >
          <DialogContent>
            <DialogHeader>
              <DialogTitle>編輯輪播圖</DialogTitle>
              <DialogDescription>
                修改輪播圖的標題、連結和排序
              </DialogDescription>
            </DialogHeader>
            <form
              onSubmit={handleEditSubmit}
              className="grid grid-cols-1 gap-4"
            >
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  標題
                </label>
                <Input
                  value={editTitle}
                  onChange={(e) => setEditTitle(e.target.value)}
                  placeholder="標題（選填）"
                />
              </div>
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  連結網址
                </label>
                <Input
                  value={editLinkUrl}
                  onChange={(e) => setEditLinkUrl(e.target.value)}
                  placeholder="點擊後跳轉網址（選填）"
                />
              </div>
              <div className="flex flex-col gap-2">
                <label className="text-sm font-medium text-muted-foreground">
                  排序（數字越小越前面）
                </label>
                <Input
                  type="number"
                  value={editSortOrder}
                  onChange={(e) => setEditSortOrder(e.target.value)}
                />
              </div>
              <div className="flex justify-end gap-2">
                <Button
                  variant="outline"
                  onClick={() => setEditingBanner(null)}
                >
                  取消
                </Button>
                <Button type="submit" disabled={editMutation.isPending}>
                  {editMutation.isPending ? "保存中..." : "保存"}
                </Button>
              </div>
            </form>
          </DialogContent>
        </Dialog>
      )}
      
      {/* 刪除確認對話框 */}
      <ConfirmDialog
        open={deleteConfirmOpen}
        onOpenChange={(open) => {
          setDeleteConfirmOpen(open);
          if (!open) setDeleteTargetId(null);
        }}
        title="確認刪除"
        desc="確定要刪除這個輪播圖嗎？"
        confirmText="刪除"
        destructive
        isLoading={deleteMutation.isPending}
        handleConfirm={() => {
          if (deleteTargetId !== null) {
            setDeleteConfirmOpen(false);
            setDeleteTargetId(null);
            deleteMutation.mutate(deleteTargetId);
          }
        }}
      />
    </>
  );
}
