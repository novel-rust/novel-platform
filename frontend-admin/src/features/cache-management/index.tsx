import { useEffect, useState } from "react";
import type React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Trash2, RefreshCw } from "lucide-react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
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
import api, { getErrorMessage } from "@/lib/api";

type CacheType = "hot_books" | "chapters" | "banners" | "tags" | "new_books";

interface CacheEntry {
  cache_type: string;
  key: string;
  value: string | null;
}

interface CacheListResponse {
  entries: CacheEntry[];
  count: number;
  total: number;
  limit: number;
  offset: number;
}

const CACHE_LABELS: Record<CacheType, string> = {
  hot_books: "熱門書籍 (hot_books)",
  chapters: "章節內容 (chapters)",
  banners: "輪播圖 (banners)",
  tags: "標籤 (tags)",
  new_books: "新書精選 (new_books)",
};

async function fetchCacheList(params: {
  limit: number;
  offset: number;
  search: string;
  cacheType: CacheType | "all";
}): Promise<CacheListResponse> {
  const res = await api.get("/cache", {
    params: {
      limit: params.limit,
      offset: params.offset,
      search: params.search || undefined,
      cache_type: params.cacheType,
    },
  });
  return res.data;
}

export function CacheManagement() {
  const queryClient = useQueryClient();
  const [selectedType, setSelectedType] = useState<CacheType | "all">("all");
  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [page, setPage] = useState(1);
  const [limit, setLimit] = useState(50);
  const [editEntry, setEditEntry] = useState<CacheEntry | null>(null);
  const [editValue, setEditValue] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<CacheEntry | null>(null);
  const [confirmClearType, setConfirmClearType] = useState<CacheType | null>(
    null,
  );
  const [confirmClearAll, setConfirmClearAll] = useState(false);

  // 搜尋輸入防抖，避免每次按鍵都打 API
  useEffect(() => {
    const timer = setTimeout(() => {
      setSearch(searchInput.trim());
      setPage(1);
    }, 300);
    return () => clearTimeout(timer);
  }, [searchInput]);

  const offset = (page - 1) * limit;

  const { data, isLoading, error } = useQuery({
    queryKey: ["cache", selectedType, search, page, limit],
    queryFn: () =>
      fetchCacheList({ limit, offset, search, cacheType: selectedType }),
  });

  const entries = data?.entries ?? [];
  const total = data?.total ?? 0;
  const pageCount = Math.ceil(total / limit) || 1;

  // 刪除資料後若當前頁超出範圍，自動回到最後一頁
  useEffect(() => {
    if (page > pageCount) setPage(pageCount);
  }, [page, pageCount]);

  const updateMutation = useMutation({
    mutationFn: (entry: CacheEntry) =>
      api.put(`/cache/${entry.cache_type}/${entry.key}`, { value: editValue }),
    onSuccess: () => {
      toast.success("已更新");
      setEditEntry(null);
      queryClient.invalidateQueries({ queryKey: ["cache"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "更新失敗")),
  });

  const deleteMutation = useMutation({
    mutationFn: (entry: CacheEntry) =>
      api.delete(`/cache/${entry.cache_type}/${entry.key}`),
    onSuccess: () => {
      toast.success("已刪除");
      setConfirmDelete(null);
      queryClient.invalidateQueries({ queryKey: ["cache"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "刪除失敗")),
  });

  const clearTypeMutation = useMutation({
    mutationFn: (t: CacheType) => api.delete(`/cache/${t}`),
    onSuccess: () => {
      toast.success("已清空");
      setConfirmClearType(null);
      queryClient.invalidateQueries({ queryKey: ["cache"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "清空失敗")),
  });

  const clearAllMutation = useMutation({
    mutationFn: () => api.delete("/cache"),
    onSuccess: () => {
      toast.success("已清空所有快取");
      setConfirmClearAll(false);
      queryClient.invalidateQueries({ queryKey: ["cache"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "清空失敗")),
  });

  return (
    <>
      <Header fixed>
        <div className="ms-auto flex items-center space-x-4">
          <ThemeSwitch />
          <ConfigDrawer />
          <ProfileDropdown />
        </div>
      </Header>
      <Main className="flex flex-1 flex-col gap-4 sm:gap-6">
        <div className="flex flex-wrap items-end justify-between gap-2">
          <div>
            <h2 className="text-2xl font-bold tracking-tight">Moka 快取管理</h2>
            <p className="text-muted-foreground">
              管理 Moka 記憶體快取的四種類型：hot_books、chapters、banners、new_books
            </p>
          </div>
          <div className="flex items-center gap-2">
            <Input
              className="w-56"
              placeholder="搜尋 Key 名稱…"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
            />
            <select
              className="border rounded px-3 py-2 text-sm"
              value={selectedType}
              onChange={(e) => {
                setSelectedType(e.target.value as CacheType | "all");
                setPage(1);
              }}
            >
              <option value="all">全部</option>
              {(Object.keys(CACHE_LABELS) as CacheType[]).map((t) => (
                <option key={t} value={t}>
                  {CACHE_LABELS[t]}
                </option>
              ))}
            </select>
            <Button
              variant="outline"
              size="sm"
              onClick={() =>
                queryClient.invalidateQueries({ queryKey: ["cache"] })
              }
            >
              <RefreshCw className="mr-2 h-4 w-4" />
              重新整理
            </Button>
            {selectedType !== "all" && (
              <Button
                variant="destructive"
                size="sm"
                onClick={() => setConfirmClearType(selectedType as CacheType)}
                disabled={total === 0 && !search}
              >
                <Trash2 className="mr-2 h-4 w-4" />
                清空此類型
              </Button>
            )}
            <Button
              variant="destructive"
              size="sm"
              onClick={() => setConfirmClearAll(true)}
              disabled={total === 0 && !search}
            >
              <Trash2 className="mr-2 h-4 w-4" />
              清空全部
            </Button>
          </div>
        </div>

        {error && (
          <div className="text-red-500 text-sm">
            {getErrorMessage(error, "載入失敗")}
          </div>
        )}

        <Card>
          <CardHeader>
            <CardTitle>
              {selectedType === "all"
                ? "全部快取"
                : CACHE_LABELS[selectedType as CacheType]}
            </CardTitle>
            <CardDescription>
              共 {total} 筆資料（第 {page} / {pageCount} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className="space-y-2">
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} className="h-10 w-full" />
                ))}
              </div>
            ) : entries.length === 0 ? (
              <p className="text-muted-foreground text-sm py-4 text-center">
                目前無快取資料
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead className="w-[120px]">類型</TableHead>
                    <TableHead className="w-[40%]">Key</TableHead>
                    <TableHead>Value (預覽)</TableHead>
                    <TableHead className="w-[120px] text-right">操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {entries.map((entry) => (
                    <TableRow key={`${entry.cache_type}:${entry.key}`}>
                      <TableCell className="text-xs font-mono">
                        {entry.cache_type}
                      </TableCell>
                      <TableCell className="font-mono text-sm break-all">
                        {entry.key}
                      </TableCell>
                      <TableCell className="text-sm break-all max-w-[200px]">
                        {entry.value
                          ? entry.value.length > 25
                            ? entry.value.slice(0, 25) + "..."
                            : entry.value
                          : "(無 value)"}
                      </TableCell>
                      <TableCell className="text-right">
                        <div className="flex justify-end gap-1">
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              setEditEntry(entry);
                              setEditValue(entry.value ?? "");
                            }}
                          >
                            編輯
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="text-red-500"
                            onClick={() => setConfirmDelete(entry)}
                          >
                            刪除
                          </Button>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
          <div className="px-4 py-3 border-t flex items-center justify-between text-sm">
            <p className="text-muted-foreground">
              第 {page} / {pageCount} 頁
            </p>
            <div className="flex items-center gap-2">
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
                onClick={() => setPage((p) => Math.min(pageCount, p + 1))}
                disabled={page >= pageCount || isLoading}
              >
                下一頁
              </Button>
              <select
                className="border rounded px-2 py-1 text-sm"
                value={limit}
                onChange={(e) => {
                  setLimit(Number(e.target.value));
                  setPage(1);
                }}
              >
                {[10, 25, 50, 100].map((l) => (
                  <option key={l} value={l}>
                    每頁 {l} 筆
                  </option>
                ))}
              </select>
            </div>
          </div>
        </Card>
      </Main>

      {/* 編輯 dialog */}
      <Dialog open={!!editEntry} onOpenChange={(o) => !o && setEditEntry(null)}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>編輯 Value</DialogTitle>
            <DialogDescription className="break-all">
              {editEntry?.cache_type} / {editEntry?.key}
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-4">
            <Textarea
              value={editValue}
              onChange={(e) => setEditValue(e.target.value)}
              placeholder="輸入新的 value"
              rows={10}
              style={{ fieldSizing: "fixed" } as React.CSSProperties}
              className="font-mono text-sm max-h-[400px] resize-y overflow-auto"
            />
            <div className="flex justify-end gap-2">
              <Button variant="outline" onClick={() => setEditEntry(null)}>
                取消
              </Button>
              <Button
                onClick={() => editEntry && updateMutation.mutate(editEntry)}
                disabled={updateMutation.isPending}
              >
                儲存
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      {/* 刪除確認 */}
      <ConfirmDialog
        open={!!confirmDelete}
        onOpenChange={(o) => !o && setConfirmDelete(null)}
        title="確定刪除？"
        desc={`確定要刪除快取 key「${confirmDelete?.key}」嗎？`}
        confirmText="刪除"
        destructive
        isLoading={deleteMutation.isPending}
        handleConfirm={() =>
          confirmDelete && deleteMutation.mutate(confirmDelete)
        }
      />

      {/* 清空類型確認 */}
      <ConfirmDialog
        open={!!confirmClearType}
        onOpenChange={(o) => !o && setConfirmClearType(null)}
        title="確定清空此類型快取？"
        desc={`確定要清空 ${confirmClearType ? CACHE_LABELS[confirmClearType] : ""} 的所有快取嗎？`}
        confirmText="清空"
        destructive
        isLoading={clearTypeMutation.isPending}
        handleConfirm={() =>
          confirmClearType && clearTypeMutation.mutate(confirmClearType)
        }
      />

      {/* 清空全部確認 */}
      <ConfirmDialog
        open={confirmClearAll}
        onOpenChange={(o) => !o && setConfirmClearAll(false)}
        title="確定清空所有快取？"
        desc="確定要清空所有 Moka 快取嗎？此操作無法復原。"
        confirmText="清空全部"
        destructive
        isLoading={clearAllMutation.isPending}
        handleConfirm={() => clearAllMutation.mutate()}
      />
    </>
  );
}
