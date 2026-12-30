import { useMemo, useState } from "react";
import {
  Eye,
  Loader2,
  Plus,
  RefreshCw,
  Search,
  Send,
  Settings2,
  Trash2,
} from "lucide-react";
import type {
  KafkaCreateTopicInput,
  KafkaTopicDetail,
  KafkaTopicSummary,
} from "@/lib/ipc/kafka";
import { formatKafkaConfigHint } from "./kafkaUtils";

interface KafkaTopicsPaneProps {
  topics: KafkaTopicSummary[];
  loadingList: boolean;
  includeInternal: boolean;
  onToggleInternal: (next: boolean) => void;
  onRefreshList: () => void;
  selectedTopic: string | null;
  topicDetail: KafkaTopicDetail | null;
  loadingDetail: boolean;
  onSelectTopic: (name: string) => void;
  onCreateTopic: (input: KafkaCreateTopicInput) => Promise<boolean>;
  onDeleteTopic: (name: string) => Promise<void>;
  onBrowseTopic: (name: string, partition?: number) => void;
  onProduceToTopic: (name: string) => void;
  readOnly: boolean;
  editorFontSize: number;
}

/** Kafka Topics 管理面板：左侧可搜索 Topic 列表 + 新建，右侧分区水位与配置项检视。 */
export function KafkaTopicsPane({
  topics,
  loadingList,
  includeInternal,
  onToggleInternal,
  onRefreshList,
  selectedTopic,
  topicDetail,
  loadingDetail,
  onSelectTopic,
  onCreateTopic,
  onDeleteTopic,
  onBrowseTopic,
  onProduceToTopic,
  readOnly,
  editorFontSize,
}: KafkaTopicsPaneProps) {
  const [keyword, setKeyword] = useState("");
  const [configKeyword, setConfigKeyword] = useState("");
  const [detailTab, setDetailTab] = useState<"PARTITIONS" | "CONFIGS">("PARTITIONS");
  const [showCreate, setShowCreate] = useState(false);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newPartitions, setNewPartitions] = useState(3);
  const [newReplicas, setNewReplicas] = useState(1);
  const [newRetentionMs, setNewRetentionMs] = useState("");

  const filteredTopics = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    if (!q) return topics;
    return topics.filter((t) => t.name.toLowerCase().includes(q));
  }, [topics, keyword]);

  const filteredConfigs = useMemo(() => {
    if (!topicDetail) return [];
    const q = configKeyword.trim().toLowerCase();
    if (!q) return topicDetail.configs;
    return topicDetail.configs.filter(
      (c) => c.name.toLowerCase().includes(q) || (c.value ?? "").toLowerCase().includes(q),
    );
  }, [topicDetail, configKeyword]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newName.trim()) return;
    setCreating(true);
    try {
      const configs = newRetentionMs.trim()
        ? [{ key: "retention.ms", value: newRetentionMs.trim() }]
        : [];
      const ok = await onCreateTopic({
        name: newName.trim(),
        numPartitions: Math.max(1, Number(newPartitions) || 1),
        replicationFactor: Math.max(1, Number(newReplicas) || 1),
        configs,
      });
      if (ok) {
        setNewName("");
        setNewRetentionMs("");
        setShowCreate(false);
      }
    } finally {
      setCreating(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* 左侧 Topic 列表 */}
      <div
        className="flex w-80 shrink-0 flex-col border-r"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="space-y-2 border-b p-2.5" style={{ borderColor: "var(--wa-border)" }}>
          <div className="flex items-center gap-1.5">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 opacity-50" />
              <input
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder="筛选 Topic 名称..."
                className="w-full rounded-md border py-1 pr-2 pl-7 text-xs outline-none focus:ring-1 focus:ring-blue-500"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
            </div>
            <button
              type="button"
              onClick={onRefreshList}
              disabled={loadingList}
              title="刷新 Topic 列表"
              className="rounded-md border p-1.5 hover:opacity-80 disabled:opacity-40"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loadingList ? "animate-spin" : ""}`} />
            </button>
            {!readOnly && (
              <button
                type="button"
                onClick={() => setShowCreate((v) => !v)}
                title="新建 Topic"
                className="rounded-md bg-blue-600 p-1.5 text-white hover:bg-blue-500"
              >
                <Plus className="h-3.5 w-3.5" />
              </button>
            )}
          </div>

          <div className="flex items-center justify-between text-[11px]">
            <label className="flex cursor-pointer items-center gap-1.5 opacity-80">
              <input
                type="checkbox"
                checked={includeInternal}
                onChange={(e) => onToggleInternal(e.target.checked)}
                className="h-3.5 w-3.5 accent-blue-600"
              />
              <span>显示内部 Topic（__）</span>
            </label>
            <span style={{ color: "var(--wa-text-muted)" }}>共 {filteredTopics.length} 个</span>
          </div>

          {showCreate && !readOnly && (
            <form
              onSubmit={(e) => void handleCreate(e)}
              className="space-y-2 rounded-lg border p-2.5 text-xs"
              style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
            >
              <div className="font-semibold">新建 Topic</div>
              <input
                required
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="Topic 名称（如 orders.events）"
                className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="mb-0.5 block text-[10px] opacity-75">分区数</label>
                  <input
                    type="number"
                    min={1}
                    max={4096}
                    value={newPartitions}
                    onChange={(e) => setNewPartitions(Number(e.target.value))}
                    className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  />
                </div>
                <div>
                  <label className="mb-0.5 block text-[10px] opacity-75">副本因子</label>
                  <input
                    type="number"
                    min={1}
                    max={32}
                    value={newReplicas}
                    onChange={(e) => setNewReplicas(Number(e.target.value))}
                    className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  />
                </div>
              </div>
              <input
                value={newRetentionMs}
                onChange={(e) => setNewRetentionMs(e.target.value)}
                placeholder="retention.ms（选填，如 604800000）"
                className="font-mono-code w-full rounded border px-2 py-1 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
              <div className="flex justify-end gap-1.5">
                <button
                  type="button"
                  onClick={() => setShowCreate(false)}
                  className="rounded border px-2 py-1 text-[11px]"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  取消
                </button>
                <button
                  type="submit"
                  disabled={creating}
                  className="inline-flex items-center gap-1 rounded bg-blue-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-blue-500 disabled:opacity-50"
                >
                  {creating && <Loader2 className="h-3 w-3 animate-spin" />}
                  创建
                </button>
              </div>
            </form>
          )}
        </div>

        <div className="flex-1 overflow-y-auto p-1.5">
          {filteredTopics.length === 0 ? (
            <div className="py-8 text-center text-xs opacity-60">
              {loadingList ? "加载 Topic 列表..." : "未匹配到任何 Topic"}
            </div>
          ) : (
            filteredTopics.map((t) => {
              const active = selectedTopic === t.name;
              return (
                <button
                  key={t.name}
                  type="button"
                  onClick={() => onSelectTopic(t.name)}
                  className={`mb-0.5 flex w-full flex-col rounded-lg px-2.5 py-2 text-left transition ${
                    active ? "bg-blue-500/15 text-blue-600 dark:text-blue-300" : "hover:bg-black/5 dark:hover:bg-white/5"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono-code truncate text-xs font-medium">{t.name}</span>
                    {t.isInternal && (
                      <span className="shrink-0 rounded bg-slate-500/15 px-1 py-0.5 text-[9px] opacity-75">
                        内部
                      </span>
                    )}
                  </div>
                  <div
                    className="mt-0.5 flex items-center justify-between text-[10px]"
                    style={{ color: "var(--wa-text-muted)" }}
                  >
                    <span>
                      P:{t.partitionCount} · RF:{t.replicationFactor}
                      {t.underReplicatedPartitions > 0 && (
                        <span className="ml-1 text-amber-500">
                          (URP:{t.underReplicatedPartitions})
                        </span>
                      )}
                    </span>
                    {t.totalMessages !== undefined && (
                      <span className="font-mono-code">{t.totalMessages.toLocaleString()} 条</span>
                    )}
                  </div>
                </button>
              );
            })
          )}
        </div>
      </div>

      {/* 右侧 Topic 详情 */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {!selectedTopic ? (
          <div className="flex flex-1 items-center justify-center text-xs opacity-60">
            从左侧选择一个 Topic 查看分区水位、副本同步状态与配置项
          </div>
        ) : loadingDetail && !topicDetail ? (
          <div className="flex flex-1 items-center justify-center text-xs opacity-65">
            <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            正在读取 Topic 详情...
          </div>
        ) : topicDetail ? (
          <>
            <div
              className="flex flex-wrap items-center justify-between gap-2 border-b px-4 py-2.5"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div>
                <div className="font-mono-code text-sm font-semibold">{topicDetail.name}</div>
                <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  {topicDetail.partitions.length} 个分区 · 估算消息总量{" "}
                  <span className="font-mono-code font-semibold">
                    {topicDetail.totalMessages.toLocaleString()}
                  </span>{" "}
                  条
                </div>
              </div>

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => onBrowseTopic(topicDetail.name)}
                  className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 text-xs font-medium text-white hover:bg-blue-500"
                >
                  <Eye className="h-3.5 w-3.5" />
                  浏览消息
                </button>
                {!readOnly && (
                  <button
                    type="button"
                    onClick={() => onProduceToTopic(topicDetail.name)}
                    className="inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-xs font-medium hover:opacity-80"
                    style={{ borderColor: "var(--wa-border)" }}
                  >
                    <Send className="h-3.5 w-3.5" />
                    发送消息
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => onSelectTopic(topicDetail.name)}
                  disabled={loadingDetail}
                  className="rounded-md border p-1.5 hover:opacity-80"
                  style={{ borderColor: "var(--wa-border)" }}
                  title="刷新详情"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${loadingDetail ? "animate-spin" : ""}`} />
                </button>
                {!readOnly && !topicDetail.isInternal && (
                  <button
                    type="button"
                    onClick={() => void onDeleteTopic(topicDetail.name)}
                    className="inline-flex items-center gap-1 rounded-md border border-rose-500/40 px-2.5 py-1 text-xs font-medium text-rose-500 hover:bg-rose-500/10"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    删除
                  </button>
                )}
              </div>
            </div>

            {/* 子切换：分区水位 / 配置项 */}
            <div
              className="flex items-center justify-between border-b px-4 py-1.5 text-xs"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => setDetailTab("PARTITIONS")}
                  className={`rounded-md px-2.5 py-1 font-medium ${
                    detailTab === "PARTITIONS"
                      ? "bg-blue-500/15 text-blue-600 dark:text-blue-300"
                      : "opacity-70 hover:opacity-100"
                  }`}
                >
                  分区水位（{topicDetail.partitions.length}）
                </button>
                <button
                  type="button"
                  onClick={() => setDetailTab("CONFIGS")}
                  className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                    detailTab === "CONFIGS"
                      ? "bg-blue-500/15 text-blue-600 dark:text-blue-300"
                      : "opacity-70 hover:opacity-100"
                  }`}
                >
                  <Settings2 className="h-3.5 w-3.5" />
                  Topic 配置（{topicDetail.configs.length}）
                </button>
              </div>

              {detailTab === "CONFIGS" && (
                <input
                  value={configKeyword}
                  onChange={(e) => setConfigKeyword(e.target.value)}
                  placeholder="过滤配置键..."
                  className="w-48 rounded border px-2 py-0.5 text-xs outline-none"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              )}
            </div>

            <div className="flex-1 overflow-auto">
              {detailTab === "PARTITIONS" ? (
                <table
                  className="font-mono-code w-full border-collapse text-left"
                  style={{ fontSize: `${editorFontSize}px` }}
                >
                  <thead>
                    <tr
                      className="sticky top-0 border-b text-[11px] font-medium"
                      style={{
                        backgroundColor: "var(--wa-surface-muted)",
                        borderColor: "var(--wa-border)",
                        color: "var(--wa-text-muted)",
                      }}
                    >
                      <th className="px-3 py-2">分区</th>
                      <th className="px-3 py-2">Leader</th>
                      <th className="px-3 py-2">Replicas</th>
                      <th className="px-3 py-2">ISR</th>
                      <th className="px-3 py-2 text-right">最早 Offset</th>
                      <th className="px-3 py-2 text-right">最新 Offset</th>
                      <th className="px-3 py-2 text-right">消息数</th>
                      <th className="px-3 py-2 text-right">操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    {topicDetail.partitions.map((p) => {
                      const urp = p.isr.length < p.replicas.length;
                      return (
                        <tr
                          key={p.partition}
                          className="border-b hover:bg-black/5 dark:hover:bg-white/5"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <td className="px-3 py-1.5 font-semibold">#{p.partition}</td>
                          <td className="px-3 py-1.5">
                            {p.leader >= 0 ? `#${p.leader}` : <span className="text-rose-500">Offline</span>}
                          </td>
                          <td className="px-3 py-1.5">[{p.replicas.join(", ")}]</td>
                          <td className={`px-3 py-1.5 ${urp ? "text-amber-500 font-semibold" : ""}`}>
                            [{p.isr.join(", ")}]
                          </td>
                          <td className="px-3 py-1.5 text-right tabular-nums">
                            {p.lowWatermark.toLocaleString()}
                          </td>
                          <td className="px-3 py-1.5 text-right tabular-nums">
                            {p.highWatermark.toLocaleString()}
                          </td>
                          <td className="px-3 py-1.5 text-right font-semibold tabular-nums">
                            {p.messageCount.toLocaleString()}
                          </td>
                          <td className="px-3 py-1.5 text-right">
                            <button
                              type="button"
                              onClick={() => onBrowseTopic(topicDetail.name, p.partition)}
                              className="rounded px-2 py-0.5 text-[11px] text-blue-500 hover:bg-blue-500/10"
                            >
                              浏览
                            </button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              ) : (
                <table
                  className="font-mono-code w-full border-collapse text-left"
                  style={{ fontSize: `${editorFontSize}px` }}
                >
                  <thead>
                    <tr
                      className="sticky top-0 border-b text-[11px] font-medium"
                      style={{
                        backgroundColor: "var(--wa-surface-muted)",
                        borderColor: "var(--wa-border)",
                        color: "var(--wa-text-muted)",
                      }}
                    >
                      <th className="px-3 py-2">配置项</th>
                      <th className="px-3 py-2">当前值</th>
                      <th className="px-3 py-2">来源</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredConfigs.map((c) => {
                      const hint = formatKafkaConfigHint(c.name, c.value);
                      return (
                        <tr
                          key={c.name}
                          className="border-b hover:bg-black/5 dark:hover:bg-white/5"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <td className="select-text px-3 py-1.5">
                            <span>{c.name}</span>
                            {!c.isDefault && (
                              <span className="ml-1.5 rounded bg-blue-500/15 px-1.5 py-0.5 text-[10px] text-blue-500">
                                自定义
                              </span>
                            )}
                          </td>
                          <td className="select-text px-3 py-1.5">
                            <span>{c.value ?? "<null>"}</span>
                            {hint && (
                              <span className="ml-2 text-[11px] opacity-60">({hint})</span>
                            )}
                          </td>
                          <td className="px-3 py-1.5 text-xs opacity-70">{c.source}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
            </div>
          </>
        ) : null}
      </div>
    </div>
  );
}
