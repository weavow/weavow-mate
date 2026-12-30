import { useState } from "react";
import {
  BookmarkPlus,
  Braces,
  Check,
  Copy,
  ExternalLink,
  History,
  Loader2,
  Play,
  Sparkles,
} from "lucide-react";
import type { QueryHistoryItem } from "@/lib/ipc/db";
import type { EsRestResponse } from "@/lib/ipc/es";
import { ES_REST_PRESETS, formatEsBytes } from "./esQueryUtils";

interface EsRestConsolePaneProps {
  method: string;
  onChangeMethod: (m: string) => void;
  path: string;
  onChangePath: (p: string) => void;
  body: string;
  onChangeBody: (b: string) => void;
  running: boolean;
  response: EsRestResponse | null;
  errorText: string | null;
  history: QueryHistoryItem[];
  fontSize: number;
  onExecute: () => void;
  onSaveSnippet: () => void;
  onRefreshHistory: () => void;
  onOpenJsonInStudio: (rawJson: string) => void;
}

const HTTP_METHODS = ["GET", "POST", "PUT", "DELETE", "HEAD"] as const;

/**
 * Elasticsearch REST / DSL 开发者控制台（对标 Chrome `es-client` 高级查询与 Kibana DevTools）。
 */
export function EsRestConsolePane({
  method,
  onChangeMethod,
  path,
  onChangePath,
  body,
  onChangeBody,
  running,
  response,
  errorText,
  history,
  fontSize,
  onExecute,
  onSaveSnippet,
  onRefreshHistory,
  onOpenJsonInStudio,
}: EsRestConsolePaneProps) {
  const [historyOpen, setHistoryOpen] = useState(false);
  const [copiedResp, setCopiedResp] = useState(false);

  const handleFormatBody = () => {
    if (!body.trim()) return;
    try {
      const parsed: unknown = JSON.parse(body);
      onChangeBody(JSON.stringify(parsed, null, 2));
    } catch {
      // 非单对象 JSON（例如 _bulk NDJSON）保持原样
    }
  };

  const applyHistoryItem = (item: QueryHistoryItem) => {
    const lines = item.statement.split("\n");
    const header = lines[0]?.trim() ?? "";
    const spaceIdx = header.indexOf(" ");
    if (spaceIdx > 0) {
      onChangeMethod(header.slice(0, spaceIdx).toUpperCase());
      onChangePath(header.slice(spaceIdx + 1).trim());
      onChangeBody(lines.slice(1).join("\n"));
    }
    setHistoryOpen(false);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {/* 顶部请求栏：Method + Path + 预设模板 + 执行 */}
      <div
        className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
      >
        <select
          value={method}
          onChange={(e) => onChangeMethod(e.target.value)}
          className={`font-mono-code rounded-md border px-2 py-1 font-semibold outline-none ${
            method === "DELETE"
              ? "border-rose-500/50 bg-rose-500/15 text-rose-600 dark:text-rose-300"
              : method === "POST" || method === "PUT"
                ? "border-amber-500/50 bg-amber-500/15 text-amber-700 dark:text-amber-300"
                : "border-emerald-500/50 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
          }`}
        >
          {HTTP_METHODS.map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </select>

        <input
          value={path}
          onChange={(e) => onChangePath(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey || !body.trim())) {
              e.preventDefault();
              onExecute();
            }
          }}
          placeholder="/_search 或 /orders-2026/_search"
          className="font-mono-code min-w-[240px] flex-1 rounded-md border px-2.5 py-1 outline-none"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        />

        <select
          value=""
          onChange={(e) => {
            const preset = ES_REST_PRESETS[Number(e.target.value)];
            if (!preset) return;
            onChangeMethod(preset.method);
            onChangePath(preset.path);
            onChangeBody(preset.body);
          }}
          className="max-w-[180px] rounded-md border px-2 py-1 text-xs outline-none"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <option value="">常用命令模板...</option>
          {ES_REST_PRESETS.map((p, i) => (
            <option key={p.label} value={i}>
              {p.label}
            </option>
          ))}
        </select>

        <button
          type="button"
          disabled={running || !path.trim()}
          onClick={onExecute}
          className="inline-flex items-center gap-1 rounded-md bg-emerald-600 px-3 py-1 font-medium text-white hover:bg-emerald-500 disabled:opacity-40"
        >
          {running ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Play className="h-3.5 w-3.5" />}
          执行 (⌘↵)
        </button>

        <button
          type="button"
          onClick={handleFormatBody}
          className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          title="美化请求 JSON"
        >
          <Braces className="h-3.5 w-3.5" />
          格式化
        </button>

        <button
          type="button"
          onClick={onSaveSnippet}
          className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          title="保存当前请求为常用片段"
        >
          <BookmarkPlus className="h-3.5 w-3.5" />
          存片段
        </button>

        <button
          type="button"
          onClick={() => {
            const next = !historyOpen;
            setHistoryOpen(next);
            if (next) onRefreshHistory();
          }}
          className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 ${
            historyOpen ? "border-blue-500 bg-blue-500/15 text-blue-600 dark:text-blue-300" : ""
          }`}
          style={historyOpen ? undefined : { backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <History className="h-3.5 w-3.5" />
          历史
        </button>
      </div>

      {/* 左右双栏：左 DSL 请求体 + 右响应视图 */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        {/* 左栏请求体 */}
        <div
          className="flex min-h-0 w-[44%] min-w-[300px] flex-col border-r"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div
            className="flex shrink-0 items-center justify-between border-b px-3 py-1.5 text-[11px]"
            style={{ borderColor: "var(--wa-border)", color: "var(--wa-text-muted)" }}
          >
            <span>Request Body（JSON DSL / NDJSON）</span>
            <span className="inline-flex items-center gap-1">
              <Sparkles className="h-3 w-3 text-blue-500" />
              ⌘+Enter 快捷发送
            </span>
          </div>
          <textarea
            value={body}
            onChange={(e) => onChangeBody(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                e.preventDefault();
                onExecute();
              }
            }}
            placeholder='{"query": {"match_all": {}}, "size": 20}'
            spellCheck={false}
            className="font-mono-code min-h-0 flex-1 resize-none bg-transparent p-3 leading-relaxed outline-none"
            style={{ fontSize: `${fontSize}px` }}
          />
        </div>

        {/* 右栏响应结果 */}
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <div
            className="flex shrink-0 items-center justify-between gap-2 border-b px-3 py-1.5 text-xs"
            style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
          >
            <div className="flex items-center gap-2">
              {response ? (
                <>
                  <span
                    className={`font-mono-code rounded px-1.5 py-0.5 text-[11px] font-semibold ${
                      response.ok
                        ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                        : "bg-rose-500/15 text-rose-700 dark:text-rose-300"
                    }`}
                  >
                    HTTP {response.status}
                  </span>
                  <span className="font-mono-code text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                    {response.durationMs} ms · {formatEsBytes(response.sizeBytes)}
                  </span>
                </>
              ) : (
                <span style={{ color: "var(--wa-text-muted)" }}>响应结果</span>
              )}
            </div>

            {response && (
              <div className="flex items-center gap-1.5">
                {response.isJson && (
                  <button
                    type="button"
                    onClick={() => onOpenJsonInStudio(response.body)}
                    className="inline-flex items-center gap-1 rounded border border-blue-500/40 bg-blue-500/10 px-2 py-0.5 text-[11px] text-blue-600 hover:bg-blue-500/20 dark:text-blue-300"
                  >
                    <ExternalLink className="h-3 w-3" />
                    JSON 树阅读
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard.writeText(response.body);
                    setCopiedResp(true);
                    setTimeout(() => setCopiedResp(false), 1200);
                  }}
                  className="inline-flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] hover:opacity-80"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                >
                  {copiedResp ? (
                    <Check className="h-3 w-3 text-emerald-500" />
                  ) : (
                    <Copy className="h-3 w-3" />
                  )}
                  {copiedResp ? "已复制" : "复制"}
                </button>
              </div>
            )}
          </div>

          <div
            className="min-h-0 flex-1 overflow-auto p-3"
            style={{ backgroundColor: "var(--wa-surface)" }}
          >
            {errorText ? (
              <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-700 dark:text-rose-200">
                <div className="font-semibold">请求执行失败</div>
                <pre className="font-mono-code mt-1 whitespace-pre-wrap select-text">
                  {errorText}
                </pre>
              </div>
            ) : response ? (
              <pre
                className="font-mono-code whitespace-pre-wrap break-words leading-relaxed select-text"
                style={{ fontSize: `${fontSize}px` }}
              >
                {response.body}
              </pre>
            ) : (
              <div
                className="flex h-full items-center justify-center text-xs"
                style={{ color: "var(--wa-text-muted)" }}
              >
                选择左侧命令模板或输入 REST 路径与 DSL，按 ⌘+Enter 执行
              </div>
            )}
          </div>
        </div>

        {/* 可选右侧历史抽屉 */}
        {historyOpen && (
          <aside
            className="flex w-72 shrink-0 flex-col border-l"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <div
              className="border-b px-3 py-2 text-xs font-semibold"
              style={{ borderColor: "var(--wa-border)" }}
            >
              脱敏执行历史（{history.length}）
            </div>
            <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-2">
              {history.length === 0 ? (
                <div className="py-8 text-center text-xs" style={{ color: "var(--wa-text-muted)" }}>
                  暂无执行历史
                </div>
              ) : (
                history.map((item) => (
                  <div
                    key={item.id}
                    onClick={() => applyHistoryItem(item)}
                    className="cursor-pointer rounded-lg border p-2 text-xs hover:border-blue-500/40"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  >
                    <div className="flex items-center justify-between text-[10px]">
                      <span
                        className={`rounded px-1 py-0.2 font-semibold ${
                          item.status.startsWith("HTTP 2")
                            ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                            : "bg-rose-500/15 text-rose-600 dark:text-rose-300"
                        }`}
                      >
                        {item.status}
                      </span>
                      <span style={{ color: "var(--wa-text-muted)" }}>{item.durationMs} ms</span>
                    </div>
                    <pre className="font-mono-code mt-1 truncate text-[11px]">
                      {item.statement.split("\n")[0]}
                    </pre>
                  </div>
                ))
              )}
            </div>
          </aside>
        )}
      </div>
    </div>
  );
}
