import { useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Folder,
  FolderOpen,
  Key,
  Loader2,
  Plus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import type {
  RedisKeyMutation,
  RedisKeyType,
  RedisNamespaceNode,
  RedisSessionInfo,
} from "@/lib/ipc/redis";

interface KeyNamespaceTreeProps {
  session: RedisSessionInfo | null;
  pattern: string;
  onChangePattern: (p: string) => void;
  delimiter: string;
  onChangeDelimiter: (d: string) => void;
  tree: RedisNamespaceNode[];
  loadedCount: number;
  finished: boolean;
  scanning: boolean;
  selectedKey: string | null;
  onScanReset: (patternOverride?: string, delimOverride?: string) => void;
  onScanMore: () => void;
  onSelectKey: (key: string) => void;
  onCreateKey: (key: string, mutation: RedisKeyMutation) => Promise<void>;
}

const TYPE_BADGE: Record<RedisKeyType, { label: string; cls: string }> = {
  STRING: { label: "STR", cls: "bg-blue-500/15 text-blue-600 dark:text-blue-300" },
  HASH: { label: "HASH", cls: "bg-purple-500/15 text-purple-600 dark:text-purple-300" },
  LIST: { label: "LIST", cls: "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300" },
  SET: { label: "SET", cls: "bg-amber-500/15 text-amber-700 dark:text-amber-300" },
  ZSET: { label: "ZSET", cls: "bg-rose-500/15 text-rose-600 dark:text-rose-300" },
  STREAM: { label: "STRM", cls: "bg-cyan-500/15 text-cyan-600 dark:text-cyan-300" },
  UNKNOWN: { label: "UNK", cls: "bg-slate-500/15 text-slate-500" },
};

function formatShortTtl(ttl: number | undefined): string {
  if (ttl === undefined || ttl === -1) return "∞";
  if (ttl < 0) return "exp";
  if (ttl < 60) return `${ttl}s`;
  if (ttl < 3600) return `${Math.floor(ttl / 60)}m`;
  if (ttl < 86400) return `${Math.floor(ttl / 3600)}h`;
  return `${Math.floor(ttl / 86400)}d`;
}

/**
 * 基于 `SCAN` 渐进扫描构建的 Redis 命名空间树面板（支持分隔符切换、模糊过滤、翻页加载与新建 Key）。
 */
export function KeyNamespaceTree({
  session,
  pattern,
  onChangePattern,
  delimiter,
  onChangeDelimiter,
  tree,
  loadedCount,
  finished,
  scanning,
  selectedKey,
  onScanReset,
  onScanMore,
  onSelectKey,
  onCreateKey,
}: KeyNamespaceTreeProps) {
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [createOpen, setCreateOpen] = useState(false);
  const [newKeyName, setNewKeyName] = useState("");
  const [newKeyType, setNewKeyType] = useState<"STRING" | "HASH" | "LIST" | "SET" | "ZSET">(
    "STRING",
  );
  const [newField, setNewField] = useState("");
  const [newScore, setNewScore] = useState("1");
  const [newValue, setNewValue] = useState("");
  const [newTtl, setNewTtl] = useState("");
  const [creating, setCreating] = useState(false);

  const handleSubmitCreate = async () => {
    const k = newKeyName.trim();
    if (!k) return;
    setCreating(true);
    try {
      let mutation: RedisKeyMutation;
      if (newKeyType === "STRING") {
        const ttlNum = newTtl.trim() ? Number(newTtl.trim()) : undefined;
        mutation = {
          op: "SET_STRING",
          value: newValue,
          ttlSeconds: ttlNum && ttlNum > 0 ? ttlNum : undefined,
        };
      } else if (newKeyType === "HASH") {
        mutation = { op: "HSET", field: newField.trim() || "field1", value: newValue };
      } else if (newKeyType === "LIST") {
        mutation = { op: "RPUSH", value: newValue };
      } else if (newKeyType === "SET") {
        mutation = { op: "SADD", member: newValue };
      } else {
        mutation = { op: "ZADD", member: newValue, score: Number(newScore) || 0 };
      }
      await onCreateKey(k, mutation);
      setCreateOpen(false);
      setNewKeyName("");
      setNewField("");
      setNewValue("");
      setNewTtl("");
    } finally {
      setCreating(false);
    }
  };

  if (!session) {
    return (
      <div
        className="flex w-72 shrink-0 flex-col items-center justify-center border-r px-4 text-center text-xs"
        style={{
          backgroundColor: "var(--wa-surface)",
          borderColor: "var(--wa-border)",
          color: "var(--wa-text-muted)",
        }}
      >
        <Key className="mb-2 h-6 w-6 opacity-40" />
        <p>连接 Redis 后在此通过 SCAN 安全浏览命名空间树</p>
      </div>
    );
  }

  const renderNodes = (nodes: RedisNamespaceNode[], depth: number) =>
    nodes.map((node) => {
      if (!node.isLeaf) {
        const isOpen = !!expanded[node.fullPath];
        return (
          <div key={`dir:${node.fullPath}`}>
            <button
              type="button"
              onClick={() =>
                setExpanded((prev) => ({ ...prev, [node.fullPath]: !prev[node.fullPath] }))
              }
              style={{ paddingLeft: `${depth * 14 + 6}px` }}
              className="flex w-full items-center justify-between gap-1.5 rounded px-1.5 py-1 text-left text-xs hover:bg-black/5 dark:hover:bg-white/5"
            >
              <div className="flex min-w-0 items-center gap-1">
                {isOpen ? (
                  <ChevronDown className="h-3 w-3 shrink-0 opacity-60" />
                ) : (
                  <ChevronRight className="h-3 w-3 shrink-0 opacity-60" />
                )}
                {isOpen ? (
                  <FolderOpen className="h-3.5 w-3.5 shrink-0 text-amber-500" />
                ) : (
                  <Folder className="h-3.5 w-3.5 shrink-0 text-amber-500" />
                )}
                <span className="truncate font-medium" title={node.fullPath}>
                  {node.name}
                </span>
              </div>
              <span
                className="font-mono-code shrink-0 rounded px-1 text-[10px]"
                style={{
                  backgroundColor: "var(--wa-surface-muted)",
                  color: "var(--wa-text-muted)",
                }}
              >
                {node.keyCount}
              </span>
            </button>
            {isOpen && renderNodes(node.children, depth + 1)}
          </div>
        );
      }

      const badge = TYPE_BADGE[node.keyType ?? "UNKNOWN"];
      const active = selectedKey === node.fullPath;
      return (
        <button
          key={`key:${node.fullPath}`}
          type="button"
          onClick={() => onSelectKey(node.fullPath)}
          style={{ paddingLeft: `${depth * 14 + 10}px` }}
          className={`flex w-full items-center justify-between gap-1.5 rounded px-1.5 py-1 text-left text-xs transition ${
            active
              ? "bg-blue-500/15 font-medium text-blue-600 dark:text-blue-300"
              : "hover:bg-black/5 dark:hover:bg-white/5"
          }`}
          title={node.fullPath}
        >
          <div className="flex min-w-0 items-center gap-1.5">
            <span className={`font-mono-code shrink-0 rounded px-1 py-0.2 text-[9px] font-semibold ${badge.cls}`}>
              {badge.label}
            </span>
            <span className="font-mono-code truncate">{node.name}</span>
          </div>
          <span
            className="font-mono-code shrink-0 text-[10px]"
            style={{ color: "var(--wa-text-muted)" }}
          >
            {formatShortTtl(node.ttlSeconds)}
          </span>
        </button>
      );
    });

  return (
    <aside
      className="flex w-72 shrink-0 flex-col border-r"
      style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
    >
      {/* SCAN 匹配与分隔符控制栏 */}
      <div className="space-y-1.5 border-b p-2" style={{ borderColor: "var(--wa-border)" }}>
        <div className="flex items-center gap-1">
          <div
            className="flex min-w-0 flex-1 items-center gap-1 rounded-md border px-2 py-1"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            <Search className="h-3.5 w-3.5 shrink-0 opacity-50" />
            <input
              value={pattern}
              onChange={(e) => onChangePattern(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") onScanReset(pattern, delimiter);
              }}
              placeholder="SCAN MATCH（如 user:*）"
              className="font-mono-code w-full bg-transparent text-xs outline-none"
            />
          </div>
          <button
            type="button"
            disabled={scanning}
            onClick={() => onScanReset(pattern, delimiter)}
            title="重新 SCAN 扫描"
            className="rounded-md border p-1.5 hover:opacity-80 disabled:opacity-40"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} />
          </button>
          {!session.readOnly && (
            <button
              type="button"
              onClick={() => setCreateOpen((v) => !v)}
              title="新建 Key"
              className="rounded-md bg-blue-600 p-1.5 text-white hover:bg-blue-500"
            >
              {createOpen ? <X className="h-3.5 w-3.5" /> : <Plus className="h-3.5 w-3.5" />}
            </button>
          )}
        </div>

        <div className="flex items-center justify-between text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
          <span>
            已扫描 <strong>{loadedCount}</strong> / {session.dbSize} Keys
          </span>
          <label className="flex items-center gap-1">
            <span>分隔符</span>
            <select
              value={delimiter}
              onChange={(e) => {
                onChangeDelimiter(e.target.value);
                onScanReset(pattern, e.target.value);
              }}
              className="rounded border px-1 py-0.2 text-[11px] outline-none"
              style={{
                backgroundColor: "var(--wa-bg)",
                borderColor: "var(--wa-border)",
                color: "var(--wa-text)",
              }}
            >
              <option value=":">:</option>
              <option value="/">/</option>
              <option value=".">.</option>
              <option value="">平铺</option>
            </select>
          </label>
        </div>
      </div>

      {/* 折叠式新建 Key 表单 */}
      {createOpen && !session.readOnly && (
        <div
          className="space-y-2 border-b p-2.5 text-xs"
          style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
        >
          <div className="flex items-center justify-between font-semibold">
            <span>新建 Redis Key</span>
            <select
              value={newKeyType}
              onChange={(e) =>
                setNewKeyType(e.target.value as "STRING" | "HASH" | "LIST" | "SET" | "ZSET")
              }
              className="rounded border px-1.5 py-0.5 text-[11px]"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <option value="STRING">STRING</option>
              <option value="HASH">HASH</option>
              <option value="LIST">LIST</option>
              <option value="SET">SET</option>
              <option value="ZSET">ZSET</option>
            </select>
          </div>
          <input
            value={newKeyName}
            onChange={(e) => setNewKeyName(e.target.value)}
            placeholder="Key 名称（如 app:cache:token）"
            className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
          {newKeyType === "HASH" && (
            <input
              value={newField}
              onChange={(e) => setNewField(e.target.value)}
              placeholder="初始 Field 名称"
              className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            />
          )}
          {newKeyType === "ZSET" && (
            <input
              type="number"
              value={newScore}
              onChange={(e) => setNewScore(e.target.value)}
              placeholder="初始 Score（数字）"
              className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            />
          )}
          <input
            value={newValue}
            onChange={(e) => setNewValue(e.target.value)}
            placeholder="初始值 / 成员内容"
            className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
          {newKeyType === "STRING" && (
            <input
              type="number"
              value={newTtl}
              onChange={(e) => setNewTtl(e.target.value)}
              placeholder="可选 TTL（秒，留空为永不过期）"
              className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            />
          )}
          <button
            type="button"
            disabled={creating || !newKeyName.trim()}
            onClick={() => void handleSubmitCreate()}
            className="w-full rounded bg-blue-600 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
          >
            {creating ? "创建中..." : "确认创建"}
          </button>
        </div>
      )}

      {/* 命名空间树滚动区 */}
      <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
        {tree.length === 0 ? (
          <div className="py-10 text-center text-xs" style={{ color: "var(--wa-text-muted)" }}>
            {scanning ? "正在执行 SCAN..." : "当前过滤条件下无匹配 Key"}
          </div>
        ) : (
          renderNodes(tree, 0)
        )}
      </div>

      {/* 渐进翻页加载按钮 */}
      {!finished && (
        <div className="shrink-0 border-t p-2" style={{ borderColor: "var(--wa-border)" }}>
          <button
            type="button"
            disabled={scanning}
            onClick={onScanMore}
            className="flex w-full items-center justify-center gap-1.5 rounded-md border py-1 text-xs font-medium hover:opacity-80 disabled:opacity-40"
            style={{ borderColor: "var(--wa-border)" }}
          >
            {scanning && <Loader2 className="h-3 w-3 animate-spin" />}
            继续 SCAN 加载更多
          </button>
        </div>
      )}
    </aside>
  );
}
