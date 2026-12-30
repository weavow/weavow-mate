import { useMemo, useState } from "react";
import {
  Braces,
  ExternalLink,
  Eye,
  FileCode2,
  Loader2,
  Lock,
  Play,
  Plus,
  RefreshCw,
  Search,
  Terminal,
  Trash2,
  Unlock,
  X,
} from "lucide-react";
import type { EsIndexAction, EsIndexDetail, EsIndexSummary } from "@/lib/ipc/es";
import { formatEsBytes } from "./esQueryUtils";

interface EsIndicesPaneProps {
  indices: EsIndexSummary[];
  loading: boolean;
  readOnly: boolean;
  fontSize: number;
  selectedDetail: EsIndexDetail | null;
  loadingDetail: boolean;
  onRefresh: () => void;
  onSelectIndexDetail: (index: string) => void;
  onBrowseIndex: (index: string) => void;
  onOpenIndexInRest: (index: string) => void;
  onIndexAction: (index: string, action: EsIndexAction) => Promise<void>;
  onCreateIndex: (indexName: string, bodyJson: string) => Promise<void>;
  onOpenJsonInStudio: (rawJson: string) => void;
}

type DetailTab = "FIELDS" | "MAPPING" | "SETTINGS" | "ALIASES";

/**
 * Elasticsearch 索引管理视图（对标 `es-client` 索引页：检索、开闭、刷新、新建、删除与 Mapping/Settings 检查器）。
 */
export function EsIndicesPane({
  indices,
  loading,
  readOnly,
  fontSize,
  selectedDetail,
  loadingDetail,
  onRefresh,
  onSelectIndexDetail,
  onBrowseIndex,
  onOpenIndexInRest,
  onIndexAction,
  onCreateIndex,
  onOpenJsonInStudio,
}: EsIndicesPaneProps) {
  const [keyword, setKeyword] = useState("");
  const [showSystem, setShowSystem] = useState(false);
  const [detailTab, setDetailTab] = useState<DetailTab>("FIELDS");

  const [createOpen, setCreateOpen] = useState(false);
  const [newIndexName, setNewIndexName] = useState("");
  const [newShards, setNewShards] = useState(1);
  const [newReplicas, setNewReplicas] = useState(1);
  const [newMappingBody, setNewMappingBody] = useState("");
  const [creating, setCreating] = useState(false);

  const filtered = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return indices.filter((item) => {
      if (!showSystem && item.isSystem) return false;
      if (!kw) return true;
      return (
        item.index.toLowerCase().includes(kw) ||
        item.aliases.some((a) => a.toLowerCase().includes(kw))
      );
    });
  }, [indices, keyword, showSystem]);

  const handleSubmitCreate = async () => {
    const name = newIndexName.trim();
    if (!name) return;
    setCreating(true);
    try {
      let body: Record<string, unknown> = {
        settings: {
          number_of_shards: newShards,
          number_of_replicas: newReplicas,
        },
      };
      if (newMappingBody.trim()) {
        const parsed = JSON.parse(newMappingBody) as Record<string, unknown>;
        body = { ...body, ...parsed };
      }
      await onCreateIndex(name, JSON.stringify(body, null, 2));
      setCreateOpen(false);
      setNewIndexName("");
      setNewMappingBody("");
    } finally {
      setCreating(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* 左侧索引列表主区 */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <div
          className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
          style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
        >
          <div className="flex flex-wrap items-center gap-2">
            <div
              className="flex w-64 items-center gap-1.5 rounded-md border px-2 py-1"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <Search className="h-3.5 w-3.5 opacity-50" />
              <input
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder="搜索索引名或别名..."
                className="w-full bg-transparent text-xs outline-none"
              />
            </div>

            <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px]">
              <input
                type="checkbox"
                checked={showSystem}
                onChange={(e) => setShowSystem(e.target.checked)}
                className="accent-blue-600"
              />
              显示系统索引（.开头）
            </label>

            <span className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              共 {filtered.length} / {indices.length} 个索引
            </span>
          </div>

          <div className="flex items-center gap-1.5">
            {!readOnly && (
              <button
                type="button"
                onClick={() => setCreateOpen((v) => !v)}
                className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-500"
              >
                {createOpen ? <X className="h-3.5 w-3.5" /> : <Plus className="h-3.5 w-3.5" />}
                新建索引
              </button>
            )}
            <button
              type="button"
              disabled={loading}
              onClick={onRefresh}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80 disabled:opacity-40"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
              刷新
            </button>
          </div>
        </div>

        {/* 折叠新建索引表单 */}
        {createOpen && !readOnly && (
          <div
            className="shrink-0 space-y-2 border-b p-3 text-xs"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <div className="flex flex-wrap items-center gap-2">
              <input
                value={newIndexName}
                onChange={(e) => setNewIndexName(e.target.value)}
                placeholder="新索引名称（小写字母/数字/连字符，如 logs-2026）"
                className="font-mono-code min-w-[240px] flex-1 rounded-md border px-2.5 py-1 outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
              <label className="flex items-center gap-1">
                <span>主分片</span>
                <input
                  type="number"
                  min={1}
                  max={64}
                  value={newShards}
                  onChange={(e) => setNewShards(Number(e.target.value) || 1)}
                  className="font-mono-code w-16 rounded border px-1.5 py-1 text-right outline-none"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </label>
              <label className="flex items-center gap-1">
                <span>副本</span>
                <input
                  type="number"
                  min={0}
                  max={10}
                  value={newReplicas}
                  onChange={(e) => setNewReplicas(Number(e.target.value) || 0)}
                  className="font-mono-code w-16 rounded border px-1.5 py-1 text-right outline-none"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </label>
              <button
                type="button"
                disabled={creating || !newIndexName.trim()}
                onClick={() => void handleSubmitCreate()}
                className="rounded-md bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
              >
                {creating ? "创建中..." : "确认创建"}
              </button>
            </div>
            <textarea
              rows={2}
              value={newMappingBody}
              onChange={(e) => setNewMappingBody(e.target.value)}
              placeholder='可选自定义 JSON（例如 {"mappings": {"properties": {"title": {"type": "text"}}}}）'
              className="font-mono-code w-full resize-y rounded-md border px-2.5 py-1.5 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
          </div>
        )}

        {/* 索引数据表 */}
        <div
          className="min-h-0 flex-1 overflow-auto"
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
                <th className="px-3 py-2 font-semibold">索引名称（Index / Topic）</th>
                <th className="w-20 px-2 py-2 font-semibold">状态</th>
                <th className="w-20 px-2 py-2 text-right font-semibold">分片</th>
                <th className="w-28 px-2 py-2 text-right font-semibold">文档数</th>
                <th className="w-24 px-2 py-2 text-right font-semibold">体积</th>
                <th className="w-48 px-3 py-2 text-right font-semibold">快捷操作</th>
              </tr>
            </thead>
            <tbody>
              {filtered.length === 0 ? (
                <tr>
                  <td
                    colSpan={6}
                    className="py-10 text-center text-xs"
                    style={{ color: "var(--wa-text-muted)" }}
                  >
                    {loading ? "正在加载索引列表..." : "暂无匹配的索引"}
                  </td>
                </tr>
              ) : (
                filtered.map((item) => {
                  const dotColor =
                    item.health === "green"
                      ? "bg-emerald-500"
                      : item.health === "yellow"
                        ? "bg-amber-500"
                        : item.health === "red"
                          ? "bg-rose-500"
                          : "bg-slate-400";
                  const selected = selectedDetail?.index === item.index;
                  return (
                    <tr
                      key={item.index}
                      onClick={() => onSelectIndexDetail(item.index)}
                      className={`cursor-pointer border-b transition-colors ${
                        selected ? "bg-blue-500/12" : "hover:bg-blue-500/5"
                      }`}
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <td className="px-3 py-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className={`h-2 w-2 shrink-0 rounded-full ${dotColor}`} title={item.health} />
                          <span className="font-mono-code font-medium select-text">{item.index}</span>
                          {item.aliases.map((alias) => (
                            <span
                              key={alias}
                              className="rounded bg-blue-500/15 px-1.5 py-0.2 text-[10px] text-blue-600 dark:text-blue-300"
                            >
                              @{alias}
                            </span>
                          ))}
                        </div>
                      </td>
                      <td className="px-2 py-2 text-xs">
                        <span
                          className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                            item.status === "open"
                              ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                              : "bg-slate-500/20 text-slate-500"
                          }`}
                        >
                          {item.status}
                        </span>
                      </td>
                      <td className="font-mono-code px-2 py-2 text-right text-xs">
                        {item.pri}/{item.rep}
                      </td>
                      <td className="font-mono-code px-2 py-2 text-right text-xs">
                        {item.docsCount.toLocaleString()}
                      </td>
                      <td className="font-mono-code px-2 py-2 text-right text-xs">
                        {formatEsBytes(item.storeSizeBytes)}
                      </td>
                      <td
                        className="px-3 py-2 text-right"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => onBrowseIndex(item.index)}
                            className="inline-flex items-center gap-1 rounded border border-blue-500/40 bg-blue-500/10 px-2 py-0.5 text-[11px] font-medium text-blue-600 hover:bg-blue-500/20 dark:text-blue-300"
                            title="进入数据浏览查看文档"
                          >
                            <Eye className="h-3 w-3" />
                            数据
                          </button>
                          <button
                            type="button"
                            onClick={() => onOpenIndexInRest(item.index)}
                            className="rounded border p-1 opacity-75 hover:opacity-100"
                            style={{ borderColor: "var(--wa-border)" }}
                            title="在 REST 控制台查询此索引"
                          >
                            <Terminal className="h-3 w-3" />
                          </button>
                          {!readOnly && (
                            <>
                              <button
                                type="button"
                                onClick={() => void onIndexAction(item.index, "REFRESH")}
                                className="rounded border p-1 opacity-75 hover:opacity-100"
                                style={{ borderColor: "var(--wa-border)" }}
                                title="刷新索引 (_refresh)"
                              >
                                <Play className="h-3 w-3 text-emerald-500" />
                              </button>
                              <button
                                type="button"
                                onClick={() =>
                                  void onIndexAction(
                                    item.index,
                                    item.status === "open" ? "CLOSE" : "OPEN",
                                  )
                                }
                                className="rounded border p-1 opacity-75 hover:opacity-100"
                                style={{ borderColor: "var(--wa-border)" }}
                                title={item.status === "open" ? "关闭索引 (_close)" : "打开索引 (_open)"}
                              >
                                {item.status === "open" ? (
                                  <Lock className="h-3 w-3 text-amber-500" />
                                ) : (
                                  <Unlock className="h-3 w-3 text-emerald-500" />
                                )}
                              </button>
                              <button
                                type="button"
                                onClick={() => void onIndexAction(item.index, "DELETE")}
                                className="rounded border border-rose-500/40 p-1 text-rose-500 hover:bg-rose-500/15"
                                title="删除索引（PROD 环境将触发二次确认）"
                              >
                                <Trash2 className="h-3 w-3" />
                              </button>
                            </>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* 右侧 Mapping / Settings / Aliases 抽屉 */}
      {selectedDetail && (
        <aside
          className="flex w-[420px] shrink-0 flex-col border-l"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div
            className="flex shrink-0 items-center justify-between border-b px-3 py-2 text-xs"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <div className="flex min-w-0 items-center gap-1.5">
              <FileCode2 className="h-3.5 w-3.5 shrink-0 text-blue-500" />
              <span className="font-mono-code truncate font-semibold" title={selectedDetail.index}>
                {selectedDetail.index}
              </span>
            </div>
            <button
              type="button"
              onClick={() =>
                onOpenJsonInStudio(
                  detailTab === "SETTINGS"
                    ? selectedDetail.settingsJson
                    : detailTab === "ALIASES"
                      ? selectedDetail.aliasesJson
                      : selectedDetail.mappingJson,
                )
              }
              className="inline-flex shrink-0 items-center gap-1 rounded border px-2 py-0.5 text-[11px] hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
              title="在 JSON 工具虚拟树中打开"
            >
              <ExternalLink className="h-3 w-3" />
              JSON 树
            </button>
          </div>

          <div
            className="flex shrink-0 items-center gap-1 border-b px-2 py-1 text-xs"
            style={{ borderColor: "var(--wa-border)" }}
          >
            {(
              [
                ["FIELDS", `字段 (${selectedDetail.fields.length})`],
                ["MAPPING", "Mapping"],
                ["SETTINGS", "Settings"],
                ["ALIASES", "Aliases"],
              ] as [DetailTab, string][]
            ).map(([t, label]) => (
              <button
                key={t}
                type="button"
                onClick={() => setDetailTab(t)}
                className={`rounded px-2 py-1 font-medium ${
                  detailTab === t
                    ? "bg-blue-600/15 text-blue-600 dark:text-blue-300"
                    : "opacity-75 hover:opacity-100"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="min-h-0 flex-1 overflow-auto p-3">
            {loadingDetail ? (
              <div className="flex items-center justify-center py-8 text-xs opacity-60">
                <Loader2 className="mr-2 h-4 w-4 animate-spin" />
                加载索引元数据...
              </div>
            ) : detailTab === "FIELDS" ? (
              selectedDetail.fields.length === 0 ? (
                <div className="py-8 text-center text-xs" style={{ color: "var(--wa-text-muted)" }}>
                  该索引尚未定义 Mapping 字段
                </div>
              ) : (
                <div className="space-y-1">
                  {selectedDetail.fields.map((f) => (
                    <div
                      key={f.path}
                      className="flex items-center justify-between gap-2 rounded border px-2.5 py-1 text-xs"
                      style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                    >
                      <span className="font-mono-code truncate select-text">{f.path}</span>
                      <span className="font-mono-code shrink-0 rounded bg-blue-500/15 px-1.5 py-0.2 text-[10px] text-blue-600 dark:text-blue-300">
                        {f.fieldType}
                      </span>
                    </div>
                  ))}
                </div>
              )
            ) : (
              <pre
                className="font-mono-code overflow-auto rounded-lg border p-2.5 leading-relaxed select-text"
                style={{
                  backgroundColor: "var(--wa-bg)",
                  borderColor: "var(--wa-border)",
                  fontSize: `${fontSize}px`,
                }}
              >
                {detailTab === "MAPPING"
                  ? selectedDetail.mappingJson
                  : detailTab === "SETTINGS"
                    ? selectedDetail.settingsJson
                    : selectedDetail.aliasesJson}
              </pre>
            )}
          </div>
          <div
            className="flex shrink-0 items-center justify-between border-t px-3 py-1.5 text-[11px]"
            style={{ borderColor: "var(--wa-border)", color: "var(--wa-text-muted)" }}
          >
            <span className="inline-flex items-center gap-1">
              <Braces className="h-3 w-3" />
              字段自动同步至数据浏览筛选器
            </span>
          </div>
        </aside>
      )}
    </div>
  );
}
