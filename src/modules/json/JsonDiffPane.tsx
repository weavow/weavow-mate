import { useState } from "react";
import { ArrowLeftRight, Copy, GitCompareArrows, Loader2 } from "lucide-react";
import {
  diffJsonDocuments,
  type JsonDiffKind,
  type JsonDiffSummary,
} from "@/lib/ipc/json";
import { useAppStore } from "@/stores/useAppStore";

interface JsonDiffPaneProps {
  currentSourceText: string;
}

const KIND_STYLE: Record<JsonDiffKind, { label: string; cls: string }> = {
  ADDED: { label: "新增", cls: "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300" },
  REMOVED: { label: "删除", cls: "bg-rose-500/15 text-rose-700 dark:text-rose-300" },
  CHANGED: { label: "变更", cls: "bg-amber-500/15 text-amber-700 dark:text-amber-300" },
  TYPE_CHANGED: { label: "类型变更", cls: "bg-violet-500/15 text-violet-700 dark:text-violet-300" },
};

/** 双栏结构化 JSON Diff 对比视图。 */
export function JsonDiffPane({ currentSourceText }: JsonDiffPaneProps) {
  const editorFontSize = useAppStore((s) => s.settings.editorFontSize);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [leftText, setLeftText] = useState(
    currentSourceText || '{\n  "service": "orders",\n  "replicas": 2,\n  "debug": false\n}',
  );
  const [rightText, setRightText] = useState(
    '{\n  "service": "orders",\n  "replicas": 4,\n  "timeoutMs": 5000\n}',
  );
  const [ignoreKeyOrder, setIgnoreKeyOrder] = useState(true);
  const [loading, setLoading] = useState(false);
  const [summary, setSummary] = useState<JsonDiffSummary | null>(null);

  const runDiff = async () => {
    setLoading(true);
    try {
      const res = await diffJsonDocuments({
        leftText,
        rightText,
        ignoreKeyOrder,
      });
      setSummary(res);
    } catch (err) {
      notifyError(err, "JSON 结构化对比失败");
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 p-3">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-3">
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input
              type="checkbox"
              checked={ignoreKeyOrder}
              onChange={(e) => setIgnoreKeyOrder(e.target.checked)}
              className="accent-blue-600"
            />
            忽略对象键顺序
          </label>
          {currentSourceText && (
            <button
              type="button"
              onClick={() => setLeftText(currentSourceText)}
              className="rounded border px-2 py-1 text-[11px] hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              载入当前编辑器到左侧
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              const tmp = leftText;
              setLeftText(rightText);
              setRightText(tmp);
            }}
            className="inline-flex items-center gap-1 rounded border px-2 py-1 text-[11px] hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <ArrowLeftRight className="h-3 w-3" />
            交换左右
          </button>
        </div>

        <button
          type="button"
          disabled={loading}
          onClick={() => void runDiff()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-500 disabled:opacity-40"
        >
          {loading ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <GitCompareArrows className="h-3.5 w-3.5" />
          )}
          开始结构化对比
        </button>
      </div>

      {/* 左右输入区 */}
      <div className="grid h-56 shrink-0 grid-cols-2 gap-3">
        <div className="flex min-h-0 flex-col">
          <span className="mb-1 text-[11px] font-medium opacity-70">左侧 JSON（基准）</span>
          <textarea
            value={leftText}
            onChange={(e) => setLeftText(e.target.value)}
            spellCheck={false}
            className="font-mono-code flex-1 resize-none rounded-lg border p-2.5 outline-none focus:ring-2 focus:ring-blue-500/40 select-text"
            style={{
              backgroundColor: "var(--wa-surface)",
              borderColor: "var(--wa-border)",
              fontSize: `${editorFontSize}px`,
            }}
          />
        </div>
        <div className="flex min-h-0 flex-col">
          <span className="mb-1 text-[11px] font-medium opacity-70">右侧 JSON（目标）</span>
          <textarea
            value={rightText}
            onChange={(e) => setRightText(e.target.value)}
            spellCheck={false}
            className="font-mono-code flex-1 resize-none rounded-lg border p-2.5 outline-none focus:ring-2 focus:ring-blue-500/40 select-text"
            style={{
              backgroundColor: "var(--wa-surface)",
              borderColor: "var(--wa-border)",
              fontSize: `${editorFontSize}px`,
            }}
          />
        </div>
      </div>

      {/* 差异结果区 */}
      <div
        className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        {summary ? (
          <>
            <div
              className="flex flex-wrap items-center gap-2 border-b px-3 py-2 text-[11px]"
              style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface-muted)" }}
            >
              <span className="font-semibold">差异统计：</span>
              <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-emerald-700 dark:text-emerald-300">
                +{summary.added} 新增
              </span>
              <span className="rounded bg-rose-500/15 px-1.5 py-0.5 text-rose-700 dark:text-rose-300">
                -{summary.removed} 删除
              </span>
              <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-amber-700 dark:text-amber-300">
                ~{summary.changed} 变更
              </span>
              <span className="rounded bg-violet-500/15 px-1.5 py-0.5 text-violet-700 dark:text-violet-300">
                ⇄{summary.typeChanged} 类型变更
              </span>
              <span className="opacity-65">未变化叶子：{summary.unchanged}</span>
              {summary.truncated && (
                <span className="text-amber-600">（仅显示前 {summary.items.length} 条差异）</span>
              )}
            </div>

            {summary.items.length === 0 ? (
              <div className="flex flex-1 items-center justify-center text-xs text-emerald-600 dark:text-emerald-400">
                两份 JSON 在结构与值上完全一致
              </div>
            ) : (
              <div className="flex-1 overflow-auto">
                <table
                  className="w-full border-collapse text-left"
                  style={{ fontSize: `${editorFontSize}px` }}
                >
                  <thead>
                    <tr
                      className="border-b text-[11px] opacity-70"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <th className="px-3 py-1.5 font-medium">类型</th>
                      <th className="px-3 py-1.5 font-medium">JSONPath</th>
                      <th className="px-3 py-1.5 font-medium">左侧值</th>
                      <th className="px-3 py-1.5 font-medium">右侧值</th>
                    </tr>
                  </thead>
                  <tbody>
                    {summary.items.map((item) => {
                      const meta = KIND_STYLE[item.kind];
                      return (
                        <tr
                          key={`${item.path}-${item.kind}`}
                          className="border-b hover:bg-black/[0.02] dark:hover:bg-white/[0.03]"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <td className="px-3 py-1.5 whitespace-nowrap">
                            <span className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${meta.cls}`}>
                              {meta.label}
                            </span>
                          </td>
                          <td className="font-mono-code px-3 py-1.5">
                            <button
                              type="button"
                              onClick={() => {
                                void navigator.clipboard.writeText(item.path);
                                notify({ tone: "success", title: "已复制差异路径" });
                              }}
                              className="inline-flex items-center gap-1 text-blue-600 hover:underline dark:text-blue-400"
                            >
                              {item.path}
                              <Copy className="h-3 w-3 opacity-50" />
                            </button>
                          </td>
                          <td className="font-mono-code max-w-[240px] truncate px-3 py-1.5 text-rose-600 dark:text-rose-300 select-text">
                            {item.leftPreview ?? "—"}
                          </td>
                          <td className="font-mono-code max-w-[240px] truncate px-3 py-1.5 text-emerald-600 dark:text-emerald-300 select-text">
                            {item.rightPreview ?? "—"}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </>
        ) : (
          <div className="flex flex-1 items-center justify-center text-xs opacity-60">
            点击右上角“开始结构化对比”查看按路径归类的字段差异
          </div>
        )}
      </div>
    </div>
  );
}
