import { useCallback, useEffect, useRef, useState } from "react";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import {
  FolderSync,
  KeyRound,
  Loader2,
  Network,
  Plug,
  Plus,
  Search,
  ShieldAlert,
  Unplug,
  X,
} from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { normalizeIpcError } from "@/lib/ipc/client";
import {
  base64ToBytes,
  closeSshSession,
  openSftpFromSsh,
  openSshSession,
  resizeSshSession,
  trustSshHostKey,
  writeSshSession,
  type PortForwardInfo,
  type SessionState,
  type SshSessionInfo,
} from "@/lib/ipc/ssh";
import { useAppStore } from "@/stores/useAppStore";
import { HostKeyModal, type HostKeyPrompt } from "./HostKeyModal";
import { PortForwardDrawer } from "./PortForwardDrawer";
import { TerminalBottomBar, type ActiveSshTarget } from "./TerminalBottomBar";
import { formatTerminalCommandPayload } from "./quickCommandUtils";

interface SshWorkbenchProps {
  tabId: string;
  initialConnectionId?: string;
  isActive: boolean;
}

/**
 * SSH 交互终端工作台（`@xterm/xterm` + `russh` 微批流式输出 + ProxyJump + 端口转发 + 一键联动 SFTP）。
 */
export function SshWorkbench({ tabId, initialConnectionId, isActive }: SshWorkbenchProps) {
  const settings = useAppStore((s) => s.settings);
  const connections = useAppStore((s) => s.connections);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const openLinkedSftpTab = useAppStore((s) => s.openLinkedSftpTab);
  const registerTabSession = useAppStore((s) => s.registerTabSession);
  const unregisterTabSession = useAppStore((s) => s.unregisterTabSession);
  const pendingSnippetLoad = useAppStore((s) => s.pendingSnippetLoad);
  const consumePendingSnippet = useAppStore((s) => s.consumePendingSnippet);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const sshConnections = connections.filter((c) => c.kind === "SSH");
  const [selectedConnId, setSelectedConnId] = useState<string>(
    initialConnectionId ?? sshConnections[0]?.id ?? "",
  );
  const [sessionState, setSessionState] = useState<SessionState>("IDLE");
  const [sessionInfo, setSessionInfo] = useState<SshSessionInfo | null>(null);
  const [statusNote, setStatusNote] = useState<string>("");
  const [hostKeyPrompt, setHostKeyPrompt] = useState<HostKeyPrompt | null>(null);

  const [oneTimePromptOpen, setOneTimePromptOpen] = useState(false);
  const [oneTimeSecret, setOneTimeSecret] = useState("");

  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [forwardDrawerOpen, setForwardDrawerOpen] = useState(false);
  const [forwards, setForwards] = useState<PortForwardInfo[]>([]);
  const [openingSftp, setOpeningSftp] = useState(false);

  const termContainerRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const searchRef = useRef<SearchAddon | null>(null);
  const activeSessionIdRef = useRef<string | null>(null);
  const writeChainRef = useRef<Promise<void>>(Promise.resolve());

  const enqueueSessionWrite = useCallback((sessionId: string, data: string) => {
    writeChainRef.current = writeChainRef.current
      .then(() => writeSshSession(sessionId, data))
      .catch(() => {});
  }, []);

  const selectedConn = sshConnections.find((c) => c.id === selectedConnId);
  const isProd = selectedConn?.environmentTag === "PROD";

  const fitAndSyncSize = useCallback(() => {
    requestAnimationFrame(() => {
      const container = termContainerRef.current;
      const fitAddon = fitRef.current;
      const term = termRef.current;
      if (!container || !fitAddon || !term || container.clientWidth === 0 || container.clientHeight === 0) {
        return;
      }
      fitAddon.fit();
      const sid = activeSessionIdRef.current;
      if (sid) {
        void resizeSshSession(sid, term.cols, term.rows).catch(() => {});
      }
    });
  }, []);

  // 初始化 xterm.js 实例与 ResizeObserver 防抖尺寸同步
  useEffect(() => {
    const container = termContainerRef.current;
    if (!container) return;

    const term = new Terminal({
      cursorBlink: true,
      cursorStyle: "block",
      cursorInactiveStyle: "outline",
      scrollback: 10_000,
      fontFamily: settings.editorFontFamily,
      fontSize: settings.editorFontSize,
      lineHeight: 1.18,
      theme: {
        background: "#0f131a",
        foreground: "#e6edf3",
        cursor: "#58a6ff",
        cursorAccent: "#0f131a",
        selectionBackground: "rgba(59, 130, 246, 0.35)",
      },
    });
    const fitAddon = new FitAddon();
    const searchAddon = new SearchAddon();
    term.loadAddon(fitAddon);
    term.loadAddon(searchAddon);
    term.loadAddon(new WebLinksAddon());
    term.open(container);
    fitAddon.fit();

    term.writeln("\x1b[1;34mWeavow Mate SSH Terminal\x1b[0m · 选择连接后点击右上角「连接」开始交互。");

    const dataDisposable = term.onData((data) => {
      const sid = activeSessionIdRef.current;
      if (!sid) return;
      enqueueSessionWrite(sid, data);
    });
    const binaryDisposable = term.onBinary((data) => {
      const sid = activeSessionIdRef.current;
      if (!sid) return;
      enqueueSessionWrite(sid, data);
    });

    let resizeTimer: ReturnType<typeof setTimeout> | null = null;
    const observer = new ResizeObserver(() => {
      if (resizeTimer) clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => {
        if (
          !termContainerRef.current ||
          termContainerRef.current.clientWidth === 0 ||
          termContainerRef.current.clientHeight === 0
        ) {
          return;
        }
        fitAddon.fit();
        const sid = activeSessionIdRef.current;
        if (sid) {
          void resizeSshSession(sid, term.cols, term.rows).catch(() => {});
        }
      }, 60);
    });
    observer.observe(container);

    termRef.current = term;
    fitRef.current = fitAddon;
    searchRef.current = searchAddon;

    return () => {
      if (resizeTimer) clearTimeout(resizeTimer);
      observer.disconnect();
      dataDisposable.dispose();
      binaryDisposable.dispose();
      const sid = activeSessionIdRef.current;
      if (sid) {
        void closeSshSession(sid).catch(() => {});
        activeSessionIdRef.current = null;
      }
      term.dispose();
    };
    // 仅在组件首次挂载时初始化终端实例
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 实时同步字号与字体设置
  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    term.options.fontSize = settings.editorFontSize;
    term.options.fontFamily = settings.editorFontFamily;
    fitAndSyncSize();
  }, [settings.editorFontSize, settings.editorFontFamily, fitAndSyncSize]);

  // 切回当前 SSH 标签或搜索条显隐变化时自动重新适配尺寸并聚焦
  useEffect(() => {
    if (isActive && termRef.current) {
      fitAndSyncSize();
      termRef.current.focus();
    }
  }, [isActive, fitAndSyncSize]);

  useEffect(() => {
    if (isActive) {
      fitAndSyncSize();
    }
  }, [searchOpen, oneTimePromptOpen, isActive, fitAndSyncSize]);

  // 响应全局 SSH 片段载入
  useEffect(() => {
    if (!isActive || !pendingSnippetLoad || pendingSnippetLoad.module !== "SSH") return;
    const sid = activeSessionIdRef.current;
    consumePendingSnippet();
    if (!sid) {
      notify({ tone: "warning", title: "请先建立 SSH 连接后再发送命令" });
      return;
    }
    const payload = formatTerminalCommandPayload(pendingSnippetLoad.content, false);
    if (payload) {
      void writeSshSession(sid, payload).catch((err) => notifyError(err, "发送命令失败"));
      termRef.current?.focus();
    }
  }, [isActive, pendingSnippetLoad, consumePendingSnippet, notify, notifyError]);

  const handleDisconnect = useCallback(async () => {
    const sid = activeSessionIdRef.current;
    if (!sid) return;
    activeSessionIdRef.current = null;
    unregisterTabSession(tabId);
    setSessionInfo(null);
    setForwards([]);
    setSessionState("DISCONNECTED");
    setStatusNote("已主动断开连接");
    await closeSshSession(sid);
    termRef.current?.writeln("\r\n\x1b[33m[已断开 SSH 会话]\x1b[0m");
  }, [tabId, unregisterTabSession]);

  const handleConnect = useCallback(
    async (secretOverride?: string) => {
      if (!selectedConnId) {
        notify({ tone: "warning", title: "请先选择一个 SSH 连接配置" });
        return;
      }
      if (activeSessionIdRef.current) {
        await handleDisconnect();
      }

      const term = termRef.current;
      fitRef.current?.fit();
      const cols = term?.cols ?? 100;
      const rows = term?.rows ?? 30;

      setSessionState("CONNECTING");
      setStatusNote("正在握手与认证...");
      term?.writeln(`\r\n\x1b[90m正在连接 ${selectedConn?.host ?? ""}...\x1b[0m`);

      try {
        const info = await openSshSession({
          connectionId: selectedConnId,
          cols,
          rows,
          oneTimeSecret: secretOverride || undefined,
          onOutput: (chunk) => {
            if (chunk.kind === "DATA" && chunk.dataBase64) {
              termRef.current?.write(base64ToBytes(chunk.dataBase64));
            } else if (chunk.kind === "STATE" && chunk.state) {
              setSessionState(chunk.state);
              if (chunk.message) {
                setStatusNote(chunk.message);
                termRef.current?.writeln(`\r\n\x1b[33m[${chunk.message}]\x1b[0m`);
              }
              if (chunk.state === "DISCONNECTED") {
                activeSessionIdRef.current = null;
                unregisterTabSession(tabId);
                setSessionInfo(null);
                setForwards([]);
              }
            }
          },
        });

        activeSessionIdRef.current = info.sessionId;
        registerTabSession(tabId, "SSH", info.sessionId, {
          label: `${info.connectionName} (${info.username}@${info.host})`,
          environmentTag: info.environmentTag,
        });
        setSessionInfo(info);
        setSessionState("CONNECTED");
        setStatusNote(`已连接 ${info.username}@${info.host}:${info.port}`);
        setOneTimePromptOpen(false);
        setOneTimeSecret("");
        term?.clear();
        term?.focus();
        fitAndSyncSize();
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (
          normalized.code === "WA_SSH_HOST_KEY_UNTRUSTED" ||
          normalized.code === "WA_SSH_HOST_KEY_CHANGED"
        ) {
          const d = normalized.details ?? {};
          setSessionState("VERIFYING_HOST_KEY");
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

        setSessionState("ERROR");
        setStatusNote(normalized.message);
        term?.writeln(`\r\n\x1b[31m[连接失败] ${normalized.message}\x1b[0m`);
        if (normalized.code === "WA_SSH_AUTH_FAILED") {
          setOneTimePromptOpen(true);
        }
        notifyError(normalized, "SSH 连接失败");
      }
    },
    [
      selectedConnId,
      selectedConn?.host,
      selectedConn?.port,
      handleDisconnect,
      notify,
      notifyError,
      registerTabSession,
      unregisterTabSession,
      tabId,
      fitAndSyncSize,
    ],
  );

  // 若通过点击侧栏连接新建该标签，自动尝试发起连接
  useEffect(() => {
    if (initialConnectionId) {
      setSelectedConnId(initialConnectionId);
      void handleConnect();
    }
    // 仅在首次挂载且带入 initialConnectionId 时触发
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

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
      await handleConnect(oneTimeSecret || undefined);
    } catch (err) {
      notifyError(err, "写入主机指纹失败");
    }
  };

  const handleDispatchPayload = useCallback(
    async (targets: ActiveSshTarget[], payload: string, summaryLabel?: string) => {
      if (targets.length === 0 || !payload) return;
      const results = await Promise.allSettled(
        targets.map((target) => writeSshSession(target.sessionId, payload)),
      );
      const failedCount = results.filter((r) => r.status === "rejected").length;
      if (failedCount > 0) {
        notify({
          tone: "warning",
          title: `命令发送部分失败（成功 ${targets.length - failedCount}/${targets.length}）`,
          detail: "请检查目标 SSH 会话连接状态",
        });
        return;
      }
      if (targets.length > 1) {
        notify({
          tone: "info",
          title: summaryLabel
            ? `已将快捷命令「${summaryLabel}」同步发送至 ${targets.length} 个 SSH 终端`
            : `已同步发送至 ${targets.length} 个 SSH 终端`,
        });
      }
    },
    [notify],
  );

  const handleOpenLinkedSftp = async () => {
    if (!sessionInfo) return;
    setOpeningSftp(true);
    try {
      const sftpInfo = await openSftpFromSsh(sessionInfo.sessionId);
      openLinkedSftpTab(sftpInfo);
      notify({
        tone: "success",
        title: "已复用当前 SSH 会话打开联动 SFTP",
        detail: `主目录：${sftpInfo.homeDir}`,
      });
    } catch (err) {
      notifyError(err, "开启联动 SFTP 失败");
    } finally {
      setOpeningSftp(false);
    }
  };

  return (
    <main
      className="flex min-w-0 flex-1 flex-col overflow-hidden"
      style={{ backgroundColor: "var(--wa-bg)" }}
    >
      {isProd && (
        <div className="flex shrink-0 items-center gap-2 border-b border-rose-500/40 bg-rose-500/15 px-3 py-1 text-xs text-rose-700 dark:text-rose-200">
          <ShieldAlert className="h-3.5 w-3.5 text-rose-500" />
          <span>
            当前为 <strong>PROD 生产服务器</strong> 终端，请谨慎执行系统变更命令
          </span>
        </div>
      )}

      {/* 顶部控制栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={selectedConnId}
            disabled={sessionState === "CONNECTED" || sessionState === "CONNECTING"}
            onChange={(e) => setSelectedConnId(e.target.value)}
            className="max-w-[240px] rounded-md border px-2 py-1 text-xs outline-none disabled:opacity-60"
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
            className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
            title="新建 SSH 连接"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>

          {sessionState === "CONNECTED" ? (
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
              disabled={sessionState === "CONNECTING" || !selectedConnId}
              onClick={() => void handleConnect()}
              className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {sessionState === "CONNECTING" ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Plug className="h-3.5 w-3.5" />
              )}
              连接
            </button>
          )}

          {selectedConn && <EnvironmentBadge tag={selectedConn.environmentTag} />}
          {statusNote && (
            <span className="max-w-[260px] truncate text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              {statusNote}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setSearchOpen((v) => !v)}
            className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <Search className="h-3.5 w-3.5" />
            搜索
          </button>

          <button
            type="button"
            disabled={!sessionInfo}
            onClick={() => setForwardDrawerOpen((v) => !v)}
            className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80 disabled:opacity-40"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <Network className="h-3.5 w-3.5 text-blue-500" />
            端口转发{forwards.length > 0 ? ` (${forwards.length})` : ""}
          </button>

          <button
            type="button"
            disabled={!sessionInfo || openingSftp}
            onClick={() => void handleOpenLinkedSftp()}
            className="inline-flex items-center gap-1 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-2.5 py-1 font-medium text-emerald-700 hover:bg-emerald-500/20 disabled:opacity-40 dark:text-emerald-300"
          >
            {openingSftp ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <FolderSync className="h-3.5 w-3.5" />
            )}
            打开联动 SFTP
          </button>
        </div>
      </div>

      {/* 临时密码/口令输入条（当 Keychain 未存密码或认证失败时弹出） */}
      {oneTimePromptOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b bg-amber-500/10 px-3 py-2 text-xs"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <KeyRound className="h-3.5 w-3.5 text-amber-500" />
          <span>临时输入密码或私钥口令（不写入本地磁盘）：</span>
          <input
            type="password"
            value={oneTimeSecret}
            onChange={(e) => setOneTimeSecret(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleConnect(oneTimeSecret);
            }}
            placeholder="输入后回车重连"
            className="w-56 rounded border px-2 py-1 outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
          <button
            type="button"
            onClick={() => void handleConnect(oneTimeSecret)}
            className="rounded bg-blue-600 px-2.5 py-1 font-medium text-white"
          >
            重连
          </button>
          <button
            type="button"
            onClick={() => setOneTimePromptOpen(false)}
            className="ml-auto rounded p-1 opacity-70 hover:opacity-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* 终端内搜索条 */}
      {searchOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b px-3 py-1.5 text-xs"
          style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
        >
          <Search className="h-3.5 w-3.5 opacity-60" />
          <input
            autoFocus
            value={searchQuery}
            onChange={(e) => {
              setSearchQuery(e.target.value);
              if (e.target.value) searchRef.current?.findNext(e.target.value);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                if (e.shiftKey) searchRef.current?.findPrevious(searchQuery);
                else searchRef.current?.findNext(searchQuery);
              } else if (e.key === "Escape") {
                setSearchOpen(false);
              }
            }}
            placeholder="在终端历史中搜索..."
            className="w-64 rounded border px-2 py-0.5 outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
          <button
            type="button"
            onClick={() => searchRef.current?.findPrevious(searchQuery)}
            className="rounded border px-2 py-0.5"
            style={{ borderColor: "var(--wa-border)" }}
          >
            上一个
          </button>
          <button
            type="button"
            onClick={() => searchRef.current?.findNext(searchQuery)}
            className="rounded border px-2 py-0.5"
            style={{ borderColor: "var(--wa-border)" }}
          >
            下一个
          </button>
          <button
            type="button"
            onClick={() => setSearchOpen(false)}
            className="ml-auto rounded p-0.5 opacity-70 hover:opacity-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* 主终端画布 + 底部 Quick Commands / Batch Input 栏 + 可选端口转发抽屉 */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          {/* 外层承载固定像素内边距（底部留足 24px 呼吸空间），点击边距区域也自动聚焦终端 */}
          <div
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) {
                termRef.current?.focus();
              }
            }}
            className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-[#0f131a]"
            style={{ padding: "10px 12px 24px 12px" }}
          >
            <div ref={termContainerRef} className="h-full w-full overflow-hidden" />
          </div>
          <TerminalBottomBar
            tabId={tabId}
            currentSessionId={sessionInfo?.sessionId ?? null}
            currentSessionLabel={
              sessionInfo
                ? `${sessionInfo.connectionName} (${sessionInfo.username}@${sessionInfo.host})`
                : undefined
            }
            currentEnvironmentTag={sessionInfo?.environmentTag ?? selectedConn?.environmentTag}
            onDispatchPayload={handleDispatchPayload}
            onFocusTerminal={() => termRef.current?.focus()}
            onLayoutChange={fitAndSyncSize}
          />
        </div>
        <PortForwardDrawer
          open={forwardDrawerOpen}
          sessionId={sessionInfo?.sessionId ?? null}
          forwards={forwards}
          onChangeForwards={setForwards}
          onClose={() => setForwardDrawerOpen(false)}
        />
      </div>

      <HostKeyModal
        prompt={hostKeyPrompt}
        onCancel={() => {
          setHostKeyPrompt(null);
          setSessionState("DISCONNECTED");
          setStatusNote("用户拒绝了未信任的主机指纹");
        }}
        onTrust={(persist) => void handleTrustHostKey(persist)}
      />
    </main>
  );
}
