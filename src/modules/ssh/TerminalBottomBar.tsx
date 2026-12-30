import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlignLeft,
  ChevronDown,
  ChevronUp,
  CornerDownLeft,
  History,
  Layers,
  Play,
  Send,
  ShieldAlert,
  Terminal,
  Trash2,
  Zap,
} from "lucide-react";
import type { EnvironmentTag } from "@/lib/ipc/types";
import { useAppStore } from "@/stores/useAppStore";
import { QuickCommandsPopover } from "./QuickCommandsPopover";
import {
  formatTerminalCommandPayload,
  parseSshQuickCommands,
  type SshQuickCommand,
} from "./quickCommandUtils";

export interface ActiveSshTarget {
  tabId: string;
  sessionId: string;
  label: string;
  environmentTag?: EnvironmentTag;
}

interface TerminalBottomBarProps {
  tabId: string;
  currentSessionId: string | null;
  currentSessionLabel?: string;
  currentEnvironmentTag?: EnvironmentTag;
  onDispatchPayload: (
    targets: ActiveSshTarget[],
    payload: string,
    summaryLabel?: string,
  ) => Promise<void>;
  onFocusTerminal: () => void;
  onLayoutChange?: () => void;
}

/**
 * 参考 electerm 设计的终端底部栏：集成置顶 Quick Commands 快捷条与 Batch Input 批量输入/多终端同步发送。
 */
export function TerminalBottomBar({
  tabId,
  currentSessionId,
  currentSessionLabel,
  currentEnvironmentTag,
  onDispatchPayload,
  onFocusTerminal,
  onLayoutChange,
}: TerminalBottomBarProps) {
  const snippets = useAppStore((s) => s.snippets);
  const tabSessions = useAppStore((s) => s.tabSessions);
  const tabs = useAppStore((s) => s.workspace.tabs);
  const batchHistory = useAppStore((s) => s.sshBatchHistory);
  const pushBatchHistory = useAppStore((s) => s.pushSshBatchHistory);
  const clearBatchHistory = useAppStore((s) => s.clearSshBatchHistory);

  const [quickOpen, setQuickOpen] = useState(false);
  const [pinnedBarOpen, setPinnedBarOpen] = useState(true);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [targetsPopoverOpen, setTargetsPopoverOpen] = useState(false);

  const [batchText, setBatchText] = useState("");
  const [multiLine, setMultiLine] = useState(false);
  const [broadcastAll, setBroadcastAll] = useState(false);
  const [autoEnter, setAutoEnter] = useState(true);
  const [historyCursor, setHistoryCursor] = useState(-1);

  const barRootRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  const quickCommands = useMemo(() => parseSshQuickCommands(snippets), [snippets]);
  const pinnedCommands = useMemo(
    () => quickCommands.filter((c) => c.pinned),
    [quickCommands],
  );

  // 计算所有已连接的 SSH 会话列表（供 electerm 风格“同步至全部 SSH 标签”广播使用）
  const activeSshTargets = useMemo<ActiveSshTarget[]>(() => {
    const tabTitleMap = new Map(tabs.map((t) => [t.id, t]));
    const list: ActiveSshTarget[] = [];
    for (const [tid, sess] of Object.entries(tabSessions)) {
      if (sess.kind !== "SSH") continue;
      const tab = tabTitleMap.get(tid);
      list.push({
        tabId: tid,
        sessionId: sess.sessionId,
        label: sess.label ?? tab?.title ?? tid,
        environmentTag: sess.environmentTag ?? tab?.environmentTag,
      });
    }
    return list;
  }, [tabSessions, tabs]);

  const effectiveTargets = useMemo<ActiveSshTarget[]>(() => {
    if (broadcastAll) {
      return activeSshTargets;
    }
    if (!currentSessionId) {
      return [];
    }
    return [
      {
        tabId,
        sessionId: currentSessionId,
        label: currentSessionLabel ?? "当前终端",
        environmentTag: currentEnvironmentTag,
      },
    ];
  }, [
    broadcastAll,
    activeSshTargets,
    currentSessionId,
    tabId,
    currentSessionLabel,
    currentEnvironmentTag,
  ]);

  const hasProdBroadcast =
    broadcastAll && effectiveTargets.some((t) => t.environmentTag === "PROD");
  const canDispatch = effectiveTargets.length > 0;
  const targetSummary = broadcastAll
    ? `同步发送至全部 SSH（${effectiveTargets.length}）`
    : canDispatch
      ? "仅当前终端"
      : "当前未连接";

  // 底部栏高度变化（切换多行或折叠置顶快捷条）后通知终端重新 fit
  useEffect(() => {
    onLayoutChange?.();
  }, [multiLine, pinnedBarOpen, pinnedCommands.length, onLayoutChange]);

  // 点击组件外区域自动关闭弹出的 Quick Commands / 历史 / 目标列表浮层
  useEffect(() => {
    if (!quickOpen && !historyOpen && !targetsPopoverOpen) return;
    const onDocMouseDown = (e: MouseEvent) => {
      if (!barRootRef.current?.contains(e.target as Node)) {
        setQuickOpen(false);
        setHistoryOpen(false);
        setTargetsPopoverOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocMouseDown);
    return () => document.removeEventListener("mousedown", onDocMouseDown);
  }, [quickOpen, historyOpen, targetsPopoverOpen]);

  const focusBatchInput = () => {
    requestAnimationFrame(() => {
      if (multiLine) textareaRef.current?.focus();
      else inputRef.current?.focus();
    });
  };

  const handleSendBatch = async (forceInputOnly?: boolean) => {
    if (!batchText.trim() || !canDispatch) return;
    const shouldInputOnly = forceInputOnly ?? !autoEnter;
    const payload = formatTerminalCommandPayload(batchText, shouldInputOnly);
    if (!payload) return;

    const rawCommand = batchText.trim();
    pushBatchHistory(batchText);
    setBatchText("");
    setHistoryCursor(-1);
    setHistoryOpen(false);
    await onDispatchPayload(effectiveTargets, payload);
    // 若通过 Batch Input 在单终端模式下启动交互式 TUI（如 vi/vim/top/less/tmux），自动将键盘焦点交回终端
    if (
      !broadcastAll &&
      /^(sudo\s+)?(vi|vim|nvim|nano|less|more|top|htop|tmux|screen|man|mysql|psql|redis-cli)(\s|$)/.test(
        rawCommand,
      )
    ) {
      onFocusTerminal();
    }
  };

  const handleExecuteQuickCommand = (cmd: SshQuickCommand, forceInputOnly?: boolean) => {
    if (!canDispatch) return;
    const shouldInputOnly = forceInputOnly ?? cmd.inputOnly;
    const payload = formatTerminalCommandPayload(cmd.command, shouldInputOnly);
    if (!payload) return;
    void onDispatchPayload(effectiveTargets, payload, cmd.title);
    onFocusTerminal();
  };

  const handleSingleLineKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      void handleSendBatch(e.shiftKey ? true : undefined);
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      setHistoryOpen(false);
      onFocusTerminal();
      return;
    }
    if (e.key === "ArrowUp" && batchHistory.length > 0) {
      e.preventDefault();
      const nextIdx = Math.min(historyCursor + 1, batchHistory.length - 1);
      setHistoryCursor(nextIdx);
      setBatchText(batchHistory[nextIdx] ?? "");
      return;
    }
    if (e.key === "ArrowDown" && historyCursor >= 0) {
      e.preventDefault();
      const nextIdx = historyCursor - 1;
      setHistoryCursor(nextIdx);
      setBatchText(nextIdx >= 0 ? (batchHistory[nextIdx] ?? "") : "");
    }
  };

  const handleMultiLineKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void handleSendBatch(e.shiftKey ? true : undefined);
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      onFocusTerminal();
    }
  };

  return (
    <div
      ref={barRootRef}
      className="relative shrink-0 border-t border-[#242c3b] bg-[#141923] text-[#d9e2ec] select-none"
    >
      {/* Quick Commands 弹出管理面板 */}
      <QuickCommandsPopover
        open={quickOpen}
        commands={quickCommands}
        targetSummary={targetSummary}
        canDispatch={canDispatch}
        onExecute={handleExecuteQuickCommand}
        onFillBatchInput={(cmdText) => {
          setBatchText(cmdText);
          if (cmdText.includes("\n")) setMultiLine(true);
          focusBatchInput();
        }}
        onClose={() => setQuickOpen(false)}
      />

      {/* Batch Input 历史记录浮层 */}
      {historyOpen && (
        <div className="absolute bottom-full left-32 z-30 mb-2 max-h-64 w-[420px] max-w-[calc(100vw-120px)] overflow-hidden rounded-xl border border-[#2d3748] bg-[#161b24] text-xs text-slate-200 shadow-2xl">
          <div className="flex items-center justify-between border-b border-[#263042] px-3 py-1.5">
            <span className="font-medium text-slate-300">
              Batch Input 历史（{batchHistory.length}）
            </span>
            {batchHistory.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  clearBatchHistory();
                  setHistoryCursor(-1);
                }}
                className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-rose-400 hover:bg-rose-500/15"
              >
                <Trash2 className="h-3 w-3" />
                清空
              </button>
            )}
          </div>
          <div className="max-h-52 overflow-y-auto p-1.5">
            {batchHistory.length === 0 ? (
              <div className="py-5 text-center text-[11px] text-slate-500">
                暂无历史记录，在下方输入并发送后自动记录
              </div>
            ) : (
              batchHistory.map((item, idx) => (
                <div
                  key={`${idx}-${item}`}
                  onClick={() => {
                    setBatchText(item);
                    if (item.includes("\n")) setMultiLine(true);
                    setHistoryOpen(false);
                    focusBatchInput();
                  }}
                  className="group flex cursor-pointer items-center justify-between gap-2 rounded-md px-2 py-1.5 hover:bg-[#222a38]"
                >
                  <span className="font-mono-code truncate text-[11px] text-slate-200">
                    {item.replace(/\n/g, " ↵ ")}
                  </span>
                  <button
                    type="button"
                    disabled={!canDispatch}
                    onClick={(e) => {
                      e.stopPropagation();
                      const payload = formatTerminalCommandPayload(item, !autoEnter);
                      if (payload) {
                        void onDispatchPayload(effectiveTargets, payload);
                      }
                      setHistoryOpen(false);
                    }}
                    title="直接再次执行"
                    className="shrink-0 rounded p-1 text-emerald-400 opacity-0 hover:bg-emerald-500/15 group-hover:opacity-100 disabled:opacity-30"
                  >
                    <Play className="h-3 w-3" />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      )}

      {/* 目标会话预览浮层（当多 SSH 标签广播开启或点击查看时） */}
      {targetsPopoverOpen && (
        <div className="absolute right-3 bottom-full z-30 mb-2 w-72 overflow-hidden rounded-xl border border-[#2d3748] bg-[#161b24] p-2.5 text-xs text-slate-200 shadow-2xl">
          <div className="mb-1.5 flex items-center justify-between">
            <span className="font-semibold text-slate-200">广播目标会话</span>
            <span className="text-[10px] text-slate-400">
              活跃 SSH：{activeSshTargets.length}
            </span>
          </div>
          {activeSshTargets.length === 0 ? (
            <div className="py-3 text-center text-[11px] text-slate-500">
              当前没有已连接的 SSH 会话
            </div>
          ) : (
            <div className="max-h-40 space-y-1 overflow-y-auto">
              {activeSshTargets.map((target) => {
                const selected = broadcastAll || target.tabId === tabId;
                return (
                  <div
                    key={target.tabId}
                    className={`flex items-center justify-between gap-2 rounded-md px-2 py-1 text-[11px] ${
                      selected
                        ? "bg-blue-500/15 text-blue-200"
                        : "bg-[#0f131a]/60 text-slate-400"
                    }`}
                  >
                    <span className="truncate">{target.label}</span>
                    {target.environmentTag === "PROD" && (
                      <span className="shrink-0 rounded bg-rose-500/25 px-1 py-0.2 text-[10px] font-semibold text-rose-300">
                        PROD
                      </span>
                    )}
                  </div>
                );
              })}
            </div>
          )}
          <div className="mt-2 border-t border-[#263042] pt-2 text-[10px] text-slate-400">
            开启「全部 SSH」后，Batch Input 与 Quick Commands 均会同步发送到上述全部活跃终端。
          </div>
        </div>
      )}

      {/* Row 1：置顶的 Quick Commands 快捷芯片栏（可折叠） */}
      {pinnedCommands.length > 0 && pinnedBarOpen && (
        <div className="flex items-center gap-1.5 overflow-x-auto border-b border-[#202836] px-2.5 py-1.5">
          <span className="shrink-0 text-[10px] font-medium tracking-wide text-slate-500 uppercase">
            置顶命令
          </span>
          {pinnedCommands.map((cmd) => (
            <button
              key={cmd.id}
              type="button"
              disabled={!canDispatch}
              onClick={(e) => handleExecuteQuickCommand(cmd, e.shiftKey ? true : undefined)}
              title={`${cmd.command}\n${
                cmd.inputOnly
                  ? "（点击仅填入，不自动回车）"
                  : "（点击立即执行，Shift+点击仅填入）"
              }`}
              className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[#2a3447] bg-[#1b2230] px-2 py-0.5 text-[11px] text-slate-200 transition hover:border-blue-500/50 hover:bg-[#232d40] hover:text-white disabled:cursor-not-allowed disabled:opacity-40"
            >
              {cmd.inputOnly ? (
                <Terminal className="h-2.5 w-2.5 text-amber-400" />
              ) : (
                <Zap className="h-2.5 w-2.5 text-amber-400" />
              )}
              <span className="max-w-[140px] truncate">{cmd.title}</span>
            </button>
          ))}
        </div>
      )}

      {/* Row 2：electerm 风格底部控制与 Batch Input 输入栏 */}
      <div className="flex items-end gap-2 px-2.5 py-2">
        {/* Quick Commands 触发按钮 */}
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => {
              setQuickOpen((v) => !v);
              setHistoryOpen(false);
              setTargetsPopoverOpen(false);
            }}
            className={`inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-xs font-medium transition ${
              quickOpen
                ? "border-blue-500/70 bg-blue-600/25 text-blue-200"
                : "border-[#2a3447] bg-[#1a212e] text-slate-200 hover:border-slate-500 hover:text-white"
            }`}
            title="打开 Quick Commands 快捷命令面板"
          >
            <Zap className="h-3.5 w-3.5 text-amber-400" />
            <span>快捷命令</span>
            {quickCommands.length > 0 && (
              <span className="rounded bg-white/10 px-1 text-[10px] text-slate-300">
                {quickCommands.length}
              </span>
            )}
          </button>

          {pinnedCommands.length > 0 && (
            <button
              type="button"
              onClick={() => setPinnedBarOpen((v) => !v)}
              className="rounded-md border border-[#2a3447] bg-[#1a212e] p-1.5 text-slate-400 hover:text-slate-200"
              title={pinnedBarOpen ? "收起置顶快捷条" : "展开置顶快捷条"}
            >
              {pinnedBarOpen ? (
                <ChevronDown className="h-3.5 w-3.5" />
              ) : (
                <ChevronUp className="h-3.5 w-3.5" />
              )}
            </button>
          )}
        </div>

        {/* Batch Input 输入框（单行 / 多行模式 + 历史按钮） */}
        <div
          className={`flex min-w-0 flex-1 items-center gap-1 rounded-md border bg-[#0d1117] px-2 py-1 transition ${
            hasProdBroadcast
              ? "border-rose-500/60 focus-within:border-rose-400"
              : broadcastAll
                ? "border-amber-500/60 focus-within:border-amber-400"
                : "border-[#2a3447] focus-within:border-blue-500/80"
          }`}
        >
          <button
            type="button"
            onClick={() => {
              setHistoryOpen((v) => !v);
              setQuickOpen(false);
              setTargetsPopoverOpen(false);
            }}
            className={`shrink-0 rounded p-1 transition ${
              historyOpen
                ? "bg-blue-500/20 text-blue-300"
                : "text-slate-400 hover:bg-white/10 hover:text-slate-200"
            }`}
            title="Batch Input 历史记录（单行支持 ↑/↓ 翻阅）"
          >
            <History className="h-3.5 w-3.5" />
          </button>

          {multiLine ? (
            <textarea
              ref={textareaRef}
              rows={3}
              value={batchText}
              onChange={(e) => setBatchText(e.target.value)}
              onKeyDown={handleMultiLineKeyDown}
              placeholder={
                broadcastAll
                  ? `多行批量命令（⌘+Enter 同步发送至全部 ${effectiveTargets.length} 个活跃 SSH，Esc 返回终端）`
                  : "多行批量命令（⌘+Enter 发送，Esc 返回终端）"
              }
              className="font-mono-code max-h-32 min-w-0 flex-1 resize-y bg-transparent py-0.5 text-xs leading-relaxed text-slate-100 outline-none placeholder:text-slate-500"
            />
          ) : (
            <input
              ref={inputRef}
              value={batchText}
              onChange={(e) => {
                setBatchText(e.target.value);
                setHistoryCursor(-1);
              }}
              onKeyDown={handleSingleLineKeyDown}
              placeholder={
                broadcastAll
                  ? `Batch Input：同步发送至 ${effectiveTargets.length} 个活跃 SSH（回车发送，Shift+回车仅填入，↑↓ 历史）`
                  : "Batch Input：输入命令回车发送（Shift+回车仅填入，↑↓ 历史，Esc 返回终端）"
              }
              className="font-mono-code min-w-0 flex-1 bg-transparent py-0.5 text-xs text-slate-100 outline-none placeholder:text-slate-500"
            />
          )}

          <button
            type="button"
            onClick={() => {
              setMultiLine((v) => !v);
              focusBatchInput();
            }}
            className={`shrink-0 rounded p-1 transition ${
              multiLine
                ? "bg-blue-500/20 text-blue-300"
                : "text-slate-400 hover:bg-white/10 hover:text-slate-200"
            }`}
            title={multiLine ? "切换为单行输入" : "切换为多行批量脚本输入"}
          >
            <AlignLeft className="h-3.5 w-3.5" />
          </button>
        </div>

        {/* 右侧：作用域广播切换 + 自动回车开关 + 发送按钮 */}
        <div className="flex shrink-0 items-center gap-1.5">
          <div className="inline-flex overflow-hidden rounded-md border border-[#2a3447]">
            <button
              type="button"
              onClick={() => setBroadcastAll((v) => !v)}
              className={`inline-flex items-center gap-1 px-2 py-1.5 text-xs font-medium transition ${
                hasProdBroadcast
                  ? "bg-rose-500/25 text-rose-200 hover:bg-rose-500/35"
                  : broadcastAll
                    ? "bg-amber-500/20 text-amber-200 hover:bg-amber-500/30"
                    : "bg-[#1a212e] text-slate-300 hover:bg-[#232c3d] hover:text-white"
              }`}
              title={
                broadcastAll
                  ? "当前为同步模式：输入将广播至所有已连接的 SSH 终端（点击切回仅当前终端）"
                  : "当前仅发送到本标签终端（点击切换为同步发送到全部已连接 SSH 终端）"
              }
            >
              {hasProdBroadcast ? (
                <ShieldAlert className="h-3.5 w-3.5 text-rose-400" />
              ) : (
                <Layers className="h-3.5 w-3.5" />
              )}
              <span>
                {broadcastAll
                  ? `全部 SSH (${activeSshTargets.length})${hasProdBroadcast ? " · 含PROD" : ""}`
                  : "仅当前"}
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                setTargetsPopoverOpen((v) => !v);
                setQuickOpen(false);
                setHistoryOpen(false);
              }}
              className="border-l border-[#2a3447] bg-[#1a212e] px-1 text-slate-400 hover:bg-[#232c3d] hover:text-white"
              title="查看当前活跃 SSH 广播目标列表"
            >
              <ChevronUp className="h-3 w-3" />
            </button>
          </div>

          <button
            type="button"
            onClick={() => setAutoEnter((v) => !v)}
            className={`inline-flex items-center justify-center rounded-md border px-2 py-1.5 text-xs transition ${
              autoEnter
                ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25"
                : "border-[#2a3447] bg-[#1a212e] text-slate-400 hover:text-slate-200"
            }`}
            title={autoEnter ? "自动回车已开启（发送后立即执行）" : "仅填入文本（不自动追加回车）"}
          >
            <CornerDownLeft className="h-3.5 w-3.5" />
          </button>

          <button
            type="button"
            disabled={!canDispatch || !batchText.trim()}
            onClick={() => void handleSendBatch()}
            className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1.5 text-xs font-medium text-white transition disabled:cursor-not-allowed disabled:opacity-40 ${
              hasProdBroadcast
                ? "bg-rose-600 hover:bg-rose-500"
                : broadcastAll
                  ? "bg-amber-600 hover:bg-amber-500"
                  : "bg-blue-600 hover:bg-blue-500"
            }`}
            title={canDispatch ? `发送至：${targetSummary}` : "请先建立 SSH 连接"}
          >
            <Send className="h-3.5 w-3.5" />
            <span>发送</span>
          </button>
        </div>
      </div>
    </div>
  );
}
