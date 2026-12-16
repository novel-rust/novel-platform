import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowDown, ArrowUp, Plus, Search, Trash2 } from "lucide-react";
import { toast } from "sonner";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Skeleton } from "@/components/ui/skeleton";
import { ConfigDrawer } from "@/components/config-drawer";
import { ConfirmDialog } from "@/components/confirm-dialog";
import { Header } from "@/components/layout/header";
import { Main } from "@/components/layout/main";
import { ProfileDropdown } from "@/components/profile-dropdown";
import { ThemeSwitch } from "@/components/theme-switch";
import api, { getErrorMessage } from "@/lib/api";

type ListType = "strongly" | "new" | "classic";

interface CuratedItem {
  id: number;
  list_type: ListType;
  book_id: number;
  sort_order: number;
  title: string;
  author: string;
  cover: string | null;
}

interface BookHit {
  id: number;
  title: string;
  author: string;
}

const LIST_TABS: { value: ListType; label: string }[] = [
  { value: "strongly", label: "強力推薦" },
  { value: "new", label: "新書精選" },
  { value: "classic", label: "經典完結" },
];

async function fetchCurated(listType: ListType): Promise<CuratedItem[]> {
  const res = await api.get("/curated", { params: { list_type: listType } });
  return res.data;
}

async function searchBooks(q: string): Promise<BookHit[]> {
  const res = await api.get("/search", { params: { q, limit: 20 } });
  return res.data;
}

export function Curated() {
  const queryClient = useQueryClient();
  const [activeTab, setActiveTab] = useState<ListType>("strongly");
  const [keyword, setKeyword] = useState("");
  const [confirmRemove, setConfirmRemove] = useState<CuratedItem | null>(null);

  const {
    data: items = [],
    isLoading,
    error,
  } = useQuery({
    queryKey: ["curated", activeTab],
    queryFn: () => fetchCurated(activeTab),
  });

  const { data: hits = [], isFetching: searching } = useQuery({
    queryKey: ["curated-search", keyword],
    queryFn: () => searchBooks(keyword),
    enabled: keyword.trim().length > 0,
  });

  const invalidate = () =>
    queryClient.invalidateQueries({ queryKey: ["curated", activeTab] });

  const generateCacheMutation = useMutation({
    mutationFn: (listType: ListType) =>
      api.put("/curated/cache", { list_type: listType }),
    onSuccess: (res) => {
      toast.success(`已生成快取 (${res.data.count} 本)`);
      invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, "生成快取失敗")),
  });

  const addMutation = useMutation({
    mutationFn: (bookId: number) =>
      api.post("/curated", { list_type: activeTab, book_id: bookId }),
    onSuccess: () => {
      toast.success("已加入榜單");
      setKeyword("");
      invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, "加入失敗")),
  });

  const removeMutation = useMutation({
    mutationFn: (id: number) => api.delete(`/curated/${id}`),
    onSuccess: () => {
      toast.success("已移除");
      setConfirmRemove(null);
      invalidate();
    },
    onError: (err) => toast.error(getErrorMessage(err, "移除失敗")),
  });

  const reorderMutation = useMutation({
    mutationFn: (bookIds: number[]) =>
      api.put("/curated/reorder", { list_type: activeTab, book_ids: bookIds }),
    onSuccess: () => invalidate(),
    onError: (err) => toast.error(getErrorMessage(err, "排序失敗")),
  });

  const move = (index: number, dir: -1 | 1) => {
    const target = index + dir;
    if (target < 0 || target >= items.length) return;
    const bookIds = items.map((i) => i.book_id);
    const [moved] = bookIds.splice(index, 1);
    bookIds.splice(target, 0, moved);
    reorderMutation.mutate(bookIds);
  };

  const handleAdd = (book: BookHit) => {
    if (items.some((i) => i.book_id === book.id)) {
      toast.error("該書已在榜單中");
      return;
    }
    addMutation.mutate(book.id);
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
          <h1 className="text-2xl font-bold tracking-tight">精選榜單</h1>
        </div>

        <Tabs
          value={activeTab}
          onValueChange={(v) => setActiveTab(v as ListType)}
        >
          <TabsList>
            {LIST_TABS.map((tab) => (
              <TabsTrigger key={tab.value} value={tab.value}>
                {tab.label}
              </TabsTrigger>
            ))}
          </TabsList>

          {LIST_TABS.map((tab) => (
            <TabsContent
              key={tab.value}
              value={tab.value}
              className="space-y-4"
            >
              {error && (
                <div className="rounded-md border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-destructive">
                  {getErrorMessage(error, "載入榜單失敗")}
                </div>
              )}

              {/* 搜尋加入 */}
              <Card>
                <CardHeader
                  className="flex flex-col sm:flex-row sm:items-center justify-between gap-2"
                >
                  <CardDescription>
                    搜尋書名後加入「{tab.label}」
                  </CardDescription>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => generateCacheMutation.mutate(tab.value)}
                    disabled={generateCacheMutation.isPending}
                  >
                    {generateCacheMutation.isPending
                      ? "生成中..."
                      : "生成快取"}
                  </Button>
                </CardHeader>
                <CardContent>
                  <div className="relative">
                    <Search className="absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground" />
                    <Input
                      value={keyword}
                      onChange={(e) => setKeyword(e.target.value)}
                      placeholder="搜尋書名..."
                      className="pl-10"
                    />
                  </div>
                  {keyword.trim().length > 0 && (
                    <div className="mt-2 divide-y rounded-md border">
                      {searching ? (
                        <p className="px-4 py-3 text-sm text-muted-foreground">
                          搜尋中...
                        </p>
                      ) : hits.length === 0 ? (
                        <p className="px-4 py-3 text-sm text-muted-foreground">
                          無搜尋結果
                        </p>
                      ) : (
                        hits.map((book) => {
                          const inList = items.some(
                            (i) => i.book_id === book.id,
                          );
                          return (
                            <div
                              key={book.id}
                              className="flex items-center gap-3 px-4 py-2"
                            >
                              <div className="min-w-0 flex-1">
                                <p className="truncate text-sm font-medium">
                                  {book.title}
                                </p>
                                <p className="truncate text-xs text-muted-foreground">
                                  {book.author}
                                </p>
                              </div>
                              <Button
                                size="sm"
                                variant={inList ? "outline" : "default"}
                                disabled={inList || addMutation.isPending}
                                onClick={() => handleAdd(book)}
                              >
                                {inList ? (
                                  "已在榜單"
                                ) : (
                                  <>
                                    <Plus className="mr-1 h-3 w-3" />
                                    加入
                                  </>
                                )}
                              </Button>
                            </div>
                          );
                        })
                      )}
                    </div>
                  )}
                </CardContent>
              </Card>

              {/* 榜單列表（可排序、移除） */}
              <Card>
                <CardHeader>
                  <CardDescription>
                    共 {items.length} 本，使用上下按鈕調整順序
                  </CardDescription>
                </CardHeader>
                <CardContent>
                  {isLoading ? (
                    <div className="space-y-2">
                      {[1, 2, 3].map((i) => (
                        <Skeleton key={i} className="h-14 w-full" />
                      ))}
                    </div>
                  ) : items.length === 0 ? (
                    <p className="py-12 text-center text-muted-foreground">
                      榜單為空，搜尋書名加入
                    </p>
                  ) : (
                    <div className="divide-y">
                      {items.map((item, index) => (
                        <div
                          key={item.id}
                          className="flex items-center gap-3 py-2"
                        >
                          <span className="w-8 text-center text-sm font-bold text-muted-foreground">
                            {index + 1}
                          </span>
                          {item.cover && (
                            <img
                              src={item.cover}
                              alt=""
                              className="h-10 w-8 rounded object-cover"
                              loading="lazy"
                            />
                          )}
                          <div className="min-w-0 flex-1">
                            <p className="truncate text-sm font-medium">
                              {item.title}
                            </p>
                            <p className="truncate text-xs text-muted-foreground">
                              {item.author}
                            </p>
                          </div>
                          <div className="flex gap-1">
                            <Button
                              variant="ghost"
                              size="icon"
                              disabled={
                                index === 0 || reorderMutation.isPending
                              }
                              onClick={() => move(index, -1)}
                              title="上移"
                            >
                              <ArrowUp className="h-4 w-4" />
                            </Button>
                            <Button
                              variant="ghost"
                              size="icon"
                              disabled={
                                index === items.length - 1 ||
                                reorderMutation.isPending
                              }
                              onClick={() => move(index, 1)}
                              title="下移"
                            >
                              <ArrowDown className="h-4 w-4" />
                            </Button>
                            <Button
                              variant="ghost"
                              size="icon"
                              className="text-destructive"
                              onClick={() => setConfirmRemove(item)}
                              title="移除"
                            >
                              <Trash2 className="h-4 w-4" />
                            </Button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </CardContent>
              </Card>
            </TabsContent>
          ))}
        </Tabs>

        <ConfirmDialog
          open={!!confirmRemove}
          onOpenChange={(open) => !open && setConfirmRemove(null)}
          title="確認移除"
          desc={`確定要移除《${confirmRemove?.title ?? ""}》嗎？`}
          confirmText="移除"
          destructive
          isLoading={removeMutation.isPending}
          handleConfirm={() =>
            confirmRemove && removeMutation.mutate(confirmRemove.id)
          }
        />
        <ConfirmDialog
          open={!!confirmRemove}
          onOpenChange={(open) => !open && setConfirmRemove(null)}
          title="確認移除"
          desc={"確定要移除《" + (confirmRemove?.title ?? "") + "》嗎？"}
          confirmText="移除"
          destructive
          isLoading={removeMutation.isPending}
          handleConfirm={() =>
            confirmRemove && removeMutation.mutate(confirmRemove.id)
          }
        />
      </Main>
    </>
  );
}
