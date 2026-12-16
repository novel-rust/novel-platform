import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Database, HardDrive, RefreshCw, ScanSearch, Trash2 } from "lucide-react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { ConfigDrawer } from "@/components/config-drawer";
import { ConfirmDialog } from "@/components/confirm-dialog";
import { Header } from "@/components/layout/header";
import { Main } from "@/components/layout/main";
import { ProfileDropdown } from "@/components/profile-dropdown";
import { ThemeSwitch } from "@/components/theme-switch";
import api, { getErrorMessage } from "@/lib/api";

// ---------------------------------------------------------------------------
// 型別（對應 backend/src/handlers/storage_admin.rs 與 storage/rebuild.rs）
// ---------------------------------------------------------------------------

interface ChapterCacheStats {
  entries: number;
  estimated_bytes: number;
  max_entries: number;
  max_bytes: number;
}

interface BackupFile {
  name: string;
  size: number;
  modified_at: string;
}

interface RebuildStats {
  chapters: number;
  unique_blocks: number;
  duplicate_refs: number;
  invalid_chapters: number;
  old_size: number;
  new_size: number;
  saved_bytes: number;
  duration_ms: number;
  keep_backup: boolean;
  backup_path: string | null;
  finished_at: string;
}

interface RebuildStatus {
  running: boolean;
  phase: string;
  processed: number;
  total: number;
  error: string | null;
  last: RebuildStats | null;
  last_started_at: string | null;
}

interface StorageStats {
  dat_size: number;
  index_size: number;
  index_capacity: number;
  index_count: number;
  index_load_factor: number;
  chapters: number;
  chapters_with_content: number;
  live_bytes: number;
  unique_bytes: number;
  duplicate_bytes: number;
  orphan_bytes: number;
  backups: BackupFile[];
  chapter_cache: ChapterCacheStats;
  dedup_appends: number;
  dedup_hits: number;
  rebuild: RebuildStatus;
}

interface ScanResult {
  dat_size: number;
  chapters: number;
  chapters_with_content: number;
  live_bytes: number;
  unique_bytes: number;
  duplicate_bytes: number;
  orphan_bytes: number;
  invalid_chapters: number;
  estimated_new_size: number;
  estimated_saved_bytes: number;
}

// ---------------------------------------------------------------------------
// 工具
// ---------------------------------------------------------------------------

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

const PHASE_LABELS: Record<string, string> = {
  idle: "閒置",
  preparing: "準備中",
  rebuilding: "重建中",
  swapping: "切換檔案",
  updating: "更新資料庫",
  done: "完成",
  failed: "失敗",
};

export function StorageManagement() {
  const queryClient = useQueryClient();
  const [keepBackup, setKeepBackup] = useState(true);
  const [confirmRebuild, setConfirmRebuild] = useState(false);
  const [confirmDeleteBackup, setConfirmDeleteBackup] = useState<string | null>(
    null,
  );
  const [scanResult, setScanResult] = useState<ScanResult | null>(null);

  const { data, isLoading, error } = useQuery<StorageStats>({
    queryKey: ["storage-stats"],
    queryFn: async () => (await api.get("/storage/stats")).data,
    // 重建進行中時加快輪詢，其餘時間維持低頻
    refetchInterval: (query) =>
      query.state.data?.rebuild?.running ? 1000 : 10000,
  });

  const rebuild = data?.rebuild;

  // 重建完成 → 重新抓統計並提示
  useEffect(() => {
    if (!rebuild?.last) return;
    toast.success(
      `重建完成：${rebuild.last.chapters.toLocaleString()} 章、節省 ${formatBytes(
        Math.max(0, rebuild.last.saved_bytes),
      )}`,
      { id: "rebuild-done" },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rebuild?.last?.finished_at]);

  useEffect(() => {
    if (rebuild?.error) {
      toast.error(`重建失敗：${rebuild.error}`, { id: "rebuild-error" });
    }
  }, [rebuild?.error]);

  const scanMutation = useMutation({
    mutationFn: async () => (await api.post("/storage/scan")).data as ScanResult,
    onSuccess: (result) => {
      setScanResult(result);
      toast.success("掃描完成（未寫入任何檔案）");
    },
    onError: (err) => toast.error(getErrorMessage(err, "掃描失敗")),
  });

  const rebuildMutation = useMutation({
    mutationFn: async () =>
      (
        await api.post("/storage/rebuild", { keep_backup: keepBackup })
      ).data as { started: boolean; keep_backup: boolean },
    onSuccess: () => {
      setConfirmRebuild(false);
      toast.success("已開始背景重建，可離開此頁，稍後回來查看結果");
      queryClient.invalidateQueries({ queryKey: ["storage-stats"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "無法開始重建")),
  });

  const deleteBackupMutation = useMutation({
    mutationFn: (name: string) =>
      api.delete(`/storage/backups/${encodeURIComponent(name)}`),
    onSuccess: () => {
      toast.success("備份已刪除");
      setConfirmDeleteBackup(null);
      queryClient.invalidateQueries({ queryKey: ["storage-stats"] });
    },
    onError: (err) => toast.error(getErrorMessage(err, "刪除失敗")),
  });

  const progress =
    rebuild && rebuild.total > 0
      ? Math.min(100, Math.round((rebuild.processed / rebuild.total) * 100))
      : 0;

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
            <h2 className="text-2xl font-bold tracking-tight">文本儲存管理</h2>
            <p className="text-muted-foreground">
              `book.dat` 去重索引、孤兒空間與重建（compaction）
            </p>
          </div>
          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              onClick={() => scanMutation.mutate()}
              disabled={scanMutation.isPending || rebuild?.running}
            >
              <ScanSearch className="mr-2 h-4 w-4" />
              {scanMutation.isPending ? "掃描中…" : "掃描（不寫檔）"}
            </Button>
            <Button
              size="sm"
              onClick={() => setConfirmRebuild(true)}
              disabled={rebuild?.running || rebuildMutation.isPending}
            >
              <RefreshCw className="mr-2 h-4 w-4" />
              重建 `book.dat`
            </Button>
          </div>
        </div>

        {error && (
          <div className="text-red-500 text-sm">
            {getErrorMessage(error, "載入失敗")}
          </div>
        )}

        {/* 概覽 */}
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <Card>
            <CardHeader className="pb-2">
              <CardDescription className="flex items-center gap-1">
                <HardDrive className="h-4 w-4" /> book.dat
              </CardDescription>
              <CardTitle className="text-2xl">
                {isLoading ? <Skeleton className="h-7 w-24" /> : formatBytes(data?.dat_size ?? 0)}
              </CardTitle>
            </CardHeader>
            <CardContent className="text-xs text-muted-foreground">
              去重後仍引用 {formatBytes(data?.unique_bytes ?? 0)}｜孤兒{" "}
              {formatBytes(data?.orphan_bytes ?? 0)}
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="pb-2">
              <CardDescription className="flex items-center gap-1">
                <Database className="h-4 w-4" /> book.idx
              </CardDescription>
              <CardTitle className="text-2xl">
                {isLoading ? <Skeleton className="h-7 w-24" /> : formatBytes(data?.index_size ?? 0)}
              </CardTitle>
            </CardHeader>
            <CardContent className="text-xs text-muted-foreground">
              {data ? `${data.index_count.toLocaleString()} / ${data.index_capacity.toLocaleString()} 槽` : "—"}
              {data ? `｜負載 ${(data.index_load_factor * 100).toFixed(1)}%` : ""}
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="pb-2">
              <CardDescription>章節</CardDescription>
              <CardTitle className="text-2xl">
                {isLoading ? (
                  <Skeleton className="h-7 w-24" />
                ) : (
                  (data?.chapters ?? 0).toLocaleString()
                )}
              </CardTitle>
            </CardHeader>
            <CardContent className="text-xs text-muted-foreground">
              有內容 {(data?.chapters_with_content ?? 0).toLocaleString()}｜活躍{" "}
              {formatBytes(data?.live_bytes ?? 0)}
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="pb-2">
              <CardDescription>去重累計</CardDescription>
              <CardTitle className="text-2xl">
                {isLoading ? (
                  <Skeleton className="h-7 w-24" />
                ) : (
                  (data?.dedup_hits ?? 0).toLocaleString()
                )}
              </CardTitle>
            </CardHeader>
            <CardContent className="text-xs text-muted-foreground">
              命中 / 寫入 {(data?.dedup_appends ?? 0).toLocaleString()}
              ｜重複引用 {formatBytes(data?.duplicate_bytes ?? 0)}
            </CardContent>
          </Card>
        </div>

        {/* 重建進度 / 上次結果 */}
        <Card>
          <CardHeader>
            <CardTitle>重建狀態</CardTitle>
            <CardDescription>
              {rebuild?.running
                ? `進行中：${PHASE_LABELS[rebuild.phase] ?? rebuild.phase}`
                : rebuild?.last
                  ? `上次完成於 ${rebuild.last.finished_at}`
                  : "尚未執行過重建"}
              {rebuild?.last_started_at && rebuild?.running
                ? `｜開始於 ${rebuild.last_started_at}`
                : ""}
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {rebuild?.running && (
              <div className="space-y-1">
                <div className="h-2 w-full overflow-hidden rounded bg-muted">
                  <div
                    className="h-full bg-primary transition-all"
                    style={{ width: `${progress}%` }}
                  />
                </div>
                <p className="text-xs text-muted-foreground">
                  {rebuild.processed.toLocaleString()} /{" "}
                  {rebuild.total.toLocaleString()}（{progress}%）
                </p>
              </div>
            )}

            {rebuild?.error && (
              <p className="text-sm text-red-500">錯誤：{rebuild.error}</p>
            )}

            {rebuild?.last ? (
              <div className="grid gap-3 text-sm sm:grid-cols-2 lg:grid-cols-4">
                <Stat label="處理章節" value={rebuild.last.chapters.toLocaleString()} />
                <Stat label="唯一區塊" value={rebuild.last.unique_blocks.toLocaleString()} />
                <Stat label="重複引用" value={rebuild.last.duplicate_refs.toLocaleString()} />
                <Stat label="無效章節" value={rebuild.last.invalid_chapters.toLocaleString()} />
                <Stat label="重建前" value={formatBytes(rebuild.last.old_size)} />
                <Stat label="重建後" value={formatBytes(rebuild.last.new_size)} />
                <Stat
                  label="節省"
                  value={formatBytes(Math.max(0, rebuild.last.saved_bytes))}
                />
                <Stat
                  label="耗時"
                  value={`${(rebuild.last.duration_ms / 1000).toFixed(1)} 秒`}
                />
              </div>
            ) : (
              <p className="text-sm text-muted-foreground">
                重建會移除孤兒資料塊、合併重複內容並重建 `book.idx`。百萬章節約需 10–30 秒。
              </p>
            )}
          </CardContent>
        </Card>

        {/* 掃描結果 */}
        {scanResult && (
          <Card>
            <CardHeader>
              <CardTitle>掃描結果（dry-run）</CardTitle>
              <CardDescription>
                檔案 {formatBytes(scanResult.dat_size)} → 預估{" "}
                {formatBytes(scanResult.estimated_new_size)}，可節省{" "}
                {formatBytes(scanResult.estimated_saved_bytes)}
              </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-3 text-sm sm:grid-cols-2 lg:grid-cols-4">
              <Stat label="章節總數" value={scanResult.chapters.toLocaleString()} />
              <Stat
                label="有內容章節"
                value={scanResult.chapters_with_content.toLocaleString()}
              />
              <Stat label="活躍位元組" value={formatBytes(scanResult.live_bytes)} />
              <Stat label="去重後位元組" value={formatBytes(scanResult.unique_bytes)} />
              <Stat label="重複引用" value={formatBytes(scanResult.duplicate_bytes)} />
              <Stat label="孤兒位元組" value={formatBytes(scanResult.orphan_bytes)} />
              <Stat
                label="無效章節"
                value={scanResult.invalid_chapters.toLocaleString()}
              />
              <Stat
                label="可節省"
                value={formatBytes(scanResult.estimated_saved_bytes)}
              />
            </CardContent>
          </Card>
        )}

        {/* 章節快取 */}
        <Card>
          <CardHeader>
            <CardTitle>章節內容快取</CardTitle>
            <CardDescription>
              上限來自 `data/config.toml` 的 [cache.chapter]，修改後 5 秒內熱重載
            </CardDescription>
          </CardHeader>
          <CardContent className="grid gap-3 text-sm sm:grid-cols-2 lg:grid-cols-4">
            <Stat
              label="目前條目"
              value={(data?.chapter_cache.entries ?? 0).toLocaleString()}
            />
            <Stat
              label="目前佔用"
              value={formatBytes(data?.chapter_cache.estimated_bytes ?? 0)}
            />
            <Stat
              label="條目上限"
              value={(data?.chapter_cache.max_entries ?? 0).toLocaleString()}
            />
            <Stat
              label="容量上限"
              value={formatBytes(data?.chapter_cache.max_bytes ?? 0)}
            />
          </CardContent>
        </Card>

        {/* 備份 */}
        <Card>
          <CardHeader>
            <CardTitle>備份檔</CardTitle>
            <CardDescription>
              重建時若勾選「保留備份」，舊 `book.dat` 會保留為 `book.dat.bak-*`
            </CardDescription>
          </CardHeader>
          <CardContent>
            {(data?.backups.length ?? 0) === 0 ? (
              <p className="text-muted-foreground py-4 text-center text-sm">
                目前沒有備份檔
              </p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>檔名</TableHead>
                    <TableHead className="w-[140px]">大小</TableHead>
                    <TableHead className="w-[200px]">建立時間</TableHead>
                    <TableHead className="w-[100px] text-right">操作</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data?.backups.map((backup) => (
                    <TableRow key={backup.name}>
                      <TableCell className="font-mono text-xs break-all">
                        {backup.name}
                      </TableCell>
                      <TableCell>{formatBytes(backup.size)}</TableCell>
                      <TableCell>{backup.modified_at}</TableCell>
                      <TableCell className="text-right">
                        <Button
                          variant="ghost"
                          size="sm"
                          className="text-red-500"
                          onClick={() => setConfirmDeleteBackup(backup.name)}
                        >
                          <Trash2 className="h-4 w-4" />
                        </Button>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      </Main>

      {/* 重建確認 */}
      <ConfirmDialog
        open={confirmRebuild}
        onOpenChange={(o) => {
          setConfirmRebuild(o);
          if (!o) setKeepBackup(true);
        }}
        title="確定重建 book.dat？"
        desc="重建期間章節讀取會短暫等待（百萬章節約 10–30 秒）。過程中請勿重啟服務。"
        confirmText="開始重建"
        isLoading={rebuildMutation.isPending}
        handleConfirm={() => rebuildMutation.mutate()}
      >
        <label className="flex items-center gap-2 text-sm">
          <Checkbox
            checked={keepBackup}
            onCheckedChange={(v) => setKeepBackup(v === true)}
          />
          保留舊 book.dat 為備份（book.dat.bak-*）
        </label>
      </ConfirmDialog>

      {/* 刪除備份確認 */}
      <ConfirmDialog
        open={!!confirmDeleteBackup}
        onOpenChange={(o) => !o && setConfirmDeleteBackup(null)}
        title="確定刪除備份？"
        desc={`將永久刪除「${confirmDeleteBackup}」`}
        confirmText="刪除"
        destructive
        isLoading={deleteBackupMutation.isPending}
        handleConfirm={() =>
          confirmDeleteBackup && deleteBackupMutation.mutate(confirmDeleteBackup)
        }
      />
    </>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <p className="text-xs text-muted-foreground">{label}</p>
      <p className="font-mono text-sm">{value}</p>
    </div>
  );
}
