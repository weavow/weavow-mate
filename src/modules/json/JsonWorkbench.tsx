import { useCallback, useEffect, useState } from "react";
import {
  AlertCircle,
  ArrowDownAZ,
  BookmarkPlus,
  Braces,
  Copy,
  FileJson,
  FolderOpen,
  GitCompareArrows,
  Minimize,
  Quote,
  Search,
  Sparkles,
  Unlink2,
} from "lucide-react";
import { normalizeIpcError, pickOpenFilePath } from "@/lib/ipc/client";
import {
  formatJsonDocument,
  openJsonFile,
  openJsonText,
  queryJsonDocument,
  transformRawJson,
  type JsonDocumentMeta,
  type JsonFormatMode,
  type JsonQueryMode,
  type JsonQueryResult,
} from "@/lib/ipc/json";
import { useAppStore } from "@/stores/useAppStore";
import { JsonDiffPane } from "./JsonDiffPane";
import { JsonTreePane } from "./JsonTreePane";

interface JsonWorkbenchProps {
  tabId: string;
}

type JsonSubView = "SPLIT" | "TREE" | "DIFF";

const SAMPLE_JSON = `{
  "service": "weavow-mate",
  "version": "0.1.0",
  "snowflakeId": 9007199254740993,
  "features": ["json-indexer", "jsonpath", "struct-diff", "devtools"],
  "orders": [
    { "id": 1001, "region": "ap-east", "amount": 268.5, "status": "PAID" },
    { "id": 1002, "region": "us-west", "amount": 49.0, "status": "PENDING" },
    { "id": 1003, "region": "ap-east", "amount": 1024.0, "status": "PAID" }
  ],
  "security": {
    "localOnly": true,
    "keychainManaged": true
  }
}`;

function formatByteSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
}

/**
 * JSON 格式化与大文件阅读主工作台（M1a）。
 *
 * 完整支持：文本/本地大文件解析、语法错误行列定位、美化/键排序/压缩/转义/去转义、
 * Rust 驱动虚拟树大纲、全文/JSONPath 查询跳转与双栏结构化 Diff。
 */
export function JsonWorkbench({ tabId }: JsonWorkbenchProps) {
  const settings = useAppStore((s) => s.settings);
  const upsertSnippet = useAppStore((s) => s.upsertSnippet);
  const pendingSnippetLoad = useAppStore((s) => s.pendingSnippetLoad);
  const consumePendingSnippet = useAppStore((s) => s.consumePendingSnippet);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [subView, setSubView] = useState<JsonSubView>("SPLIT");
  const [text, setText] = useState(SAMPLE_JSON);
  const [indent, setIndent] = useState<number>(settings.jsonDefaultIndent || 2);
  const [sortKeys, setSortKeys] = useState(false);

  const [docMeta, setDocMeta] = useState<JsonDocumentMeta | null>(null);
  const [syntaxError, setSyntaxError] = useState<{
    message: string;
    line?: number;
    column?: number;
    snippet?: string;
  } | null>(null);

  const [expandedPaths, setExpandedPaths] = useState<string[]>(["$"]);
  const [highlightedPath, setHighlightedPath] = useState<string | undefined>(undefined);

  const [queryMode, setQueryMode] = useState<JsonQueryMode>("JSONPATH");
  const [queryExpr, setQueryExpr] = useState("$.orders[?(@.amount > 100)].status");
  const [queryResult, setQueryResult] = useState<JsonQueryResult | null>(null);

  const parseAndIndex = useCallback(
    async (raw: string) => {
      if (!raw.trim()) {
        setDocMeta(null);
        setSyntaxError(null);
        setQueryResult(null);
        return;
      }
      try {
        const meta = await openJsonText(raw, tabId);
        setDocMeta(meta);
        setSyntaxError(null);
        setExpandedPaths(["$"]);
      } catch (err) {
        const normalized = normalizeIpcError(err);
        setSyntaxError({
          message: normalized.message,
          line: typeof normalized.details?.line === "number" ? normalized.details.line : undefined,
          column:
            typeof normalized.details?.column === "number" ? normalized.details.column : undefined,
          snippet:
            typeof normalized.details?.snippet === "string" ? normalized.details.snippet : undefined,
        });
      }
    },
    [tabId],
  );

  // 初始化或切换标签时自动解析默认示例
  useEffect(() => {
    void parseAndIndex(text);
    // 仅在 tabId 变化时初始化，避免每次击键重跑
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tabId]);

  // 响应侧栏点击 JSON 片段载入
  useEffect(() => {
    if (pendingSnippetLoad && pendingSnippetLoad.module === "JSON") {
      const content = pendingSnippetLoad.content;
      consumePendingSnippet();
      setText(content);
      setSubView("SPLIT");
      void parseAndIndex(content);
    }
  }, [pendingSnippetLoad, consumePendingSnippet, parseAndIndex]);

  const handleOpenFile = async () => {
    try {
      const picked = await pickOpenFilePath("JSON 文件", ["json", "jsonl", "txt"]);
      if (!picked) return;
      const meta = await openJsonFile(picked, tabId);
      setDocMeta(meta);
      setSyntaxError(null);
      setExpandedPaths(["$"]);

      if (meta.isLargeMode) {
        // 大文件自动切至虚拟树模式，避免把数十 MB 塞进 textarea 卡死 WebView
        setSubView("TREE");
        const previewChunk = await formatJsonDocument({
          documentId: meta.documentId,
          mode: "PRETTY",
          indent,
          sortKeys: false,
          lineOffset: 0,
          lineLimit: 300,
        });
        setText(
          `${previewChunk.content}\n\n// [大文件只读前 300 行预览，共 ${previewChunk.totalLines.toLocaleString()} 行，完整浏览请使用虚拟树视图]`,
        );
        notify({
          tone: "info",
          title: `已以大文件虚拟树模式打开（${formatByteSize(meta.byteLen)}）`,
          detail: `共 ${meta.nodeCount.toLocaleString()} 个节点，最大深度 ${meta.maxDepth}`,
        });
      } else {
        const fullChunk = await formatJsonDocument({
          documentId: meta.documentId,
          mode: "PRETTY",
          indent,
          sortKeys: false,
          lineOffset: 0,
          lineLimit: 0,
        });
        setText(fullChunk.content);
        notify({ tone: "success", title: "本地 JSON 文件已打开并建立索引" });
      }
    } catch (err) {
      notifyError(err, "打开 JSON 文件失败");
    }
  };

  const handleFormatAction = async (mode: JsonFormatMode, forceSortKeys?: boolean) => {
    const useSort = forceSortKeys ?? sortKeys;
    try {
      if (mode === "ESCAPE" || mode === "UNESCAPE") {
        const transformed = await transformRawJson({
          rawText: text,
          mode,
          indent,
          sortKeys: useSort,
        });
        setText(transformed);
        if (mode === "UNESCAPE") {
          void parseAndIndex(transformed);
        }
        notify({ tone: "success", title: mode === "ESCAPE" ? "已完成 JSON 转义" : "已完成去转义" });
        return;
      }

      const meta = await openJsonText(text, tabId);
      setDocMeta(meta);
      setSyntaxError(null);
      const chunk = await formatJsonDocument({
        documentId: meta.documentId,
        mode,
        indent,
        sortKeys: useSort,
        lineOffset: 0,
        lineLimit: meta.isLargeMode ? 1000 : 0,
      });
      setText(chunk.content);
      if (chunk.truncated) {
        notify({
          tone: "info",
          title: "大文档格式化结果已截取前 1000 行展示",
          detail: `完整共 ${chunk.totalLines.toLocaleString()} 行，推荐使用虚拟树检索`,
        });
      }
    } catch (err) {
      const normalized = normalizeIpcError(err);
      setSyntaxError({
        message: normalized.message,
        line: typeof normalized.details?.line === "number" ? normalized.details.line : undefined,
        column:
          typeof normalized.details?.column === "number" ? normalized.details.column : undefined,
        snippet:
          typeof normalized.details?.snippet === "string" ? normalized.details.snippet : undefined,
      });
    }
  };

  const handleRunQuery = async () => {
    if (!docMeta) {
      await parseAndIndex(text);
      return;
    }
    try {
      const res = await queryJsonDocument({
        documentId: docMeta.documentId,
        mode: queryMode,
        expression: queryExpr,
        limit: 200,
      });
      setQueryResult(res);
    } catch (err) {
      notifyError(err, "JSON 查询失败");
    }
  };

  const handleJumpToMatch = (path: string, ancestors: string[]) => {
    const merged = new Set([...expandedPaths, "$", ...ancestors]);
    setExpandedPaths(Array.from(merged));
    setHighlightedPath(path);
    if (subView === "DIFF") {
      setSubView("SPLIT");
    }
  };

  const handleSaveAsSnippet = async () => {
    if (!text.trim()) return;
    try {
      await upsertSnippet({
        module: "JSON",
        title: `JSON 片段 ${new Date().toLocaleTimeString()}`,
        content: text.slice(0, 16_000),
        tags: ["json"],
      });
    } catch (err) {
      notifyError(err, "保存片段失败");
    }
  };

  return (
    <main
      className="flex min-w-0 flex-1 flex-col overflow-hidden"
      style={{ backgroundColor: "var(--wa-bg)" }}
    >
      {/* 顶部工具栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex items-center gap-1">
          {(
            [
              ["SPLIT", "双栏编辑 + 树"],
              ["TREE", "纯虚拟树"],
              ["DIFF", "结构化 Diff"],
            ] as [JsonSubView, string][]
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setSubView(id)}
              className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium transition ${
                subView === id
                  ? "bg-blue-600 text-white"
                  : "opacity-75 hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
              }`}
            >
              {id === "DIFF" ? (
                <GitCompareArrows className="h-3.5 w-3.5" />
              ) : (
                <Braces className="h-3.5 w-3.5" />
              )}
              {label}
            </button>
          ))}
        </div>

        {subView !== "DIFF" && (
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => void handleOpenFile()}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <FolderOpen className="h-3.5 w-3.5 text-blue-500" />
              打开文件
            </button>

            <select
              value={indent}
              onChange={(e) => setIndent(Number(e.target.value))}
              className="rounded-md border px-1.5 py-1 text-[11px]"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              title="缩进空格数"
            >
              <option value={2}>2 空格</option>
              <option value={4}>4 空格</option>
            </select>

            <button
              type="button"
              onClick={() => void handleFormatAction("PRETTY")}
              className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-500"
            >
              <Sparkles className="h-3.5 w-3.5" />
              格式化
            </button>

            <button
              type="button"
              onClick={() => {
                const nextSort = !sortKeys;
                setSortKeys(nextSort);
                void handleFormatAction("PRETTY", nextSort);
              }}
              className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 ${
                sortKeys ? "border-blue-500 bg-blue-500/15 text-blue-600 dark:text-blue-300" : ""
              }`}
              style={sortKeys ? undefined : { borderColor: "var(--wa-border)" }}
              title="按键名排序格式化"
            >
              <ArrowDownAZ className="h-3.5 w-3.5" />
              键排序
            </button>

            <button
              type="button"
              onClick={() => void handleFormatAction("MINIFY")}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <Minimize className="h-3.5 w-3.5" />
              压缩
            </button>

            <button
              type="button"
              onClick={() => void handleFormatAction("ESCAPE")}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <Quote className="h-3.5 w-3.5" />
              转义
            </button>

            <button
              type="button"
              onClick={() => void handleFormatAction("UNESCAPE")}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <Unlink2 className="h-3.5 w-3.5" />
              去转义
            </button>

            <button
              type="button"
              onClick={() => {
                void navigator.clipboard.writeText(text);
                notify({ tone: "success", title: "已复制 JSON 文本" });
              }}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
              title="复制全文"
            >
              <Copy className="h-3.5 w-3.5" />
            </button>

            <button
              type="button"
              onClick={() => void handleSaveAsSnippet()}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
              title="保存到侧栏片段"
            >
              <BookmarkPlus className="h-3.5 w-3.5" />
            </button>
          </div>
        )}
      </div>

      {subView === "DIFF" ? (
        <JsonDiffPane currentSourceText={text} />
      ) : (
        <>
          {/* 检索与 JSONPath 工具条 */}
          <div
            className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-1.5 text-xs"
            style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
          >
            <select
              value={queryMode}
              onChange={(e) => setQueryMode(e.target.value as JsonQueryMode)}
              className="rounded-md border px-2 py-1 text-[11px] font-medium"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <option value="JSONPATH">JSONPath 查询</option>
              <option value="TEXT">全文关键词搜索</option>
            </select>

            <div
              className="flex min-w-[220px] flex-1 items-center gap-1.5 rounded-md border px-2.5 py-1"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <Search className="h-3.5 w-3.5 opacity-50" />
              <input
                value={queryExpr}
                onChange={(e) => setQueryExpr(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleRunQuery();
                }}
                placeholder={
                  queryMode === "JSONPATH"
                    ? "例如：$.orders[?(@.amount > 100)].status 或 $..id"
                    : "输入键名或值关键词..."
                }
                className="font-mono-code w-full bg-transparent text-xs outline-none"
              />
            </div>

            <button
              type="button"
              onClick={() => void handleRunQuery()}
              className="rounded-md bg-blue-600 px-3 py-1 text-xs font-medium text-white hover:bg-blue-500"
            >
              检索
            </button>

            {docMeta && (
              <div
                className="font-mono-code ml-auto flex items-center gap-2 text-[11px]"
                style={{ color: "var(--wa-text-muted)" }}
              >
                <FileJson className="h-3.5 w-3.5 text-emerald-500" />
                <span>{formatByteSize(docMeta.byteLen)}</span>
                <span>·</span>
                <span>{docMeta.nodeCount.toLocaleString()} 节点</span>
                <span>·</span>
                <span>深度 {docMeta.maxDepth}</span>
                {docMeta.isLargeMode && (
                  <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-amber-700 dark:text-amber-300">
                    大文件模式
                  </span>
                )}
              </div>
            )}
          </div>

          {/* 语法错误精准定位条 */}
          {syntaxError && (
            <div className="flex shrink-0 items-start gap-2 border-b border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-700 dark:text-rose-200">
              <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-rose-500" />
              <div className="min-w-0 flex-1">
                <div className="font-semibold">{syntaxError.message}</div>
                {syntaxError.snippet && (
                  <code className="font-mono-code mt-0.5 block truncate text-[11px] opacity-85">
                    第 {syntaxError.line} 行：{syntaxError.snippet}
                  </code>
                )}
              </div>
            </div>
          )}

          {/* 检索结果条 */}
          {queryResult && (
            <div
              className="max-h-36 shrink-0 overflow-auto border-b px-3 py-2 text-xs"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div className="mb-1 flex items-center justify-between text-[11px]">
                <span className="font-semibold">
                  命中 {queryResult.totalMatches} 条结果
                  {queryResult.truncated ? `（仅展示前 ${queryResult.matches.length} 条）` : ""}
                </span>
                <button
                  type="button"
                  onClick={() => setQueryResult(null)}
                  className="opacity-65 hover:opacity-100"
                >
                  收起结果
                </button>
              </div>
              {queryResult.matches.length === 0 ? (
                <div className="text-[11px] opacity-60">无匹配节点</div>
              ) : (
                <div className="space-y-0.5">
                  {queryResult.matches.map((m) => (
                    <button
                      key={`${m.path}-${m.matchKind}`}
                      type="button"
                      onClick={() => handleJumpToMatch(m.path, m.ancestorPaths)}
                      style={{ fontSize: `${Math.max(12, settings.editorFontSize - 1)}px` }}
                      className="font-mono-code flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-blue-500/10"
                    >
                      <span className="shrink-0 text-blue-600 dark:text-blue-400">{m.path}</span>
                      <span className="opacity-40">=</span>
                      <span className="truncate opacity-85">{m.preview}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* 主内容区：双栏或纯虚拟树 */}
          <div className="flex min-h-0 flex-1 overflow-hidden">
            {subView === "SPLIT" && (
              <div
                className="flex min-w-0 flex-1 flex-col border-r"
                style={{ borderColor: "var(--wa-border)" }}
              >
                <div
                  className="flex items-center justify-between border-b px-3 py-1.5 text-[11px]"
                  style={{
                    borderColor: "var(--wa-border)",
                    backgroundColor: "var(--wa-surface-muted)",
                  }}
                >
                  <span className="font-medium">原始 / 格式化文本（粘贴后点击解析或格式化）</span>
                  <button
                    type="button"
                    onClick={() => void parseAndIndex(text)}
                    className="rounded border px-2 py-0.5 hover:opacity-80"
                    style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
                  >
                    同步索引树
                  </button>
                </div>
                <textarea
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                  onBlur={() => void parseAndIndex(text)}
                  spellCheck={false}
                  placeholder="在此粘贴任意 JSON 文本，或点击顶部“打开文件”读取大 JSON..."
                  className="font-mono-code flex-1 resize-none p-3 text-xs leading-5 outline-none select-text"
                  style={{
                    backgroundColor: "var(--wa-surface)",
                    fontSize: `${settings.editorFontSize}px`,
                  }}
                />
              </div>
            )}

            <div className="flex min-w-0 flex-1 flex-col">
              {docMeta ? (
                <JsonTreePane
                  documentId={docMeta.documentId}
                  expandedPaths={expandedPaths}
                  onChangeExpanded={setExpandedPaths}
                  highlightedPath={highlightedPath}
                />
              ) : (
                <div className="flex flex-1 items-center justify-center text-xs opacity-60">
                  输入合法 JSON 或打开本地文件后，将在此展示虚拟树大纲
                </div>
              )}
            </div>
          </div>
        </>
      )}
    </main>
  );
}
