import { useMemo, useState } from "react";
import {
  Check,
  CornerDownRight,
  Edit3,
  Pin,
  PinOff,
  Play,
  Plus,
  Search,
  Sparkles,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { saveSnippet } from "@/lib/ipc/api";
import { useAppStore } from "@/stores/useAppStore";
import {
  DEFAULT_SSH_QUICK_COMMANDS,
  buildQuickCommandSnippetInput,
  parseTagString,
  type SshQuickCommand,
} from "./quickCommandUtils";

interface QuickCommandsPopoverProps {
  open: boolean;
  commands: SshQuickCommand[];
  targetSummary: string;
  canDispatch: boolean;
  onExecute: (cmd: SshQuickCommand, forceInputOnly?: boolean) => void;
  onFillBatchInput: (command: string) => void;
  onClose: () => void;
}

interface EditorState {
  id?: string;
  title: string;
  command: string;
  tagsText: string;
  inputOnly: boolean;
  pinned: boolean;
}

const EMPTY_EDITOR: EditorState = {
  title: "",
  command: "",
  tagsText: "",
  inputOnly: false,
  pinned: true,
};

/**
 * 参考 electerm 设计的 SSH Quick Commands 弹出管理面板。
 *
 * 支持按名称/命令/标签搜索、点击直接执行或仅填入、填入 Batch Input、
 * 置顶到底部快捷栏、以及完整的增删改与一键预设导入（持久化至 SQLite `saved_snippets`）。
 */
export function QuickCommandsPopover({
  open,
  commands,
  targetSummary,
  canDispatch,
  onExecute,
  onFillBatchInput,
  onClose,
}: QuickCommandsPopoverProps) {
  const upsertSnippet = useAppStore((s) => s.upsertSnippet);
  const removeSnippet = useAppStore((s) => s.removeSnippet);
  const refreshResources = useAppStore((s) => s.refreshResources);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [keyword, setKeyword] = useState("");
  const [selectedTag, setSelectedTag] = useState<string>("ALL");
  const [editor, setEditor] = useState<EditorState | null>(null);
  const [saving, setSaving] = useState(false);

  const allTags = useMemo(() => {
    const set = new Set<string>();
    for (const cmd of commands) {
      for (const tag of cmd.userTags) set.add(tag);
    }
    return Array.from(set).sort();
  }, [commands]);

  const filtered = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return commands.filter((cmd) => {
      if (selectedTag !== "ALL" && !cmd.userTags.includes(selectedTag)) {
        return false;
      }
      if (!kw) return true;
      return (
        cmd.title.toLowerCase().includes(kw) ||
        cmd.command.toLowerCase().includes(kw) ||
        cmd.userTags.some((t) => t.toLowerCase().includes(kw))
      );
    });
  }, [commands, keyword, selectedTag]);

  if (!open) return null;

  const handleSaveEditor = async () => {
    if (!editor || !editor.title.trim() || !editor.command.trim()) return;
    setSaving(true);
    try {
      await upsertSnippet(
        buildQuickCommandSnippetInput({
          id: editor.id,
          title: editor.title,
          command: editor.command,
          userTags: parseTagString(editor.tagsText),
          inputOnly: editor.inputOnly,
          pinned: editor.pinned,
        }),
      );
      setEditor(null);
    } catch (err) {
      notifyError(err, "保存快捷命令失败");
    } finally {
      setSaving(false);
    }
  };

  const handleTogglePin = async (cmd: SshQuickCommand) => {
    try {
      await upsertSnippet(
        buildQuickCommandSnippetInput({
          id: cmd.id,
          title: cmd.title,
          command: cmd.command,
          userTags: cmd.userTags,
          inputOnly: cmd.inputOnly,
          pinned: !cmd.pinned,
        }),
      );
    } catch (err) {
      notifyError(err, "更新置顶状态失败");
    }
  };

  const handleDelete = async (cmd: SshQuickCommand) => {
    try {
      await removeSnippet(cmd.id);
    } catch (err) {
      notifyError(err, "删除快捷命令失败");
    }
  };

  const handleImportDefaults = async () => {
    setSaving(true);
    try {
      for (const preset of DEFAULT_SSH_QUICK_COMMANDS) {
        await saveSnippet(buildQuickCommandSnippetInput(preset));
      }
      await refreshResources();
      notify({
        tone: "success",
        title: `已导入 ${DEFAULT_SSH_QUICK_COMMANDS.length} 条常用运维快捷命令`,
      });
    } catch (err) {
      notifyError(err, "导入预设快捷命令失败");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      className="absolute bottom-full left-2 z-30 mb-2 flex max-h-[min(430px,62vh)] w-[470px] max-w-[calc(100vw-80px)] flex-col overflow-hidden rounded-xl border border-[#2d3748] bg-[#161b24] text-[#e6edf3] shadow-2xl"
      role="dialog"
      aria-label="Quick Commands 快捷命令面板"
    >
      {/* 头部 */}
      <div className="flex shrink-0 items-center justify-between border-b border-[#263042] px-3 py-2">
        <div className="flex items-center gap-2">
          <Zap className="h-3.5 w-3.5 text-amber-400" />
          <span className="text-xs font-semibold">Quick Commands · 快捷命令</span>
          <span className="rounded bg-blue-500/20 px-1.5 py-0.5 text-[10px] text-blue-300">
            {targetSummary}
          </span>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setEditor(editor ? null : { ...EMPTY_EDITOR })}
            className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2 py-1 text-[11px] font-medium text-white hover:bg-blue-500"
          >
            <Plus className="h-3 w-3" />
            {editor ? "返回列表" : "新建"}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-slate-400 hover:bg-white/10 hover:text-white"
            title="关闭"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* 新建 / 编辑表单 */}
      {editor ? (
        <div className="space-y-2.5 overflow-y-auto p-3 text-xs">
          <div>
            <label className="mb-1 block text-[11px] text-slate-400">名称 *</label>
            <input
              autoFocus
              value={editor.title}
              onChange={(e) => setEditor({ ...editor, title: e.target.value })}
              placeholder="如：查看 K8s Pod 状态"
              className="w-full rounded-md border border-[#2e384b] bg-[#0f131a] px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-blue-500"
            />
          </div>

          <div>
            <label className="mb-1 block text-[11px] text-slate-400">
              命令内容 *（支持多行命令，将按顺序逐行发送）
            </label>
            <textarea
              rows={3}
              value={editor.command}
              onChange={(e) => setEditor({ ...editor, command: e.target.value })}
              placeholder="如：kubectl get pods -A"
              className="font-mono-code w-full resize-y rounded-md border border-[#2e384b] bg-[#0f131a] px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-blue-500"
            />
          </div>

          <div>
            <label className="mb-1 block text-[11px] text-slate-400">标签（逗号或空格分隔）</label>
            <input
              value={editor.tagsText}
              onChange={(e) => setEditor({ ...editor, tagsText: e.target.value })}
              placeholder="如：k8s, 巡检"
              className="w-full rounded-md border border-[#2e384b] bg-[#0f131a] px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-blue-500"
            />
          </div>

          <div className="flex flex-wrap items-center gap-4 pt-0.5 text-[11px] text-slate-300">
            <label className="inline-flex cursor-pointer items-center gap-1.5">
              <input
                type="checkbox"
                checked={editor.inputOnly}
                onChange={(e) => setEditor({ ...editor, inputOnly: e.target.checked })}
                className="rounded border-slate-500 accent-blue-500"
              />
              仅填入终端不自动回车（inputOnly）
            </label>
            <label className="inline-flex cursor-pointer items-center gap-1.5">
              <input
                type="checkbox"
                checked={editor.pinned}
                onChange={(e) => setEditor({ ...editor, pinned: e.target.checked })}
                className="rounded border-slate-500 accent-blue-500"
              />
              置顶到底部快捷栏
            </label>
          </div>

          <div className="flex items-center justify-end gap-2 border-t border-[#263042] pt-2.5">
            <button
              type="button"
              onClick={() => setEditor(null)}
              className="rounded-md border border-[#2e384b] px-3 py-1 text-[11px] text-slate-300 hover:bg-white/5"
            >
              取消
            </button>
            <button
              type="button"
              disabled={saving || !editor.title.trim() || !editor.command.trim()}
              onClick={() => void handleSaveEditor()}
              className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-3 py-1 text-[11px] font-medium text-white hover:bg-blue-500 disabled:opacity-40"
            >
              <Check className="h-3.5 w-3.5" />
              {editor.id ? "更新命令" : "保存命令"}
            </button>
          </div>
        </div>
      ) : (
        <>
          {/* 搜索与标签筛选 */}
          <div className="shrink-0 space-y-2 border-b border-[#263042] px-3 py-2">
            <div className="flex items-center gap-1.5 rounded-md border border-[#2e384b] bg-[#0f131a] px-2 py-1">
              <Search className="h-3.5 w-3.5 text-slate-500" />
              <input
                autoFocus
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder="搜索快捷命令名称、脚本或标签..."
                className="w-full bg-transparent text-xs text-slate-100 outline-none placeholder:text-slate-500"
              />
              {keyword && (
                <button
                  type="button"
                  onClick={() => setKeyword("")}
                  className="text-slate-500 hover:text-slate-300"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>

            {allTags.length > 0 && (
              <div className="flex flex-wrap items-center gap-1">
                <button
                  type="button"
                  onClick={() => setSelectedTag("ALL")}
                  className={`rounded px-2 py-0.5 text-[10px] transition ${
                    selectedTag === "ALL"
                      ? "bg-blue-600 text-white"
                      : "bg-[#222a38] text-slate-300 hover:bg-[#2b3546]"
                  }`}
                >
                  全部 ({commands.length})
                </button>
                {allTags.map((tag) => (
                  <button
                    key={tag}
                    type="button"
                    onClick={() => setSelectedTag(tag)}
                    className={`rounded px-2 py-0.5 text-[10px] transition ${
                      selectedTag === tag
                        ? "bg-blue-600 text-white"
                        : "bg-[#222a38] text-slate-300 hover:bg-[#2b3546]"
                    }`}
                  >
                    #{tag}
                  </button>
                ))}
              </div>
            )}
          </div>

          {/* 快捷命令列表 */}
          <div className="min-h-0 flex-1 overflow-y-auto p-2">
            {commands.length === 0 ? (
              <div className="space-y-3 px-3 py-7 text-center text-xs text-slate-400">
                <p>暂无 SSH 快捷命令</p>
                <div className="flex flex-wrap items-center justify-center gap-2">
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => void handleImportDefaults()}
                    className="inline-flex items-center gap-1.5 rounded-md border border-blue-500/40 bg-blue-500/15 px-3 py-1.5 text-[11px] font-medium text-blue-300 hover:bg-blue-500/25 disabled:opacity-40"
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    一键导入常用运维预设 ({DEFAULT_SSH_QUICK_COMMANDS.length} 条)
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditor({ ...EMPTY_EDITOR })}
                    className="inline-flex items-center gap-1 rounded-md border border-[#2e384b] px-3 py-1.5 text-[11px] text-slate-200 hover:bg-white/5"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    手动新建
                  </button>
                </div>
              </div>
            ) : filtered.length === 0 ? (
              <div className="py-6 text-center text-xs text-slate-400">没有匹配的快捷命令</div>
            ) : (
              <div className="space-y-1">
                {filtered.map((cmd) => (
                  <div
                    key={cmd.id}
                    onClick={(e) => {
                      if (!canDispatch) return;
                      onExecute(cmd, e.shiftKey ? true : undefined);
                      onClose();
                    }}
                    className={`group flex items-start justify-between gap-2 rounded-lg border border-transparent bg-[#0f131a]/70 px-2.5 py-2 transition ${
                      canDispatch
                        ? "cursor-pointer hover:border-blue-500/40 hover:bg-[#1b2230]"
                        : "opacity-75"
                    }`}
                    title={
                      canDispatch
                        ? cmd.inputOnly
                          ? "点击填入终端（不自动回车）"
                          : "点击立即执行（按住 Shift 点击仅填入不回车）"
                        : "请先建立 SSH 连接后再执行"
                    }
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        {cmd.pinned && <Pin className="h-3 w-3 shrink-0 text-amber-400" />}
                        <span className="truncate text-xs font-medium text-slate-100">
                          {cmd.title}
                        </span>
                        {cmd.inputOnly && (
                          <span className="rounded bg-amber-500/20 px-1.5 py-0.2 text-[10px] text-amber-300">
                            仅输入
                          </span>
                        )}
                        {cmd.userTags.map((t) => (
                          <span
                            key={t}
                            className="rounded bg-[#222a38] px-1.5 py-0.2 text-[10px] text-slate-400"
                          >
                            {t}
                          </span>
                        ))}
                      </div>
                      <pre className="font-mono-code mt-1 truncate text-[11px] text-slate-400">
                        {cmd.command}
                      </pre>
                    </div>

                    <div
                      className="flex shrink-0 items-center gap-0.5 opacity-80 group-hover:opacity-100"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        type="button"
                        disabled={!canDispatch}
                        onClick={() => {
                          onExecute(cmd, false);
                          onClose();
                        }}
                        title="立即执行"
                        className="rounded p-1 text-emerald-400 hover:bg-emerald-500/15 disabled:opacity-30"
                      >
                        <Play className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          onFillBatchInput(cmd.command);
                          onClose();
                        }}
                        title="填入下方 Batch Input 编辑"
                        className="rounded p-1 text-blue-300 hover:bg-blue-500/15"
                      >
                        <CornerDownRight className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleTogglePin(cmd)}
                        title={cmd.pinned ? "取消置顶" : "置顶到底部快捷栏"}
                        className="rounded p-1 text-amber-300 hover:bg-amber-500/15"
                      >
                        {cmd.pinned ? <PinOff className="h-3 w-3" /> : <Pin className="h-3 w-3" />}
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          setEditor({
                            id: cmd.id,
                            title: cmd.title,
                            command: cmd.command,
                            tagsText: cmd.userTags.join(", "),
                            inputOnly: cmd.inputOnly,
                            pinned: cmd.pinned,
                          })
                        }
                        title="编辑"
                        className="rounded p-1 text-slate-300 hover:bg-white/10"
                      >
                        <Edit3 className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDelete(cmd)}
                        title="删除"
                        className="rounded p-1 text-rose-400 hover:bg-rose-500/15"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        </>
      )}
    </div>
  );
}
