import { useEffect, useState } from "react";
import {
  Braces,
  Check,
  Clock,
  Copy,
  Edit3,
  ExternalLink,
  Loader2,
  Plus,
  RefreshCw,
  Save,
  Trash2,
} from "lucide-react";
import type { RedisKeyMutation, RedisKeyValue } from "@/lib/ipc/redis";

interface RedisValueEditorProps {
  keyValue: RedisKeyValue | null;
  loading: boolean;
  readOnly: boolean;
  fontSize: number;
  onRefresh: () => void;
  onLoadMore: () => void;
  onMutate: (key: string, mutation: RedisKeyMutation) => Promise<void>;
  onOpenJsonInStudio: (rawJson: string) => void;
}

/**
 * Redis 多数据结构可视化查看与编辑工作区（String / Hash / List / Set / ZSet / Stream + TTL / 重命名 / 删除）。
 */
export function RedisValueEditor({
  keyValue,
  loading,
  readOnly,
  fontSize,
  onRefresh,
  onLoadMore,
  onMutate,
  onOpenJsonInStudio,
}: RedisValueEditorProps) {
  const [stringDraft, setStringDraft] = useState("");
  const [ttlDraft, setTtlDraft] = useState("");
  const [renaming, setRenaming] = useState(false);
  const [renameDraft, setRenameDraft] = useState("");
  const [copiedKey, setCopiedKey] = useState(false);

  // 集合型新增条目表单状态
  const [addField, setAddField] = useState("");
  const [addValue, setAddValue] = useState("");
  const [addScore, setAddScore] = useState("1");
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!keyValue) return;
    setStringDraft(keyValue.stringValue ?? "");
    setTtlDraft(keyValue.ttlSeconds >= 0 ? String(keyValue.ttlSeconds) : "");
    setRenameDraft(keyValue.key);
    setRenaming(false);
  }, [keyValue]);

  if (!keyValue) {
    return (
      <div
        className="flex flex-1 items-center justify-center text-xs"
        style={{ color: "var(--wa-text-muted)" }}
      >
        {loading ? (
          <span className="inline-flex items-center gap-1.5">
            <Loader2 className="h-4 w-4 animate-spin" />
            正在读取 Key 内容...
          </span>
        ) : (
          "在左侧命名空间树点击任意 Key 查看或编辑值内容"
        )}
      </div>
    );
  }

  const runMutation = async (mutation: RedisKeyMutation) => {
    setSubmitting(true);
    try {
      await onMutate(keyValue.key, mutation);
    } finally {
      setSubmitting(false);
    }
  };

  const canParseAsJson = (() => {
    if (keyValue.keyType !== "STRING") return false;
    const t = stringDraft.trim();
    if (!(t.startsWith("{") || t.startsWith("["))) return false;
    try {
      JSON.parse(t);
      return true;
    } catch {
      return false;
    }
  })();

  const handleFormatStringJson = () => {
    try {
      const parsed: unknown = JSON.parse(stringDraft);
      setStringDraft(JSON.stringify(parsed, null, 2));
    } catch {
      // 非 JSON 忽略
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {/* 顶部 Key 元信息、TTL 与操作栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
          <span className="font-mono-code rounded bg-blue-500/15 px-1.5 py-0.5 text-[11px] font-semibold text-blue-600 dark:text-blue-300">
            {keyValue.keyType}
          </span>

          {renaming ? (
            <div className="flex items-center gap-1">
              <input
                autoFocus
                value={renameDraft}
                onChange={(e) => setRenameDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && renameDraft.trim()) {
                    void runMutation({ op: "RENAME", newKey: renameDraft.trim() });
                    setRenaming(false);
                  } else if (e.key === "Escape") {
                    setRenaming(false);
                  }
                }}
                className="font-mono-code w-64 rounded border px-2 py-0.5 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
              <button
                type="button"
                onClick={() => {
                  if (renameDraft.trim()) {
                    void runMutation({ op: "RENAME", newKey: renameDraft.trim() });
                    setRenaming(false);
                  }
                }}
                className="rounded bg-blue-600 px-2 py-0.5 text-[11px] text-white"
              >
                确定
              </button>
            </div>
          ) : (
            <span className="font-mono-code truncate font-semibold select-text" title={keyValue.key}>
              {keyValue.key}
            </span>
          )}

          <button
            type="button"
            onClick={() => {
              void navigator.clipboard.writeText(keyValue.key);
              setCopiedKey(true);
              setTimeout(() => setCopiedKey(false), 1200);
            }}
            className="rounded p-1 opacity-70 hover:opacity-100"
            title="复制 Key 名称"
          >
            {copiedKey ? <Check className="h-3.5 w-3.5 text-emerald-500" /> : <Copy className="h-3.5 w-3.5" />}
          </button>

          {keyValue.encoding && (
            <span
              className="font-mono-code rounded px-1.5 py-0.5 text-[10px]"
              style={{ backgroundColor: "var(--wa-surface-muted)", color: "var(--wa-text-muted)" }}
            >
              {keyValue.encoding} · 长度 {keyValue.totalLen}
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {/* TTL 控制 */}
          <div className="flex items-center gap-1 rounded-md border px-1.5 py-0.5" style={{ borderColor: "var(--wa-border)" }}>
            <Clock className="h-3 w-3 opacity-60" />
            <span className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              TTL:
            </span>
            <input
              type="number"
              disabled={readOnly}
              value={ttlDraft}
              onChange={(e) => setTtlDraft(e.target.value)}
              placeholder="永不过期"
              className="font-mono-code w-20 bg-transparent text-xs outline-none disabled:opacity-60"
            />
            {!readOnly && (
              <>
                <button
                  type="button"
                  disabled={submitting || !ttlDraft.trim()}
                  onClick={() => void runMutation({ op: "EXPIRE", ttlSeconds: Number(ttlDraft) })}
                  className="rounded bg-blue-600/15 px-1.5 py-0.5 text-[10px] font-medium text-blue-600 hover:bg-blue-600/25 disabled:opacity-40 dark:text-blue-300"
                >
                  设置
                </button>
                {keyValue.ttlSeconds >= 0 && (
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={() => void runMutation({ op: "PERSIST" })}
                    className="rounded px-1 py-0.5 text-[10px] opacity-75 hover:opacity-100"
                    title="移除过期时间（PERSIST）"
                  >
                    永驻
                  </button>
                )}
              </>
            )}
          </div>

          <button
            type="button"
            onClick={onRefresh}
            disabled={loading}
            className="rounded-md border p-1.5 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
            title="刷新当前 Key"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>

          {!readOnly && (
            <>
              <button
                type="button"
                onClick={() => setRenaming((v) => !v)}
                className="rounded-md border p-1.5 hover:opacity-80"
                style={{ borderColor: "var(--wa-border)" }}
                title="重命名 Key"
              >
                <Edit3 className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                disabled={submitting}
                onClick={() => void runMutation({ op: "DEL" })}
                className="rounded-md border border-rose-500/40 bg-rose-500/10 p-1.5 text-rose-600 hover:bg-rose-500/20 dark:text-rose-300"
                title="删除 Key（PROD 环境将触发二次确认）"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            </>
          )}
        </div>
      </div>

      {/* 按数据类型渲染主体编辑区 */}
      <div className="min-h-0 flex-1 overflow-auto p-3" style={{ fontSize: `${fontSize}px` }}>
        {keyValue.keyType === "STRING" && (
          <div className="flex h-full flex-col gap-2">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <div className="flex items-center gap-1.5">
                {canParseAsJson && (
                  <>
                    <button
                      type="button"
                      onClick={handleFormatStringJson}
                      className="inline-flex items-center gap-1 rounded-md border px-2 py-1 text-xs hover:opacity-80"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <Braces className="h-3.5 w-3.5 text-blue-500" />
                      美化 JSON
                    </button>
                    <button
                      type="button"
                      onClick={() => onOpenJsonInStudio(stringDraft)}
                      className="inline-flex items-center gap-1 rounded-md border border-blue-500/40 bg-blue-500/10 px-2 py-1 text-xs text-blue-600 hover:bg-blue-500/20 dark:text-blue-300"
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                      在 JSON 工具阅读
                    </button>
                  </>
                )}
              </div>
              {!readOnly && (
                <button
                  type="button"
                  disabled={submitting}
                  onClick={() =>
                    void runMutation({
                      op: "SET_STRING",
                      value: stringDraft,
                      ttlSeconds: keyValue.ttlSeconds > 0 ? keyValue.ttlSeconds : undefined,
                    })
                  }
                  className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-3 py-1 text-xs font-medium text-white hover:bg-blue-500 disabled:opacity-40"
                >
                  <Save className="h-3.5 w-3.5" />
                  保存修改
                </button>
              )}
            </div>
            <textarea
              readOnly={readOnly}
              value={stringDraft}
              onChange={(e) => setStringDraft(e.target.value)}
              className="font-mono-code min-h-[220px] flex-1 resize-none rounded-lg border p-3 leading-relaxed outline-none"
              style={{
                backgroundColor: "var(--wa-surface)",
                borderColor: "var(--wa-border)",
                fontSize: `${fontSize}px`,
              }}
            />
          </div>
        )}

        {keyValue.keyType === "HASH" && (
          <div className="space-y-3">
            {!readOnly && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <input
                  value={addField}
                  onChange={(e) => setAddField(e.target.value)}
                  placeholder="Field 字段名"
                  className="font-mono-code w-48 rounded border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                />
                <input
                  value={addValue}
                  onChange={(e) => setAddValue(e.target.value)}
                  placeholder="Value 字段值"
                  className="font-mono-code min-w-[200px] flex-1 rounded border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                />
                <button
                  type="button"
                  disabled={submitting || !addField.trim()}
                  onClick={() => {
                    void runMutation({ op: "HSET", field: addField.trim(), value: addValue }).then(
                      () => {
                        setAddField("");
                        setAddValue("");
                      },
                    );
                  }}
                  className="inline-flex items-center gap-1 rounded bg-blue-600 px-2.5 py-1 font-medium text-white disabled:opacity-40"
                >
                  <Plus className="h-3.5 w-3.5" />
                  HSET 写入
                </button>
              </div>
            )}

            <div className="overflow-hidden rounded-lg border" style={{ borderColor: "var(--wa-border)" }}>
              <table className="w-full border-collapse text-left">
                <thead>
                  <tr
                    className="border-b text-xs"
                    style={{
                      backgroundColor: "var(--wa-surface-muted)",
                      borderColor: "var(--wa-border)",
                    }}
                  >
                    <th className="w-1/3 px-3 py-1.5 font-semibold">Field</th>
                    <th className="px-3 py-1.5 font-semibold">Value</th>
                    {!readOnly && <th className="w-16 px-2 py-1.5 text-right">操作</th>}
                  </tr>
                </thead>
                <tbody>
                  {(keyValue.hashEntries ?? []).map((entry) => (
                    <tr
                      key={entry.field}
                      className="border-b hover:bg-blue-500/5"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <td className="font-mono-code px-3 py-1.5 align-top font-medium select-text">
                        {entry.field}
                      </td>
                      <td className="font-mono-code break-all px-3 py-1.5 align-top select-text">
                        {entry.value}
                      </td>
                      {!readOnly && (
                        <td className="px-2 py-1.5 text-right">
                          <button
                            type="button"
                            onClick={() => void runMutation({ op: "HDEL", field: entry.field })}
                            className="rounded p-1 text-rose-500 hover:bg-rose-500/15"
                            title="HDEL 删除字段"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}

        {keyValue.keyType === "LIST" && (
          <div className="space-y-3">
            {!readOnly && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <input
                  value={addValue}
                  onChange={(e) => setAddValue(e.target.value)}
                  placeholder="新元素文本..."
                  className="font-mono-code min-w-[220px] flex-1 rounded border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                />
                <button
                  type="button"
                  disabled={submitting || !addValue}
                  onClick={() =>
                    void runMutation({ op: "LPUSH", value: addValue }).then(() => setAddValue(""))
                  }
                  className="rounded border px-2.5 py-1 font-medium hover:opacity-80 disabled:opacity-40"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  LPUSH 头部插入
                </button>
                <button
                  type="button"
                  disabled={submitting || !addValue}
                  onClick={() =>
                    void runMutation({ op: "RPUSH", value: addValue }).then(() => setAddValue(""))
                  }
                  className="rounded bg-blue-600 px-2.5 py-1 font-medium text-white disabled:opacity-40"
                >
                  RPUSH 尾部追加
                </button>
              </div>
            )}

            <div className="space-y-1">
              {(keyValue.listItems ?? []).map((item, idx) => (
                <div
                  key={`${idx}-${item}`}
                  className="flex items-center justify-between gap-2 rounded-lg border px-3 py-1.5"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2.5">
                    <span className="font-mono-code text-xs opacity-50">[{idx}]</span>
                    <span className="font-mono-code break-all select-text">{item}</span>
                  </div>
                  {!readOnly && (
                    <button
                      type="button"
                      onClick={() => void runMutation({ op: "LREM", count: 1, value: item })}
                      className="rounded p-1 text-rose-500 hover:bg-rose-500/15"
                      title="移除 1 个匹配元素 (LREM)"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              ))}
            </div>
          </div>
        )}

        {keyValue.keyType === "SET" && (
          <div className="space-y-3">
            {!readOnly && (
              <div className="flex items-center gap-2 text-xs">
                <input
                  value={addValue}
                  onChange={(e) => setAddValue(e.target.value)}
                  placeholder="新 Set 成员..."
                  className="font-mono-code flex-1 rounded border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                />
                <button
                  type="button"
                  disabled={submitting || !addValue}
                  onClick={() =>
                    void runMutation({ op: "SADD", member: addValue }).then(() => setAddValue(""))
                  }
                  className="inline-flex items-center gap-1 rounded bg-blue-600 px-2.5 py-1 font-medium text-white disabled:opacity-40"
                >
                  <Plus className="h-3.5 w-3.5" />
                  SADD 添加
                </button>
              </div>
            )}
            <div className="space-y-1">
              {(keyValue.setMembers ?? []).map((member) => (
                <div
                  key={member}
                  className="flex items-center justify-between gap-2 rounded-lg border px-3 py-1.5"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                >
                  <span className="font-mono-code break-all select-text">{member}</span>
                  {!readOnly && (
                    <button
                      type="button"
                      onClick={() => void runMutation({ op: "SREM", member })}
                      className="rounded p-1 text-rose-500 hover:bg-rose-500/15"
                      title="SREM 移除成员"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              ))}
            </div>
          </div>
        )}

        {keyValue.keyType === "ZSET" && (
          <div className="space-y-3">
            {!readOnly && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <input
                  type="number"
                  step="any"
                  value={addScore}
                  onChange={(e) => setAddScore(e.target.value)}
                  placeholder="Score"
                  className="font-mono-code w-28 rounded border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                />
                <input
                  value={addValue}
                  onChange={(e) => setAddValue(e.target.value)}
                  placeholder="Member 成员..."
                  className="font-mono-code min-w-[200px] flex-1 rounded border px-2 py-1 outline-none"
                  style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                />
                <button
                  type="button"
                  disabled={submitting || !addValue}
                  onClick={() =>
                    void runMutation({
                      op: "ZADD",
                      member: addValue,
                      score: Number(addScore) || 0,
                    }).then(() => setAddValue(""))
                  }
                  className="inline-flex items-center gap-1 rounded bg-blue-600 px-2.5 py-1 font-medium text-white disabled:opacity-40"
                >
                  <Plus className="h-3.5 w-3.5" />
                  ZADD 写入
                </button>
              </div>
            )}

            <div className="overflow-hidden rounded-lg border" style={{ borderColor: "var(--wa-border)" }}>
              <table className="w-full border-collapse text-left">
                <thead>
                  <tr
                    className="border-b text-xs"
                    style={{
                      backgroundColor: "var(--wa-surface-muted)",
                      borderColor: "var(--wa-border)",
                    }}
                  >
                    <th className="w-32 px-3 py-1.5 font-semibold">Score</th>
                    <th className="px-3 py-1.5 font-semibold">Member</th>
                    {!readOnly && <th className="w-16 px-2 py-1.5 text-right">操作</th>}
                  </tr>
                </thead>
                <tbody>
                  {(keyValue.zsetMembers ?? []).map((entry) => (
                    <tr
                      key={entry.member}
                      className="border-b hover:bg-blue-500/5"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <td className="font-mono-code px-3 py-1.5 font-semibold text-blue-600 dark:text-blue-300">
                        {entry.score}
                      </td>
                      <td className="font-mono-code break-all px-3 py-1.5 select-text">
                        {entry.member}
                      </td>
                      {!readOnly && (
                        <td className="px-2 py-1.5 text-right">
                          <button
                            type="button"
                            onClick={() => void runMutation({ op: "ZREM", member: entry.member })}
                            className="rounded p-1 text-rose-500 hover:bg-rose-500/15"
                            title="ZREM 移除成员"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}

        {keyValue.keyType === "STREAM" && (
          <div className="space-y-2">
            {(keyValue.streamEntries ?? []).map((entry) => (
              <div
                key={entry.id}
                className="rounded-lg border p-2.5"
                style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
              >
                <div className="font-mono-code mb-1 text-xs font-semibold text-cyan-600 dark:text-cyan-300">
                  ID: {entry.id}
                </div>
                <div className="space-y-0.5 text-xs">
                  {entry.fields.map((f, i) => (
                    <div key={`${entry.id}-${i}`} className="font-mono-code">
                      <span className="opacity-70">{f.field}:</span> {f.value}
                    </div>
                  ))}
                </div>
              </div>
            ))}
          </div>
        )}

        {!keyValue.finished && (
          <div className="mt-3 text-center">
            <button
              type="button"
              onClick={onLoadMore}
              className="rounded-md border px-3 py-1 text-xs hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              加载更多元素
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
