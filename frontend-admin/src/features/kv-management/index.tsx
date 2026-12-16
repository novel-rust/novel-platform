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

type KvTable = "rankings" | "latest_updates" | "hot_cache" | "tags" | "all";

interface KvEntry {
  table: string;
  key: string;
  value: string;
}

const TABLES: KvTable[] = ["rankings", "latest_updates", "hot_cache", "tags"];

const TABLE_LABELS: Record<string, string> = {
  rankings: "排行榜 (rankings)",
  latest_updates: "最新更新 (latest_updates)",
  hot_cache: "熱門快取 (hot_cache)",
  tags: "標籤 (tags)",
};

async function fetchKvTable(
  table: string,
  limit: number,
  offset: number,
  search: string,
): Promise<{ entries: KvEntry[]; total: number }> {
  const res = await api.get(`/kv/${table}`, {
    params: { limit, offset, search: search || undefined },
  });
  return res.data;
}

export function KvManagement() {
  const queryClient = useQueryClient();
  const [selectedTable, setSelectedTable] = useState<KvTable>("all");
  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [page, setPage] = useState(1);
  const [limit, setLimit] = useState(50);
  const [editEntry, setEditEntry] = useState<KvEntry | null>(null);
  const [editValue, setEditValue] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<KvEntry | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);

  const offset = (page - 1) * limit;

  // 搜尋輸入防抖，避免每次按鍵都打 API
  useEffect(() => {
    const timer = setTimeout(() => {
      setSearch(searchInput.trim());
      setPage(1);
    }, 300);
    return () => clearTimeout(timer);
  }, [searchInput]);

  const { data, isLoading, error } = useQuery({
    queryKey: ["kv", selectedTable, search, page, limit],
    queryFn: () => fetchKvTable(selectedTable, limit, offset, search),
  });

  const entries = data?.entries ?? [];
  const total = data?.total ?? 0;
  const pageCount = Math.ceil(total / limit) || 1;

  // 刪除資料後若當前頁超出範圍，自動回到最後一頁
  useEffect(() => {
    if (page > pageCount) setPage(pageCount);
  }, [page, pageCount]);

  const updateMutation = useMutation({
    mutationFn: (entry: KvEntry) =>
      api.put(`/kv/${entry.table}/${entry.key}`, { value: editValue }),
    onSuccess: () => {
      toast.success("已更新");
      setEditEntry(null);
      queryClient.invalidateQueries({ queryKey: ["kv"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "更新失敗")),
  });

  const deleteMutation = useMutation({
    mutationFn: (entry: KvEntry) =>
      api.delete(`/kv/${entry.table}/${entry.key}`),
    onSuccess: () => {
      toast.success("已刪除");
      setConfirmDelete(null);
      queryClient.invalidateQueries({ queryKey: ["kv"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "刪除失敗")),
  });

  const clearMutation = useMutation({
    mutationFn: ({ table, isAll }: { table: string; isAll: boolean }) => {
      if (isAll) {
        // 清空全部表：對每個表分別調用清空 API
        return Promise.all(
          TABLES.map((t) => api.delete(`/kv/${t}`)),
        );
      }
      return Promise.all([api.delete(`/kv/${table}`)]);
    },
    onSuccess: () => {
      toast.success("已清空");
      setConfirmClear(false);
      queryClient.invalidateQueries({ queryKey: ["kv"] });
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
            <h2 className="text-2xl font-bold tracking-tight">Redb KV 管理</h2>
            <p className="text-muted-foreground">
              管理 Redb 高速鍵值儲存的四張表：rankings、latest_updates、hot_cache、tags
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
              value={selectedTable}
              onChange={(e) => {
                setSelectedTable(e.target.value as KvTable);
                setPage(1);
              }}
            >
              <option value="all">全部</option>
              {TABLES.map((t) => (
                <option key={t} value={t}>
                  {TABLE_LABELS[t]}
                </option>
              ))}
            </select>
            <Button
              variant="outline"
              size="sm"
              onClick={() =>
                queryClient.invalidateQueries({ queryKey: ["kv"] })
              }
            >
              <RefreshCw className="mr-2 h-4 w-4" />
              重新整理
            </Button>
            {selectedTable !== "all" && (
              <Button
                variant="destructive"
                size="sm"
                onClick={() => setConfirmClear(true)}
                disabled={total === 0 && !search}
              >
                <Trash2 className="mr-2 h-4 w-4" />
                清空此表
              </Button>
            )}
            {selectedTable === "all" && (
              <Button
                variant="destructive"
                size="sm"
                onClick={() => setConfirmClear(true)}
                disabled={total === 0 && !search}
              >
                <Trash2 className="mr-2 h-4 w-4" />
                清空全部表
              </Button>
            )}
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
              {selectedTable === "all"
                ? "全部 KV 資料"
                : TABLE_LABELS[selectedTable]}
            </CardTitle>
            <CardDescription>
              共 {total} 筆資料（第 {page} / {pageCount} 頁）
            </CardDescription>
          </CardHeader>
          <CardContent className="px-6 py-2">
            {isLoading ? (
              <div className="space-y-2">
                {[1, 2, 3].map((i) => (
                  <Skeleton key={i} className="h-10 w-full" />
                ))}
              </div>
            ) : entries.length === 0 ? (
              <p className="py-12 text-center text-muted-foreground">
                暫無資料
              </p>
            ) : (
              <div className="overflow-x-auto">
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead className="w-[120px]">表名</TableHead>
                      <TableHead className="w-[40%]">Key</TableHead>
                      <TableHead>Value (預覽)</TableHead>
                      <TableHead className="w-[120px] text-right">操作</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {entries.map((entry) => (
                      <TableRow key={`${entry.table}:${entry.key}`}>
                        <TableCell className="text-xs font-mono">
                          {TABLE_LABELS[entry.table] || entry.table}
                        </TableCell>
                        <TableCell className="font-mono text-sm break-all">
                          {entry.key}
                        </TableCell>
                        <TableCell className="text-sm break-all max-w-[200px]">
                          {entry.value.length > 25
                            ? entry.value.slice(0, 25) + "..."
                            : entry.value}
                        </TableCell>
                        <TableCell className="text-right">
                          <div className="flex justify-end gap-1">
                            <Button
                              variant="ghost"
                              size="sm"
                              onClick={() => {
                                setEditEntry(entry);
                                setEditValue(entry.value);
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
              </div>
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

        {/* 編輯 dialog */}
        <Dialog open={!!editEntry} onOpenChange={(o) => !o && setEditEntry(null)}>
          <DialogContent className="max-w-2xl">
            <DialogHeader>
              <DialogTitle>編輯 Value</DialogTitle>
              <DialogDescription className="break-all">
                {editEntry?.table} / {editEntry?.key}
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
          desc={`確定要刪除 key「${confirmDelete?.key}」嗎？`}
          confirmText="刪除"
          destructive
          isLoading={deleteMutation.isPending}
          handleConfirm={() =>
            confirmDelete && deleteMutation.mutate(confirmDelete)
          }
        />

        {/* 清空確認 */}
        <ConfirmDialog
          open={confirmClear}
          onOpenChange={(o) => !o && setConfirmClear(false)}
          title={
            selectedTable === "all"
              ? "確定清空所有表？"
              : `確定清空 ${TABLE_LABELS[selectedTable]}？`
          }
          desc={
            selectedTable === "all"
              ? "確定要清空所有 KV 表的資料嗎？此操作無法復原。"
              : `確定要清空 ${TABLE_LABELS[selectedTable]} 的所有資料嗎？此操作無法復原。`
          }
          confirmText="清空"
          destructive
          isLoading={clearMutation.isPending}
          handleConfirm={() =>
            clearMutation.mutate({
              table: selectedTable === "all" ? "all" : selectedTable,
              isAll: selectedTable === "all",
            })
          }
        />
      </Main>
    </>
  );
}
