import { useMemo, useState } from "react";
import {
  Braces,
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  ExternalLink,
  Loader2,
  Plus,
  Search,
  Table2,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import type { EsFieldMeta, EsIndexSummary, EsRestResponse } from "@/lib/ipc/es";
import {
  buildEsSearchDsl,
  formatEsCellValue,
  parseEsSearchHits,
  type EsFilterClause,
  type EsFilterLogic,
  type EsFilterOp,
  type EsHitRow,
} from "./esQueryUtils";

interface EsDataBrowserPaneProps {
  indices: EsIndexSummary[];
  selectedIndex: string;
  onSelectIndex: (index: string) => void;
  fields: EsFieldMeta[];
  readOnly: boolean;
  fontSize: number;
  loading: boolean;
  response: EsRestResponse | null;
  onRunSearch: (index: string, dslJson: string) => Promise<void>;
  onDeleteDoc: (index: string, docId: string) => Promise<void>;
  onOpenDslInRest: (index: string, dslJson: string) => void;
  onOpenJsonInStudio: (rawJson: string) => void;
}

type ViewMode = "TABLE" | "JSON";

/**
 * 对标 Chrome `es-client` 的可视化数据浏览面板（多条件构造器 + 表格/JSON 双视图 + 文档详情与删除）。
 */
export function EsDataBrowserPane({
  indices,
  selectedIndex,
  onSelectIndex,
  fields,
  readOnly,
  fontSize,
  loading,
  response,
  onRunSearch,
  onDeleteDoc,
  onOpenDslInRest,
  onOpenJsonInStudio,
}: EsDataBrowserPaneProps) {
  const [clauses, setClauses] = useState<EsFilterClause[]>([]);
  const [sortField, setSortField] = useState("");
  const [sortOrder, setSortOrder] = useState<"desc" | "asc">("desc");
  const [pageSize, setPageSize] = useState(50);
  const [pageIndex, setPageIndex] = useState(0);
  const [viewMode, setViewMode] = useState<ViewMode>("TABLE");
  const [selectedHit, setSelectedHit] = useState<EsHitRow | null>(null);
  const [copiedId, setCopiedId] = useState(false);

  const visibleIndices = useMemo(
    () => indices.filter((i) => i.status !== "close"),
    [indices],
  );

  const parsed = useMemo(
    () => (response && response.ok ? parseEsSearchHits(response.body) : null),
    [response],
  );

  const currentDsl = useMemo(
    () =>
      buildEsSearchDsl({
        clauses,
        sortField,
        sortOrder,
        from: pageIndex * pageSize,
        size: pageSize,
      }),
    [clauses, sortField, sortOrder, pageIndex, pageSize],
  );

  const triggerQuery = (targetPage = 0, indexOverride?: string) => {
    const idx = indexOverride ?? selectedIndex;
    if (!idx) return;
    setPageIndex(targetPage);
    setSelectedHit(null);
    const dsl = buildEsSearchDsl({
      clauses,
      sortField,
      sortOrder,
      from: targetPage * pageSize,
      size: pageSize,
    });
    void onRunSearch(idx, dsl);
  };

  const addClause = () => {
    setClauses((prev) => [
      ...prev,
      {
        id: `c-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
        logic: "must",
        field: fields[0]?.path ?? "",
        op: "match",
        value: "",
      },
    ]);
  };

  const updateClause = (id: string, patch: Partial<EsFilterClause>) => {
    setClauses((prev) => prev.map((c) => (c.id === id ? { ...c, ...patch } : c)));
  };

  const removeClause = (id: string) => {
    setClauses((prev) => prev.filter((c) => c.id !== id));
  };

  const totalPages = parsed ? Math.max(1, Math.ceil(parsed.total / pageSize)) : 1;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {/* 顶部索引选择、排序、分页大小与视图模式控制栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={selectedIndex}
            onChange={(e) => {
              onSelectIndex(e.target.value);
              setClauses([]);
              setSortField("");
              if (e.target.value) triggerQuery(0, e.target.value);
            }}
            className="font-mono-code max-w-[260px] rounded-md border px-2 py-1 text-xs outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <option value="">选择要浏览的索引...</option>
            {visibleIndices.map((idx) => (
              <option key={idx.index} value={idx.index}>
                {idx.index} ({idx.docsCount.toLocaleString()})
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={addClause}
            disabled={!selectedIndex}
            className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80 disabled:opacity-40"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <Plus className="h-3.5 w-3.5" />
            条件
          </button>

          <div className="flex items-center gap-1">
            <span className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              排序
            </span>
            <input
              list="es-browser-fields-list"
              value={sortField}
              onChange={(e) => setSortField(e.target.value)}
              placeholder="字段（可选）"
              className="font-mono-code w-32 rounded border px-2 py-1 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            />
            <datalist id="es-browser-fields-list">
              {fields.map((f) => (
                <option key={f.path} value={f.path}>
                  {f.fieldType}
                </option>
              ))}
            </datalist>
            <select
              value={sortOrder}
              onChange={(e) => setSortOrder(e.target.value as "desc" | "asc")}
              className="rounded border px-1.5 py-1 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <option value="desc">DESC</option>
              <option value="asc">ASC</option>
            </select>
          </div>

          <select
            value={pageSize}
            onChange={(e) => setPageSize(Number(e.target.value))}
            className="rounded border px-1.5 py-1 text-xs outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <option value={20}>20 条/页</option>
            <option value={50}>50 条/页</option>
            <option value={100}>100 条/页</option>
            <option value={200}>200 条/页</option>
          </select>

          <button
            type="button"
            disabled={!selectedIndex || loading}
            onClick={() => triggerQuery(0)}
            className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
          >
            {loading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Search className="h-3.5 w-3.5" />}
            查询
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          {selectedIndex && (
            <button
              type="button"
              onClick={() => onOpenDslInRest(selectedIndex, currentDsl)}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] hover:opacity-80"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
              title="将当前可视化条件生成的 DSL 带入 REST 控制台编辑"
            >
              <Terminal className="h-3 w-3" />
              转至 REST
            </button>
          )}
          <div
            className="inline-flex overflow-hidden rounded-md border"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <button
              type="button"
              onClick={() => setViewMode("TABLE")}
              className={`inline-flex items-center gap-1 px-2 py-1 text-[11px] font-medium ${
                viewMode === "TABLE" ? "bg-blue-600 text-white" : "opacity-75 hover:opacity-100"
              }`}
            >
              <Table2 className="h-3 w-3" />
              表格
            </button>
            <button
              type="button"
              onClick={() => setViewMode("JSON")}
              className={`inline-flex items-center gap-1 px-2 py-1 text-[11px] font-medium ${
                viewMode === "JSON" ? "bg-blue-600 text-white" : "opacity-75 hover:opacity-100"
              }`}
            >
              <Braces className="h-3 w-3" />
              JSON
            </button>
          </div>
        </div>
      </div>

      {/* 可视化 Bool 过滤条件行 */}
      {clauses.length > 0 && (
        <div
          className="shrink-0 space-y-1.5 border-b px-3 py-2 text-xs"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          {clauses.map((c) => (
            <div key={c.id} className="flex flex-wrap items-center gap-1.5">
              <select
                value={c.logic}
                onChange={(e) => updateClause(c.id, { logic: e.target.value as EsFilterLogic })}
                className="rounded border px-2 py-1 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                <option value="must">must (且)</option>
                <option value="should">should (或)</option>
                <option value="must_not">must_not (非)</option>
              </select>

              <input
                list="es-browser-fields-list"
                value={c.field}
                onChange={(e) => updateClause(c.id, { field: e.target.value })}
                placeholder="字段名（如 status / user.id）"
                className="font-mono-code w-48 rounded border px-2 py-1 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />

              <select
                value={c.op}
                onChange={(e) => updateClause(c.id, { op: e.target.value as EsFilterOp })}
                className="rounded border px-2 py-1 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                <option value="match">match (分词匹配)</option>
                <option value="term">term (精确匹配)</option>
                <option value="match_phrase">match_phrase (短语)</option>
                <option value="wildcard">wildcard (模糊 *)</option>
                <option value="prefix">prefix (前缀)</option>
                <option value="gte">range &gt;=</option>
                <option value="lte">range &lt;=</option>
                <option value="exists">exists (字段存在)</option>
              </select>

              {c.op !== "exists" && (
                <input
                  value={c.value}
                  onChange={(e) => updateClause(c.id, { value: e.target.value })}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") triggerQuery(0);
                  }}
                  placeholder="输入匹配值..."
                  className="font-mono-code min-w-[180px] flex-1 rounded border px-2 py-1 text-xs outline-none"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              )}

              <button
                type="button"
                onClick={() => removeClause(c.id)}
                className="rounded p-1 text-rose-500 hover:bg-rose-500/15"
                title="移除此条件"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}

      {/* 命中摘要与翻页栏 */}
      {response && (
        <div
          className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 text-xs"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div className="flex flex-wrap items-center gap-2.5">
            <span
              className={`font-mono-code rounded px-1.5 py-0.5 text-[11px] font-semibold ${
                response.ok
                  ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                  : "bg-rose-500/15 text-rose-700 dark:text-rose-300"
              }`}
            >
              HTTP {response.status}
            </span>
            {parsed && (
              <>
                <span>
                  命中 <strong>{parsed.total.toLocaleString()}</strong>
                  {parsed.totalRelation === "gte" ? "+" : ""} 条
                </span>
                <span className="font-mono-code" style={{ color: "var(--wa-text-muted)" }}>
                  took {parsed.tookMs} ms · HTTP {response.durationMs} ms
                </span>
              </>
            )}
          </div>

          <div className="flex items-center gap-2">
            {parsed && (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  disabled={pageIndex <= 0 || loading}
                  onClick={() => triggerQuery(pageIndex - 1)}
                  className="rounded border p-1 hover:opacity-80 disabled:opacity-35"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  <ChevronLeft className="h-3.5 w-3.5" />
                </button>
                <span className="font-mono-code px-1 text-[11px]">
                  {pageIndex + 1} / {totalPages}
                </span>
                <button
                  type="button"
                  disabled={pageIndex + 1 >= totalPages || loading}
                  onClick={() => triggerQuery(pageIndex + 1)}
                  className="rounded border p-1 hover:opacity-80 disabled:opacity-35"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  <ChevronRight className="h-3.5 w-3.5" />
                </button>
              </div>
            )}
            <button
              type="button"
              onClick={() => onOpenJsonInStudio(response.body)}
              className="inline-flex items-center gap-1 rounded border border-blue-500/40 bg-blue-500/10 px-2 py-0.5 text-[11px] text-blue-600 hover:bg-blue-500/20 dark:text-blue-300"
            >
              <ExternalLink className="h-3 w-3" />
              在 JSON 工具阅读
            </button>
          </div>
        </div>
      )}

      {/* 主展示区：表格视图 / JSON 视图 + 可选右侧单行文档详情 */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        {!response ? (
          <div
            className="flex flex-1 items-center justify-center text-xs"
            style={{ color: "var(--wa-text-muted)" }}
          >
            选择一个索引并点击「查询」浏览文档数据
          </div>
        ) : !response.ok || viewMode === "JSON" || !parsed ? (
          <pre
            className="font-mono-code min-h-0 flex-1 overflow-auto p-3 leading-relaxed select-text"
            style={{ backgroundColor: "var(--wa-surface)", fontSize: `${fontSize}px` }}
          >
            {response.body}
          </pre>
        ) : (
          <div
            className="min-h-0 min-w-0 flex-1 overflow-auto"
            style={{ backgroundColor: "var(--wa-surface)", fontSize: `${fontSize}px` }}
          >
            <table className="w-full border-collapse text-left">
              <thead>
                <tr
                  className="sticky top-0 z-10 border-b text-xs"
                  style={{
                    backgroundColor: "var(--wa-surface-muted)",
                    borderColor: "var(--wa-border)",
                  }}
                >
                  <th className="w-40 border-r px-2.5 py-1.5 font-semibold" style={{ borderColor: "var(--wa-border)" }}>
                    _id
                  </th>
                  {parsed.columns.map((col) => (
                    <th
                      key={col}
                      className="max-w-[240px] truncate border-r px-2.5 py-1.5 font-semibold"
                      style={{ borderColor: "var(--wa-border)" }}
                      title={col}
                    >
                      {col}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {parsed.hits.length === 0 ? (
                  <tr>
                    <td
                      colSpan={parsed.columns.length + 1}
                      className="py-10 text-center text-xs"
                      style={{ color: "var(--wa-text-muted)" }}
                    >
                      当前条件下无命中文档
                    </td>
                  </tr>
                ) : (
                  parsed.hits.map((hit) => {
                    const active = selectedHit?.id === hit.id && selectedHit.index === hit.index;
                    return (
                      <tr
                        key={`${hit.index}-${hit.id}`}
                        onClick={() => setSelectedHit(hit)}
                        className={`cursor-pointer border-b transition-colors ${
                          active ? "bg-blue-500/15" : "hover:bg-blue-500/5"
                        }`}
                        style={{ borderColor: "var(--wa-border)" }}
                      >
                        <td
                          className="font-mono-code max-w-[180px] truncate border-r px-2.5 py-1.5 text-blue-600 dark:text-blue-300"
                          style={{ borderColor: "var(--wa-border)" }}
                          title={hit.id}
                        >
                          {hit.id}
                        </td>
                        {parsed.columns.map((col) => {
                          const text = formatEsCellValue(hit.source[col]);
                          return (
                            <td
                              key={`${hit.id}-${col}`}
                              className="font-mono-code max-w-[240px] truncate border-r px-2.5 py-1.5"
                              style={{ borderColor: "var(--wa-border)" }}
                              title={text}
                            >
                              {text}
                            </td>
                          );
                        })}
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
          </div>
        )}

        {/* 单条文档 `_source` 详情抽屉 */}
        {selectedHit && viewMode === "TABLE" && (
          <aside
            className="flex w-[400px] shrink-0 flex-col border-l"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <div
              className="flex shrink-0 items-center justify-between gap-2 border-b px-3 py-2 text-xs"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <div className="min-w-0">
                <div className="font-mono-code truncate font-semibold" title={selectedHit.id}>
                  _id: {selectedHit.id}
                </div>
                <div className="font-mono-code truncate text-[10px]" style={{ color: "var(--wa-text-muted)" }}>
                  {selectedHit.index}
                  {selectedHit.score !== null ? ` · _score ${selectedHit.score}` : ""}
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard.writeText(
                      JSON.stringify(selectedHit.source, null, 2),
                    );
                    setCopiedId(true);
                    setTimeout(() => setCopiedId(false), 1200);
                  }}
                  className="rounded border p-1 hover:opacity-80"
                  style={{ borderColor: "var(--wa-border)" }}
                  title="复制 _source JSON"
                >
                  {copiedId ? (
                    <Check className="h-3.5 w-3.5 text-emerald-500" />
                  ) : (
                    <Copy className="h-3.5 w-3.5" />
                  )}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    onOpenJsonInStudio(JSON.stringify(selectedHit.source, null, 2))
                  }
                  className="rounded border p-1 text-blue-500 hover:bg-blue-500/15"
                  style={{ borderColor: "var(--wa-border)" }}
                  title="在 JSON 工具阅读"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                </button>
                {!readOnly && (
                  <button
                    type="button"
                    onClick={() =>
                      void onDeleteDoc(selectedHit.index || selectedIndex, selectedHit.id)
                    }
                    className="rounded border border-rose-500/40 p-1 text-rose-500 hover:bg-rose-500/15"
                    title="删除此文档（PROD 触发二次确认）"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setSelectedHit(null)}
                  className="rounded p-1 opacity-70 hover:opacity-100"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
            <pre
              className="font-mono-code min-h-0 flex-1 overflow-auto p-3 leading-relaxed select-text"
              style={{ backgroundColor: "var(--wa-bg)", fontSize: `${fontSize}px` }}
            >
              {JSON.stringify(selectedHit.source, null, 2)}
            </pre>
          </aside>
        )}
      </div>
    </div>
  );
}
