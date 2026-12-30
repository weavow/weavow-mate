import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowUp,
  Download,
  Edit3,
  File,
  FileCode2,
  Folder,
  FolderPlus,
  Home,
  Link2,
  Loader2,
  Pause,
  Play,
  Plug,
  Plus,
  RefreshCw,
  Search,
  ShieldAlert,
  Trash2,
  Unplug,
  Upload,
  X,
} from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { normalizeIpcError, pickOpenFilePath, pickSaveFilePath } from "@/lib/ipc/client";
import {
  closeSftpSession,
  controlSftpTransfer,
  listSftpDir,
  mutateSftpFs,
  openSftpStandalone,
  readSftpTextFile,
  startSftpTransfer,
  trustSshHostKey,
  writeSftpTextFile,
  type SftpEntry,
  type SftpSessionInfo,
  type TransferProgress,
} from "@/lib/ipc/ssh";
import { HostKeyModal, type HostKeyPrompt } from "@/modules/ssh/HostKeyModal";
import { useAppStore } from "@/stores/useAppStore";
import { RemoteTextEditorModal } from "./RemoteTextEditorModal";

interface SftpWorkbenchProps {
  tabId: string;
  initialConnectionId?: string;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GiB`;
}

function parentPosixPath(path: string): string {
  const clean = path.replace(/\/+$/, "");
  if (!clean || clean === "/") return "/";
  const idx = clean.lastIndexOf("/");
  return idx <= 0 ? "/" : clean.slice(0, idx);
}

/**
 * SFTP 远程文件管理器工作台（支持独立连接与 SSH 会话一键复用、目录操作、快捷编辑与分块传输队列）。
 */
export function SftpWorkbench({ tabId, initialConnectionId }: SftpWorkbenchProps) {
  const editorFontSize = useAppStore((s) => s.settings.editorFontSize);
  const connections = useAppStore((s) => s.connections);
  const linkedInit = useAppStore((s) => s.linkedSftpInit[tabId]);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const registerTabSession = useAppStore((s) => s.registerTabSession);
  const unregisterTabSession = useAppStore((s) => s.unregisterTabSession);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const sshConnections = connections.filter((c) => c.kind === "SSH");
  const [selectedConnId, setSelectedConnId] = useState<string>(
    linkedInit?.connectionId ?? initialConnectionId ?? sshConnections[0]?.id ?? "",
  );
  const [session, setSession] = useState<SftpSessionInfo | null>(linkedInit ?? null);
  const [connecting, setConnecting] = useState(false);
  const [loadingDir, setLoadingDir] = useState(false);

  const [currentPath, setCurrentPath] = useState(linkedInit?.homeDir ?? "/");
  const [pathInput, setPathInput] = useState(linkedInit?.homeDir ?? "/");
  const [entries, setEntries] = useState<SftpEntry[]>([]);
  const [filterText, setFilterText] = useState("");
  const [hostKeyPrompt, setHostKeyPrompt] = useState<HostKeyPrompt | null>(null);

  const [newFolderOpen, setNewFolderOpen] = useState(false);
  const [newFolderName, setNewFolderName] = useState("");
  const [renamingEntry, setRenamingEntry] = useState<SftpEntry | null>(null);
  const [renameDraft, setRenameDraft] = useState("");

  const [editingFile, setEditingFile] = useState<{ path: string; content: string } | null>(null);
  const [savingRemoteFile, setSavingRemoteFile] = useState(false);

  const [transfers, setTransfers] = useState<Record<string, TransferProgress>>({});
  const sessionIdRef = useRef<string | null>(linkedInit?.sftpSessionId ?? null);

  const selectedConn = sshConnections.find((c) => c.id === selectedConnId);
  const isProd =
    session?.environmentTag === "PROD" || selectedConn?.environmentTag === "PROD";

  const refreshDir = useCallback(
    async (sid: string, targetPath: string) => {
      setLoadingDir(true);
      try {
        const res = await listSftpDir(sid, targetPath);
        setCurrentPath(res.currentPath);
        setPathInput(res.currentPath);
        setEntries(res.entries);
      } catch (err) {
        notifyError(err, "加载远端目录失败");
      } finally {
        setLoadingDir(false);
      }
    },
    [notifyError],
  );

  // 若由活跃 SSH 联动打开，挂载时立即加载远端主目录
  useEffect(() => {
    if (linkedInit) {
      sessionIdRef.current = linkedInit.sftpSessionId;
      setSession(linkedInit);
      void refreshDir(linkedInit.sftpSessionId, linkedInit.homeDir);
    }
    return () => {
      const sid = sessionIdRef.current;
      if (sid) {
        void closeSftpSession(sid).catch(() => {});
        sessionIdRef.current = null;
      }
    };
    // 仅在首次挂载时执行初始化与卸载清理
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleConnect = async () => {
    if (!selectedConnId) {
      notify({ tone: "warning", title: "请先选择一台 SSH 主机配置" });
      return;
    }
    setConnecting(true);
    try {
      const info = await openSftpStandalone(selectedConnId);
      sessionIdRef.current = info.sftpSessionId;
      registerTabSession(tabId, "SFTP", info.sftpSessionId);
      setSession(info);
      await refreshDir(info.sftpSessionId, info.homeDir);
      notify({ tone: "success", title: `已连接 SFTP：${info.connectionName}` });
    } catch (err) {
      const normalized = normalizeIpcError(err);
      if (
        normalized.code === "WA_SSH_HOST_KEY_UNTRUSTED" ||
        normalized.code === "WA_SSH_HOST_KEY_CHANGED"
      ) {
        const d = normalized.details ?? {};
        setHostKeyPrompt({
          changed: normalized.code === "WA_SSH_HOST_KEY_CHANGED",
          host: String(d.host ?? selectedConn?.host ?? ""),
          port: Number(d.port ?? selectedConn?.port ?? 22),
          algorithm: String(d.algorithm ?? "unknown"),
          fingerprintSha256: String(d.fingerprintSha256 ?? ""),
          expectedFingerprint:
            typeof d.expectedFingerprint === "string" ? d.expectedFingerprint : undefined,
        });
        return;
      }
      notifyError(normalized, "连接 SFTP 失败");
    } finally {
      setConnecting(false);
    }
  };

  const handleDisconnect = async () => {
    const sid = sessionIdRef.current;
    if (!sid) return;
    sessionIdRef.current = null;
    unregisterTabSession(tabId);
    setSession(null);
    setEntries([]);
    await closeSftpSession(sid);
    notify({ tone: "info", title: "已断开 SFTP 会话" });
  };

  const handleTrustHostKey = async (persist: boolean) => {
    if (!hostKeyPrompt) return;
    const pending = hostKeyPrompt;
    setHostKeyPrompt(null);
    try {
      await trustSshHostKey({
        host: pending.host,
        port: pending.port,
        algorithm: pending.algorithm,
        fingerprintSha256: pending.fingerprintSha256,
        persist,
      });
      await handleConnect();
    } catch (err) {
      notifyError(err, "保存主机指纹失败");
    }
  };

  const upsertTransferProgress = useCallback((p: TransferProgress) => {
    setTransfers((prev) => ({ ...prev, [p.taskId]: p }));
  }, []);

  const handleUpload = async () => {
    if (!session) return;
    const localPath = await pickOpenFilePath();
    if (!localPath) return;
    const fileName = localPath.split(/[\\/]/).pop() ?? "upload.bin";
    const remotePath =
      currentPath === "/" ? `/${fileName}` : `${currentPath.replace(/\/+$/, "")}/${fileName}`;
    try {
      await startSftpTransfer({
        sftpSessionId: session.sftpSessionId,
        direction: "UPLOAD",
        localPath,
        remotePath,
        onProgress: (p) => {
          upsertTransferProgress(p);
          if (p.state === "COMPLETED") {
            void refreshDir(session.sftpSessionId, currentPath);
          }
        },
      });
    } catch (err) {
      notifyError(err, "启动上传任务失败");
    }
  };

  const handleDownload = async (entry: SftpEntry) => {
    if (!session) return;
    const localPath = await pickSaveFilePath(entry.name, "所有文件", ["*"]);
    if (!localPath) return;
    try {
      await startSftpTransfer({
        sftpSessionId: session.sftpSessionId,
        direction: "DOWNLOAD",
        localPath,
        remotePath: entry.path,
        onProgress: upsertTransferProgress,
      });
    } catch (err) {
      notifyError(err, "启动下载任务失败");
    }
  };

  const handleQuickEdit = async (entry: SftpEntry) => {
    if (!session) return;
    try {
      const file = await readSftpTextFile(session.sftpSessionId, entry.path);
      setEditingFile({ path: file.path, content: file.content });
    } catch (err) {
      notifyError(err, "无法打开远端文本文件");
    }
  };

  const handleSaveRemoteText = async (path: string, content: string) => {
    if (!session) return;
    setSavingRemoteFile(true);
    try {
      await writeSftpTextFile(session.sftpSessionId, path, content);
      setEditingFile({ path, content });
      notify({ tone: "success", title: "远端文件已保存" });
      await refreshDir(session.sftpSessionId, currentPath);
    } catch (err) {
      notifyError(err, "保存远端文件失败");
    } finally {
      setSavingRemoteFile(false);
    }
  };

  const handleCreateFolder = async () => {
    if (!session || !newFolderName.trim()) return;
    const clean = newFolderName.trim().replace(/^\/+/, "");
    const target = currentPath === "/" ? `/${clean}` : `${currentPath.replace(/\/+$/, "")}/${clean}`;
    try {
      await mutateSftpFs(session.sftpSessionId, { op: "MKDIR", path: target });
      setNewFolderName("");
      setNewFolderOpen(false);
      await refreshDir(session.sftpSessionId, currentPath);
      notify({ tone: "success", title: `目录“${clean}”已创建` });
    } catch (err) {
      notifyError(err, "新建远端目录失败");
    }
  };

  const handleConfirmRename = async () => {
    if (!session || !renamingEntry || !renameDraft.trim()) return;
    const parent = parentPosixPath(renamingEntry.path);
    const nextPath =
      parent === "/"
        ? `/${renameDraft.trim()}`
        : `${parent.replace(/\/+$/, "")}/${renameDraft.trim()}`;
    try {
      await mutateSftpFs(session.sftpSessionId, {
        op: "RENAME",
        oldPath: renamingEntry.path,
        newPath: nextPath,
      });
      setRenamingEntry(null);
      await refreshDir(session.sftpSessionId, currentPath);
      notify({ tone: "success", title: "重命名成功" });
    } catch (err) {
      notifyError(err, "重命名失败");
    }
  };

  const handleDelete = async (entry: SftpEntry) => {
    if (!session) return;
    try {
      await mutateSftpFs(session.sftpSessionId, {
        op: "DELETE",
        path: entry.path,
        isDir: entry.isDir,
      });
      await refreshDir(session.sftpSessionId, currentPath);
      notify({ tone: "info", title: `已删除 ${entry.name}` });
    } catch (err) {
      notifyError(err, "删除远端项失败");
    }
  };

  const filteredEntries = useMemo(() => {
    const kw = filterText.trim().toLowerCase();
    if (!kw) return entries;
    return entries.filter((e) => e.name.toLowerCase().includes(kw));
  }, [entries, filterText]);

  const transferList = Object.values(transfers).reverse();

  return (
    <main
      className="flex min-w-0 flex-1 flex-col overflow-hidden"
      style={{ backgroundColor: "var(--wa-bg)" }}
    >
      {isProd && (
        <div className="flex shrink-0 items-center gap-2 border-b border-rose-500/40 bg-rose-500/15 px-3 py-1 text-xs text-rose-700 dark:text-rose-200">
          <ShieldAlert className="h-3.5 w-3.5 text-rose-500" />
          <span>
            当前 SFTP 连接位于 <strong>PROD 生产主机</strong>，覆盖或删除远端文件前请务必核对路径
          </span>
        </div>
      )}

      {/* 连接控制栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={selectedConnId}
            disabled={Boolean(session) || connecting}
            onChange={(e) => setSelectedConnId(e.target.value)}
            className="max-w-[240px] rounded-md border px-2 py-1 outline-none disabled:opacity-60"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            <option value="">选择 SSH 主机配置...</option>
            {sshConnections.map((c) => (
              <option key={c.id} value={c.id}>
                [{c.environmentTag}] {c.name} ({c.host}:{c.port})
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={() => openConnectionModal({ defaultKind: "SSH" })}
            className="rounded-md border p-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
            title="新建 SSH/SFTP 连接"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>

          {session ? (
            <button
              type="button"
              onClick={() => void handleDisconnect()}
              className="inline-flex items-center gap-1 rounded-md bg-rose-600 px-2.5 py-1 font-medium text-white hover:bg-rose-500"
            >
              <Unplug className="h-3.5 w-3.5" />
              断开
            </button>
          ) : (
            <button
              type="button"
              disabled={connecting || !selectedConnId}
              onClick={() => void handleConnect()}
              className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {connecting ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Plug className="h-3.5 w-3.5" />
              )}
              连接 SFTP
            </button>
          )}

          {session?.linkedSshSessionId && (
            <span className="inline-flex items-center gap-1 rounded bg-emerald-500/15 px-2 py-0.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
              <Link2 className="h-3 w-3" />
              复用 SSH 会话
            </span>
          )}
          {selectedConn && <EnvironmentBadge tag={selectedConn.environmentTag} />}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={!session}
            onClick={() => setNewFolderOpen((v) => !v)}
            className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80 disabled:opacity-40"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <FolderPlus className="h-3.5 w-3.5" />
            新建目录
          </button>
          <button
            type="button"
            disabled={!session}
            onClick={() => void handleUpload()}
            className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
          >
            <Upload className="h-3.5 w-3.5" />
            上传文件
          </button>
        </div>
      </div>

      {/* 路径导航条 */}
      {session && (
        <div
          className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-1.5 text-xs"
          style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
        >
          <button
            type="button"
            onClick={() => void refreshDir(session.sftpSessionId, parentPosixPath(currentPath))}
            className="rounded border p-1 hover:opacity-80"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            title="上级目录"
          >
            <ArrowUp className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void refreshDir(session.sftpSessionId, session.homeDir)}
            className="rounded border p-1 hover:opacity-80"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            title="主目录"
          >
            <Home className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void refreshDir(session.sftpSessionId, currentPath)}
            className="rounded border p-1 hover:opacity-80"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            title="刷新"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loadingDir ? "animate-spin" : ""}`} />
          </button>

          <input
            value={pathInput}
            onChange={(e) => setPathInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void refreshDir(session.sftpSessionId, pathInput);
            }}
            className="font-mono-code min-w-[200px] flex-1 rounded-md border px-2.5 py-1 outline-none focus:ring-2 focus:ring-blue-500/40"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />

          <div
            className="flex w-44 items-center gap-1 rounded-md border px-2 py-1"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <Search className="h-3.5 w-3.5 opacity-50" />
            <input
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
              placeholder="过滤当前目录..."
              className="w-full bg-transparent text-xs outline-none"
            />
          </div>
        </div>
      )}

      {/* 新建目录或重命名内联输入条 */}
      {session && newFolderOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b px-3 py-2 text-xs"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <span>在 {currentPath} 下新建目录：</span>
          <input
            autoFocus
            value={newFolderName}
            onChange={(e) => setNewFolderName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleCreateFolder();
            }}
            className="font-mono-code w-56 rounded border px-2 py-1 outline-none"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
          <button
            type="button"
            onClick={() => void handleCreateFolder()}
            className="rounded bg-blue-600 px-2.5 py-1 font-medium text-white"
          >
            确认创建
          </button>
          <button
            type="button"
            onClick={() => setNewFolderOpen(false)}
            className="rounded p-1 opacity-70"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {session && renamingEntry && (
        <div
          className="flex shrink-0 items-center gap-2 border-b px-3 py-2 text-xs"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <span>重命名 {renamingEntry.name} 为：</span>
          <input
            autoFocus
            value={renameDraft}
            onChange={(e) => setRenameDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleConfirmRename();
            }}
            className="font-mono-code w-64 rounded border px-2 py-1 outline-none"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
          <button
            type="button"
            onClick={() => void handleConfirmRename()}
            className="rounded bg-blue-600 px-2.5 py-1 font-medium text-white"
          >
            确定
          </button>
          <button
            type="button"
            onClick={() => setRenamingEntry(null)}
            className="rounded p-1 opacity-70"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* 文件列表表格 */}
      <div className="min-h-0 flex-1 overflow-auto" style={{ backgroundColor: "var(--wa-surface)" }}>
        {!session ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-xs opacity-65">
            <p>选择一台 SSH 主机并点击「连接 SFTP」，或从已打开的 SSH 终端点击「打开联动 SFTP」。</p>
          </div>
        ) : (
          <table
            className="w-full border-collapse text-left"
            style={{ fontSize: `${editorFontSize}px` }}
          >
            <thead className="sticky top-0 z-10" style={{ backgroundColor: "var(--wa-surface-muted)" }}>
              <tr className="border-b text-[11px] opacity-75" style={{ borderColor: "var(--wa-border)" }}>
                <th className="px-3 py-2 font-medium">名称</th>
                <th className="w-28 px-3 py-2 font-medium">大小</th>
                <th className="w-24 px-3 py-2 font-medium">权限</th>
                <th className="w-44 px-3 py-2 font-medium">修改时间</th>
                <th className="w-44 px-3 py-2 text-right font-medium">操作</th>
              </tr>
            </thead>
            <tbody>
              {filteredEntries.map((entry) => (
                <tr
                  key={entry.path}
                  onDoubleClick={() => {
                    if (entry.isDir) {
                      void refreshDir(session.sftpSessionId, entry.path);
                    } else {
                      void handleQuickEdit(entry);
                    }
                  }}
                  className="group border-b transition hover:bg-blue-500/[0.05]"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  <td className="font-mono-code px-3 py-1.5">
                    <div className="flex items-center gap-2">
                      {entry.isDir ? (
                        <Folder className="h-4 w-4 shrink-0 text-amber-500" />
                      ) : (
                        <File className="h-4 w-4 shrink-0 opacity-65" />
                      )}
                      <button
                        type="button"
                        onClick={() => {
                          if (entry.isDir) void refreshDir(session.sftpSessionId, entry.path);
                        }}
                        className={`truncate text-left ${entry.isDir ? "font-medium hover:underline" : ""}`}
                      >
                        {entry.name}
                      </button>
                      {entry.symlinkTarget && (
                        <span className="truncate text-[11px] opacity-55">
                          → {entry.symlinkTarget}
                        </span>
                      )}
                    </div>
                  </td>
                  <td className="font-mono-code px-3 py-1.5 opacity-75">
                    {entry.isDir ? "—" : formatBytes(entry.size)}
                  </td>
                  <td className="font-mono-code px-3 py-1.5 opacity-75">
                    {entry.permissionsOctal}
                  </td>
                  <td className="font-mono-code px-3 py-1.5 text-[11px] opacity-70">
                    {entry.modifiedMs ? new Date(entry.modifiedMs).toLocaleString() : "—"}
                  </td>
                  <td className="px-3 py-1.5 text-right">
                    <div className="inline-flex items-center gap-1 opacity-75 group-hover:opacity-100">
                      {!entry.isDir && (
                        <>
                          <button
                            type="button"
                            onClick={() => void handleDownload(entry)}
                            title="下载到本地"
                            className="rounded p-1 hover:bg-blue-500/15"
                          >
                            <Download className="h-3.5 w-3.5 text-blue-500" />
                          </button>
                          <button
                            type="button"
                            onClick={() => void handleQuickEdit(entry)}
                            title="快捷查看/编辑文本（≤ 2 MiB）"
                            className="rounded p-1 hover:bg-blue-500/15"
                          >
                            <FileCode2 className="h-3.5 w-3.5 text-emerald-500" />
                          </button>
                        </>
                      )}
                      <button
                        type="button"
                        onClick={() => {
                          setRenamingEntry(entry);
                          setRenameDraft(entry.name);
                        }}
                        title="重命名"
                        className="rounded p-1 hover:bg-black/10 dark:hover:bg-white/10"
                      >
                        <Edit3 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDelete(entry)}
                        title="删除"
                        className="rounded p-1 text-rose-500 hover:bg-rose-500/15"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
              {filteredEntries.length === 0 && !loadingDir && (
                <tr>
                  <td colSpan={5} className="py-10 text-center text-xs opacity-60">
                    当前目录为空
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        )}
      </div>

      {/* 底部实时传输队列面板 */}
      {transferList.length > 0 && (
        <div
          className="max-h-44 shrink-0 overflow-y-auto border-t px-3 py-2 text-xs"
          style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
        >
          <div className="mb-1.5 font-semibold">传输任务队列（{transferList.length}）</div>
          <div className="space-y-1.5">
            {transferList.map((task) => {
              const pct =
                task.totalBytes > 0
                  ? Math.min(100, Math.round((task.bytesTransferred / task.totalBytes) * 100))
                  : task.state === "COMPLETED"
                    ? 100
                    : 0;
              return (
                <div
                  key={task.taskId}
                  className="rounded-lg border px-2.5 py-1.5"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                >
                  <div className="flex items-center justify-between gap-2 text-[11px]">
                    <span className="font-mono-code truncate font-medium">
                      {task.direction === "UPLOAD" ? "↑ 上传" : "↓ 下载"} · {task.remotePath}
                    </span>
                    <div className="flex shrink-0 items-center gap-2">
                      <span className="font-mono-code opacity-75">
                        {formatBytes(task.bytesTransferred)} / {formatBytes(task.totalBytes)} ({pct}%)
                        {task.speedBytesPerSec > 0 ? ` · ${formatBytes(task.speedBytesPerSec)}/s` : ""}
                      </span>
                      <span className="font-semibold">{task.state}</span>
                      {task.state === "RUNNING" && (
                        <button
                          type="button"
                          onClick={() => void controlSftpTransfer(task.taskId, "PAUSE")}
                          title="暂停"
                          className="rounded border p-0.5"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <Pause className="h-3 w-3" />
                        </button>
                      )}
                      {task.state === "PAUSED" && (
                        <button
                          type="button"
                          onClick={() => void controlSftpTransfer(task.taskId, "RESUME")}
                          title="继续"
                          className="rounded border p-0.5"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <Play className="h-3 w-3" />
                        </button>
                      )}
                      {(task.state === "QUEUED" ||
                        task.state === "RUNNING" ||
                        task.state === "PAUSED") && (
                        <button
                          type="button"
                          onClick={() => void controlSftpTransfer(task.taskId, "CANCEL")}
                          title="取消"
                          className="rounded border p-0.5 text-rose-500"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <X className="h-3 w-3" />
                        </button>
                      )}
                    </div>
                  </div>
                  <div className="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-black/10 dark:bg-white/10">
                    <div
                      className={`h-full transition-all ${
                        task.state === "FAILED"
                          ? "bg-rose-500"
                          : task.state === "COMPLETED"
                            ? "bg-emerald-500"
                            : "bg-blue-500"
                      }`}
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                  {task.errorMessage && (
                    <div className="mt-1 text-[10px] text-rose-500">{task.errorMessage}</div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      <RemoteTextEditorModal
        file={editingFile}
        saving={savingRemoteFile}
        onSave={handleSaveRemoteText}
        onClose={() => setEditingFile(null)}
      />

      <HostKeyModal
        prompt={hostKeyPrompt}
        onCancel={() => setHostKeyPrompt(null)}
        onTrust={(persist) => void handleTrustHostKey(persist)}
      />
    </main>
  );
}
