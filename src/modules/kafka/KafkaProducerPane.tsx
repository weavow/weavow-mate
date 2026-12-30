import { useState } from "react";
import { CheckCircle2, Eye, Loader2, Plus, Send, Sparkles, Trash2 } from "lucide-react";
import type {
  KafkaMessageHeader,
  KafkaProduceRequest,
  KafkaProduceResult,
  KafkaTopicSummary,
} from "@/lib/ipc/kafka";
import {
  formatKafkaTimestamp,
  KAFKA_PRODUCER_TEMPLATES,
  tryFormatKafkaJson,
} from "./kafkaUtils";

interface KafkaProducerPaneProps {
  topics: KafkaTopicSummary[];
  topic: string;
  onChangeTopic: (next: string) => void;
  onProduce: (req: KafkaProduceRequest) => Promise<KafkaProduceResult | null>;
  onBrowseResult: (topic: string, partition: number) => void;
  readOnly: boolean;
  editorFontSize: number;
}

/** Kafka 消息发送面板（Producer）：支持指定/自动分区、Key、Headers、JSON 格式化与发送回执历史。 */
export function KafkaProducerPane({
  topics,
  topic,
  onChangeTopic,
  onProduce,
  onBrowseResult,
  readOnly,
  editorFontSize,
}: KafkaProducerPaneProps) {
  const [partitionMode, setPartitionMode] = useState<string>("AUTO");
  const [key, setKey] = useState("");
  const [value, setValue] = useState(KAFKA_PRODUCER_TEMPLATES[0].value);
  const [headers, setHeaders] = useState<KafkaMessageHeader[]>([]);
  const [sending, setSending] = useState(false);
  const [receipts, setReceipts] = useState<KafkaProduceResult[]>([]);

  const selectedTopicMeta = topics.find((t) => t.name === topic);
  const partitionCount = selectedTopicMeta?.partitionCount ?? 0;

  const handleAddHeader = () => {
    setHeaders((prev) => [...prev, { key: "", value: "" }]);
  };

  const handleUpdateHeader = (index: number, patch: Partial<KafkaMessageHeader>) => {
    setHeaders((prev) => prev.map((item, idx) => (idx === index ? { ...item, ...patch } : item)));
  };

  const handleRemoveHeader = (index: number) => {
    setHeaders((prev) => prev.filter((_, idx) => idx !== index));
  };

  const handleFormatJson = () => {
    const { formatted } = tryFormatKafkaJson(value);
    setValue(formatted);
  };

  const handleSend = async () => {
    if (!topic || readOnly || sending) return;
    setSending(true);
    try {
      const cleanedHeaders = headers
        .filter((h) => h.key.trim().length > 0)
        .map((h) => ({ key: h.key.trim(), value: h.value }));
      const res = await onProduce({
        topic,
        partition: partitionMode === "AUTO" ? undefined : Number(partitionMode),
        key: key.length > 0 ? key : undefined,
        value,
        headers: cleanedHeaders,
      });
      if (res) {
        setReceipts((prev) => [res, ...prev].slice(0, 30));
      }
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* 左侧消息编辑表单 */}
      <div className="flex min-w-0 flex-1 flex-col overflow-auto p-4">
        <div className="mx-auto w-full max-w-3xl space-y-3.5 text-xs">
          {readOnly && (
            <div className="rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-amber-700 dark:text-amber-300">
              当前连接已启用只读模式（Read-Only），禁止向集群发送消息。
            </div>
          )}

          <div className="grid grid-cols-12 gap-3">
            <div className="col-span-7">
              <label className="mb-1 block font-medium">目标 Topic *</label>
              <select
                value={topic}
                onChange={(e) => {
                  onChangeTopic(e.target.value);
                  setPartitionMode("AUTO");
                }}
                className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                <option value="">选择目标 Topic...</option>
                {topics.map((t) => (
                  <option key={t.name} value={t.name}>
                    {t.name}（{t.partitionCount} 分区）
                  </option>
                ))}
              </select>
            </div>
            <div className="col-span-5">
              <label className="mb-1 block font-medium">目标分区</label>
              <select
                value={partitionMode}
                onChange={(e) => setPartitionMode(e.target.value)}
                disabled={!topic}
                className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none disabled:opacity-40"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                <option value="AUTO">自动（Key 哈希 / 轮询）</option>
                {Array.from({ length: partitionCount }, (_, i) => (
                  <option key={i} value={String(i)}>
                    指定分区 #{i}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div>
            <label className="mb-1 block font-medium">消息 Key（选填）</label>
            <input
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder="例如：order-10001（留空则发送 null Key）"
              className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none focus:ring-1 focus:ring-blue-500"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
          </div>

          {/* Headers 编辑区 */}
          <div>
            <div className="mb-1 flex items-center justify-between">
              <label className="font-medium">Headers（选填，{headers.length} 项）</label>
              <button
                type="button"
                onClick={handleAddHeader}
                className="inline-flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] hover:opacity-80"
                style={{ borderColor: "var(--wa-border)" }}
              >
                <Plus className="h-3 w-3" />
                添加 Header
              </button>
            </div>
            {headers.length > 0 && (
              <div className="space-y-1.5">
                {headers.map((h, idx) => (
                  <div key={idx} className="flex items-center gap-2">
                    <input
                      value={h.key}
                      onChange={(e) => handleUpdateHeader(idx, { key: e.target.value })}
                      placeholder="Header Key（如 trace-id）"
                      className="font-mono-code w-48 rounded-md border px-2 py-1 outline-none"
                      style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                    />
                    <input
                      value={h.value ?? ""}
                      onChange={(e) => handleUpdateHeader(idx, { value: e.target.value })}
                      placeholder="Header Value"
                      className="font-mono-code flex-1 rounded-md border px-2 py-1 outline-none"
                      style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                    />
                    <button
                      type="button"
                      onClick={() => handleRemoveHeader(idx)}
                      className="rounded p-1 text-rose-500 hover:bg-rose-500/10"
                      aria-label="删除 Header"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Value 编辑区 */}
          <div>
            <div className="mb-1 flex flex-wrap items-center justify-between gap-2">
              <label className="font-medium">消息正文（Value，⌘+Enter 发送）</label>
              <div className="flex items-center gap-1.5">
                {KAFKA_PRODUCER_TEMPLATES.map((tpl) => (
                  <button
                    key={tpl.label}
                    type="button"
                    onClick={() => {
                      setKey(tpl.key);
                      setValue(tpl.value);
                    }}
                    className="rounded border px-2 py-0.5 text-[11px] opacity-80 hover:opacity-100"
                    style={{ borderColor: "var(--wa-border)" }}
                  >
                    {tpl.label}
                  </button>
                ))}
                <button
                  type="button"
                  onClick={handleFormatJson}
                  className="inline-flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] text-blue-500 hover:bg-blue-500/10"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  <Sparkles className="h-3 w-3" />
                  格式化 JSON
                </button>
              </div>
            </div>
            <textarea
              rows={12}
              value={value}
              onChange={(e) => setValue(e.target.value)}
              onKeyDown={(e) => {
                if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                  e.preventDefault();
                  void handleSend();
                }
              }}
              placeholder="输入 JSON 或纯文本消息正文..."
              className="font-mono-code w-full resize-y rounded-lg border p-3 outline-none focus:ring-1 focus:ring-blue-500"
              style={{
                backgroundColor: "var(--wa-bg)",
                borderColor: "var(--wa-border)",
                fontSize: `${editorFontSize}px`,
              }}
            />
          </div>

          <div className="flex items-center justify-end gap-2">
            <button
              type="button"
              disabled={!topic || readOnly || sending}
              onClick={() => void handleSend()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {sending ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Send className="h-3.5 w-3.5" />}
              发送消息（⌘+Enter）
            </button>
          </div>
        </div>
      </div>

      {/* 右侧发送回执记录 */}
      <div
        className="flex w-80 shrink-0 flex-col border-l"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div
          className="border-b px-3 py-2 text-xs font-semibold"
          style={{ borderColor: "var(--wa-border)" }}
        >
          本次发送回执（{receipts.length}）
        </div>
        <div className="flex-1 space-y-2 overflow-auto p-2.5 text-xs">
          {receipts.length === 0 ? (
            <div className="py-10 text-center text-[11px] opacity-55">
              发送成功后，将在此展示分配的分区与 Offset
            </div>
          ) : (
            receipts.map((r, idx) => (
              <div
                key={`${r.topic}-${r.partition}-${r.offset}-${idx}`}
                className="rounded-lg border p-2.5"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="inline-flex items-center gap-1 font-medium text-emerald-500">
                    <CheckCircle2 className="h-3.5 w-3.5" />
                    写入成功
                  </span>
                  <span className="font-mono-code text-[10px] opacity-65">{r.elapsedMs}ms</span>
                </div>
                <div className="font-mono-code mt-1 truncate text-[11px] font-semibold">{r.topic}</div>
                <div
                  className="font-mono-code mt-0.5 flex items-center justify-between text-[11px]"
                  style={{ color: "var(--wa-text-muted)" }}
                >
                  <span>
                    P#{r.partition} · Offset {r.offset}
                  </span>
                  <button
                    type="button"
                    onClick={() => onBrowseResult(r.topic, r.partition)}
                    className="inline-flex items-center gap-0.5 text-blue-500 hover:underline"
                  >
                    <Eye className="h-3 w-3" />
                    查看
                  </button>
                </div>
                <div className="mt-0.5 text-[10px] opacity-55">
                  {formatKafkaTimestamp(r.timestampMs)}
                </div>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
