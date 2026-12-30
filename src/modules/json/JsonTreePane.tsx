import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Copy,
  FolderTree,
  Maximize2,
  Minimize2,
  Minus,
  Plus,
} from "lucide-react";
import {
  fetchJsonExpandablePaths,
  fetchJsonTreeSlice,
  type JsonNodeKind,
  type JsonTreeRow,
} from "@/lib/ipc/json";
import { useAppStore } from "@/stores/useAppStore";

const WINDOW_SIZE = 80;

interface JsonTreePaneProps {
  documentId: string;
  expandedPaths: string[];
  onChangeExpanded: (next: string[]) => void;
  highlightedPath?: string;
}

function valueColorClass(kind: JsonNodeKind): string {
  switch (kind) {
    case "STRING":
      return "text-emerald-600 dark:text-emerald-400";
    case "NUMBER":
      return "text-amber-600 dark:text-amber-300";
    case "BOOL":
      return "text-violet-600 dark:text-violet-300";
    case "NULL":
      return "text-slate-400 italic";
    case "OBJECT":
    case "ARRAY":
      return "opacity-65";
  }
}

/**
 * Rust 增量索引驱动的虚拟滚动 JSON 树视图。
 *
 * 仅向 `wa-json` 请求当前视口及缓冲行切片，支持百万节点级大文件 60 FPS 流畅浏览。
 */
export function JsonTreePane({
  documentId,
  expandedPaths,
  onChangeExpanded,
  highlightedPath,
}: JsonTreePaneProps) {
  const editorFontSize = useAppStore((s) => s.settings.editorFontSize);
  const patchSettings = useAppStore((s) => s.patchSettings);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const rowHeight = Math.max(28, Math.round(editorFontSize * 2.15));

  const containerRef = useRef<HTMLDivElement | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [totalVisible, setTotalVisible] = useState(0);
  const [sliceOffset, setSliceOffset] = useState(0);
  const [rows, setRows] = useState<JsonTreeRow[]>([]);

  const loadSlice = useCallback(
    async (offset: number) => {
      try {
        const res = await fetchJsonTreeSlice({
          documentId,
          expandedPaths,
          offset,
          limit: WINDOW_SIZE,
        });
        setTotalVisible(res.totalVisible);
        setSliceOffset(res.offset);
        setRows(res.items);
      } catch (err) {
        notifyError(err, "加载 JSON 虚拟树失败");
      }
    },
    [documentId, expandedPaths, notifyError],
  );

  useEffect(() => {
    const startRow = Math.max(0, Math.floor(scrollTop / rowHeight) - 15);
    void loadSlice(startRow);
  }, [loadSlice, scrollTop, rowHeight]);

  const togglePath = (path: string) => {
    const set = new Set(expandedPaths);
    if (set.has(path)) {
      set.delete(path);
    } else {
      set.add(path);
    }
    onChangeExpanded(Array.from(set));
  };

  const handleExpandAll = async () => {
    try {
      const paths = await fetchJsonExpandablePaths(documentId, 2000);
      onChangeExpanded(paths);
      notify({
        tone: "info",
        title: `已展开 ${paths.length} 个容器节点`,
      });
    } catch (err) {
      notifyError(err, "展开节点失败");
    }
  };

  const handleCollapseAll = () => {
    onChangeExpanded(["$"]);
    if (containerRef.current) {
      containerRef.current.scrollTop = 0;
    }
    setScrollTop(0);
  };

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      notify({ tone: "success", title: `已复制${label}` });
    } catch {
      notify({ tone: "warning", title: "无法访问系统剪贴板" });
    }
  };

  const totalHeight = Math.max(totalVisible * rowHeight, rowHeight);

  const adjustFontSize = (delta: number) => {
    const next = Math.min(22, Math.max(11, editorFontSize + delta));
    if (next !== editorFontSize) {
      void patchSettings({ editorFontSize: next });
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div
        className="flex shrink-0 items-center justify-between border-b px-3 py-1.5 text-[11px]"
        style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface-muted)" }}
      >
        <span className="inline-flex items-center gap-1.5 font-medium">
          <FolderTree className="h-3.5 w-3.5 text-blue-500" />
          虚拟树大纲（可见 {totalVisible.toLocaleString()} 行）
        </span>
        <div className="flex items-center gap-1.5">
          <div
            className="inline-flex items-center overflow-hidden rounded border"
            style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
            title="同步调节左右编辑器与树字号（11~22px）"
          >
            <button
              type="button"
              onClick={() => adjustFontSize(-1)}
              disabled={editorFontSize <= 11}
              className="px-1.5 py-0.5 hover:bg-black/5 disabled:opacity-35 dark:hover:bg-white/10"
              aria-label="减小字号"
            >
              <Minus className="h-3 w-3" />
            </button>
            <span className="font-mono-code border-x px-1.5 py-0.5 text-[10px]" style={{ borderColor: "var(--wa-border)" }}>
              {editorFontSize}px
            </span>
            <button
              type="button"
              onClick={() => adjustFontSize(1)}
              disabled={editorFontSize >= 22}
              className="px-1.5 py-0.5 hover:bg-black/5 disabled:opacity-35 dark:hover:bg-white/10"
              aria-label="增大字号"
            >
              <Plus className="h-3 w-3" />
            </button>
          </div>
          <button
            type="button"
            onClick={() => void handleExpandAll()}
            className="inline-flex items-center gap-1 rounded border px-2 py-0.5 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
          >
            <Maximize2 className="h-3 w-3" />
            全部展开
          </button>
          <button
            type="button"
            onClick={handleCollapseAll}
            className="inline-flex items-center gap-1 rounded border px-2 py-0.5 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
          >
            <Minimize2 className="h-3 w-3" />
            全部折叠
          </button>
        </div>
      </div>

      <div
        ref={containerRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className="relative flex-1 overflow-auto"
        style={{ backgroundColor: "var(--wa-surface)" }}
      >
        <div style={{ height: `${totalHeight}px`, position: "relative" }}>
          <div
            style={{
              position: "absolute",
              top: `${sliceOffset * rowHeight}px`,
              left: 0,
              right: 0,
            }}
          >
            {rows.map((row) => {
              const isHighlighted = highlightedPath === row.path;
              return (
                <div
                  key={row.path}
                  onClick={() => {
                    if (row.expandable) togglePath(row.path);
                  }}
                  style={{
                    height: `${rowHeight}px`,
                    paddingLeft: `${12 + row.depth * 18}px`,
                    fontSize: `${editorFontSize}px`,
                    lineHeight: `${rowHeight}px`,
                  }}
                  className={`font-mono-code group flex cursor-pointer items-center gap-1.5 pr-3 transition ${
                    isHighlighted
                      ? "bg-blue-500/20"
                      : "hover:bg-black/[0.04] dark:hover:bg-white/[0.05]"
                  }`}
                >
                  <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-70">
                    {row.expandable ? (
                      row.expanded ? (
                        <ChevronDown className="h-3.5 w-3.5" />
                      ) : (
                        <ChevronRight className="h-3.5 w-3.5" />
                      )
                    ) : null}
                  </span>

                  <span className="shrink-0 font-medium text-blue-600 dark:text-blue-400">
                    {row.key}
                  </span>
                  <span className="opacity-40">:</span>
                  <span className={`min-w-0 flex-1 truncate select-text ${valueColorClass(row.kind)}`}>
                    {row.preview}
                  </span>

                  <div className="flex shrink-0 items-center gap-1 opacity-0 transition group-hover:opacity-100">
                    <button
                      type="button"
                      title={`复制路径：${row.path}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        void copyText(row.path, " JSONPath");
                      }}
                      className="rounded border px-1.5 py-0.5 text-[10px] hover:bg-blue-500/15"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      路径
                    </button>
                    <button
                      type="button"
                      title="复制值预览"
                      onClick={(e) => {
                        e.stopPropagation();
                        void copyText(row.preview, "节点值");
                      }}
                      className="rounded p-1 hover:bg-blue-500/15"
                    >
                      <Copy className="h-3 w-3" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
