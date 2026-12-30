import { useEffect, useState } from "react";
import {
  Braces,
  Copy,
  FileJson,
  Loader2,
  Pause,
  Play,
  RefreshCw,
  Search,
  Table2,
  X,
} from "lucide-react";
import type {
  KafkaFetchRequest,
  KafkaFetchResult,
  KafkaMessageRecord,
  KafkaStartOffsetMode,
  KafkaTopicSummary,
} from "@/lib/ipc/kafka";
import {
  formatKafkaBytes,
  formatKafkaTimestamp,
  tryFormatKafkaJson,
} from "./kafkaUtils";

interface KafkaMessagesPaneProps {
  topics: KafkaTopicSummary[];
  topic: string;
  partition: number | undefined;
  onChangeTopic: (next: string) => void;
  onChangePartition: (next: number | undefined) => void;
  result: KafkaFetchResult | null;
  loading: boolean;
  onFetch: (req: KafkaFetchRequest) => Promise<void>;
  onOpenInJsonTool: (content: string) => void;
  onCopy: (text: string, label: string) => void;
  editorFontSize: number;
}

/** Kafka 消息浏览面板：多起始位点拉取、关键词过滤、自动轮询、表格/JSON 双视图与消息详情抽屉。 */
export function KafkaMessagesPane({
  topics,
  topic,
  partition,
  onChangeTopic,
  onChangePartition,
  result,
  loading,
  onFetch,
  onOpenInJsonTool,
  onCopy,
  editorFontSize,
}: KafkaMessagesPaneProps) {
  const [mode, setMode] = useState<KafkaStartOffsetMode>("LATEST");
  const [offsetInput, setOffsetInput] = useState("0");
  const [timestampInput, setTimestampInput] = useState(() =>
    new Date(Date.now() - 3600_000).toISOString().slice(0, 19),
  );
  const [limit, setLimit] = useState(50);
  const [keyword, setKeyword] = useState("");
  const [viewMode, setViewMode] = useState<"TABLE" | "JSON">("TABLE");
  const [autoPoll, setAutoPoll] = useState(false);
  const [selectedMsg, setSelectedMsg] = useState<KafkaMessageRecord | null>(null);

  const selectedTopicMeta = topics.find((t) => t.name === topic);
  const partitionCount = selectedTopicMeta?.partitionCount ?? 0;

  const buildRequest = (): KafkaFetchRequest => {
    const parsedTs =
      mode === "TIMESTAMP" ? new Date(timestampInput).getTime() : undefined;
    return {
      topic,
      partition,
      mode,
      offset: mode === "OFFSET" ? Math.max(0, Number(offsetInput) || 0) : undefined,
      timestampMs: parsedTs && Number.isFinite(parsedTs) ? parsedTs : undefined,
      limit,
      keyword: keyword.trim() || undefined,
    };
  };

  const triggerFetch = () => {
    if (!topic) return;
    void onFetch(buildRequest());
  };

  // 自动轮询（每 5 秒刷新最新消息）
  useEffect(() => {
    if (!autoPoll || !topic) return;
    const timer = setInterval(() => {
      void onFetch(buildRequest());
    }, 5000);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoPoll, topic, partition, mode, offsetInput, timestampInput, limit, keyword]);

  const formattedDetail = selectedMsg ? tryFormatKafkaJson(selectedMsg.value) : null;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {/* 顶部查询条件工具栏 */}
      <div
        className="flex flex-wrap items-center gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <select
          value={topic}
          onChange={(e) => {
            onChangeTopic(e.target.value);
            onChangePartition(undefined);
            setSelectedMsg(null);
          }}
          className="font-mono-code max-w-[220px] rounded-md border px-2 py-1 outline-none"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        >
          <option value="">选择 Topic...</option>
          {topics.map((t) => (
            <option key={t.name} value={t.name}>
              {t.name}
            </option>
          ))}
        </select>

        <select
          value={partition === undefined ? "ALL" : String(partition)}
          onChange={(e) =>
            onChangePartition(e.target.value === "ALL" ? undefined : Number(e.target.value))
          }
          disabled={!topic}
          className="font-mono-code rounded-md border px-2 py-1 outline-none disabled:opacity-40"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        >
          <option value="ALL">全部分区 ({partitionCount})</option>
          {Array.from({ length: partitionCount }, (_, i) => (
            <option key={i} value={String(i)}>
              分区 #{i}
            </option>
          ))}
        </select>

        <select
          value={mode}
          onChange={(e) => setMode(e.target.value as KafkaStartOffsetMode)}
          className="rounded-md border px-2 py-1 outline-none"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        >
          <option value="LATEST">最新消息</option>
          <option value="EARLIEST">最早消息</option>
          <option value="OFFSET">指定 Offset</option>
          <option value="TIMESTAMP">指定时间起</option>
        </select>

        {mode === "OFFSET" && (
          <input
            type="number"
            min={0}
            value={offsetInput}
            onChange={(e) => setOffsetInput(e.target.value)}
            placeholder="起始 Offset"
            className="font-mono-code w-28 rounded-md border px-2 py-1 outline-none"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
        )}

        {mode === "TIMESTAMP" && (
          <input
            type="datetime-local"
            step={1}
            value={timestampInput}
            onChange={(e) => setTimestampInput(e.target.value)}
            className="font-mono-code rounded-md border px-2 py-1 outline-none"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
        )}

        <select
          value={limit}
          onChange={(e) => setLimit(Number(e.target.value))}
          className="rounded-md border px-2 py-1 outline-none"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        >
          <option value={20}>20 条</option>
          <option value={50}>50 条</option>
          <option value={100}>100 条</option>
          <option value={200}>200 条</option>
        </select>

        <div className="relative min-w-[150px] flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 opacity-50" />
          <input
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") triggerFetch();
            }}
            placeholder="过滤 Key / Value / Header..."
            className="w-full rounded-md border py-1 pr-2 pl-7 outline-none focus:ring-1 focus:ring-blue-500"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
        </div>

        <button
          type="button"
          disabled={!topic || loading}
          onClick={triggerFetch}
          className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
        >
          {loading ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <RefreshCw className="h-3.5 w-3.5" />
          )}
          拉取
        </button>

        <button
          type="button"
          disabled={!topic}
          onClick={() => setAutoPoll((v) => !v)}
          className={`inline-flex items-center gap-1 rounded-md border px-2.5 py-1 font-medium disabled:opacity-40 ${
            autoPoll
              ? "border-emerald-500 bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
              : "hover:opacity-80"
          }`}
          style={autoPoll ? undefined : { borderColor: "var(--wa-border)" }}
          title="每 5 秒自动拉取一次"
        >
          {autoPoll ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
          {autoPoll ? "轮询中" : "自动轮询"}
        </button>

        <div
          className="flex items-center rounded-md border p-0.5"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <button
            type="button"
            onClick={() => setViewMode("TABLE")}
            className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[11px] ${
              viewMode === "TABLE" ? "bg-blue-500/15 text-blue-500 font-medium" : "opacity-65"
            }`}
          >
            <Table2 className="h-3 w-3" />
            表格
          </button>
          <button
            type="button"
            onClick={() => setViewMode("JSON")}
            className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[11px] ${
              viewMode === "JSON" ? "bg-blue-500/15 text-blue-500 font-medium" : "opacity-65"
            }`}
          >
            <FileJson className="h-3 w-3" />
            JSON
          </button>
        </div>
      </div>

      {/* 结果摘要条 */}
      {result && (
        <div
          className="flex items-center justify-between border-b px-3 py-1 text-[11px]"
          style={{
            backgroundColor: "var(--wa-surface-muted)",
            borderColor: "var(--wa-border)",
            color: "var(--wa-text-muted)",
          }}
        >
          <span>
            Topic <strong className="font-mono-code">{result.topic}</strong> · 扫描{" "}
            {result.scannedPartitions} 个分区 · 返回{" "}
            <strong>{result.messages.length}</strong> 条消息
            {result.truncated && "（已按上限截断）"} · 耗时 {result.elapsedMs}ms
          </span>
          {result.messages.length > 0 && (
            <button
              type="button"
              onClick={() => onOpenInJsonTool(JSON.stringify(result.messages, null, 2))}
              className="inline-flex items-center gap-1 text-blue-500 hover:underline"
            >
              <Braces className="h-3 w-3" />
              全部消息在 JSON 工具阅读
            </button>
          )}
        </div>
      )}

      {/* 主展示区 + 可选右侧消息详情抽屉 */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div className="flex-1 overflow-auto">
          {!topic ? (
            <div className="flex h-full items-center justify-center text-xs opacity-60">
              请在上方选择 Topic 并点击「拉取」浏览消息
            </div>
          ) : !result ? (
            <div className="flex h-full items-center justify-center text-xs opacity-60">
              {loading ? "正在从 Broker 拉取消息..." : "点击「拉取」开始查看消息"}
            </div>
          ) : result.messages.length === 0 ? (
            <div className="flex h-full items-center justify-center text-xs opacity-60">
              当前条件下未拉取到消息（分区可能为空或未命中关键词）
            </div>
          ) : viewMode === "TABLE" ? (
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
                  <th className="w-16 px-2.5 py-2">分区</th>
                  <th className="w-24 px-2.5 py-2 text-right">Offset</th>
                  <th className="w-44 px-2.5 py-2">时间</th>
                  <th className="w-36 px-2.5 py-2">Key</th>
                  <th className="px-2.5 py-2">Value 预览</th>
                  <th className="w-20 px-2.5 py-2 text-right">大小</th>
                </tr>
              </thead>
              <tbody>
                {result.messages.map((m) => {
                  const isSelected =
                    selectedMsg?.partition === m.partition && selectedMsg?.offset === m.offset;
                  return (
                    <tr
                      key={`${m.partition}-${m.offset}`}
                      onClick={() => setSelectedMsg(m)}
                      className={`cursor-pointer border-b transition ${
                        isSelected
                          ? "bg-blue-500/15"
                          : "hover:bg-black/5 dark:hover:bg-white/5"
                      }`}
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <td className="px-2.5 py-1.5 font-semibold">#{m.partition}</td>
                      <td className="px-2.5 py-1.5 text-right tabular-nums">{m.offset}</td>
                      <td className="whitespace-nowrap px-2.5 py-1.5 text-[11px] opacity-80">
                        {formatKafkaTimestamp(m.timestampMs)}
                      </td>
                      <td className="max-w-[140px] truncate px-2.5 py-1.5 text-blue-500">
                        {m.key ?? <span className="opacity-40">null</span>}
                      </td>
                      <td className="max-w-0 truncate px-2.5 py-1.5">
                        {m.valueIsBinary && (
                          <span className="mr-1.5 rounded bg-amber-500/15 px-1 py-0.5 text-[10px] text-amber-500">
                            BIN/B64
                          </span>
                        )}
                        {m.headers.length > 0 && (
                          <span className="mr-1.5 rounded bg-purple-500/15 px-1 py-0.5 text-[10px] text-purple-500">
                            H:{m.headers.length}
                          </span>
                        )}
                        <span>{m.value ?? "<null>"}</span>
                      </td>
                      <td className="whitespace-nowrap px-2.5 py-1.5 text-right text-[11px] opacity-70">
                        {formatKafkaBytes(m.valueSizeBytes)}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : (
            <pre
              className="font-mono-code select-text whitespace-pre-wrap break-all p-4"
              style={{ fontSize: `${editorFontSize}px` }}
            >
              {JSON.stringify(result.messages, null, 2)}
            </pre>
          )}
        </div>

        {/* 右侧单条消息详情抽屉 */}
        {selectedMsg && (
          <div
            className="flex w-[440px] shrink-0 flex-col border-l"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <div
              className="flex items-center justify-between border-b px-3 py-2"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <div className="text-xs font-semibold">
                消息详情 · 分区 #{selectedMsg.partition} / Offset {selectedMsg.offset}
              </div>
              <button
                type="button"
                onClick={() => setSelectedMsg(null)}
                className="rounded p-1 opacity-70 hover:opacity-100"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>

            <div className="flex-1 space-y-3 overflow-auto p-3 text-xs">
              <div
                className="grid grid-cols-2 gap-2 rounded-lg border p-2.5 text-[11px]"
                style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
              >
                <div>
                  <span className="opacity-60">时间：</span>
                  <span className="font-mono-code">{formatKafkaTimestamp(selectedMsg.timestampMs)}</span>
                </div>
                <div>
                  <span className="opacity-60">体积：</span>
                  <span className="font-mono-code">{formatKafkaBytes(selectedMsg.valueSizeBytes)}</span>
                </div>
                <div className="col-span-2">
                  <span className="opacity-60">Key：</span>
                  <span className="font-mono-code select-text break-all">
                    {selectedMsg.key ?? "<null>"}
                  </span>
                </div>
              </div>

              {selectedMsg.headers.length > 0 && (
                <div>
                  <div className="mb-1 text-[11px] font-semibold opacity-75">
                    Headers（{selectedMsg.headers.length}）
                  </div>
                  <div
                    className="divide-y rounded-lg border"
                    style={{ borderColor: "var(--wa-border)" }}
                  >
                    {selectedMsg.headers.map((h, idx) => (
                      <div key={`${h.key}-${idx}`} className="font-mono-code flex gap-2 px-2.5 py-1.5 text-[11px]">
                        <span className="shrink-0 font-semibold text-purple-500">{h.key}:</span>
                        <span className="select-text break-all">{h.value ?? "<null>"}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              <div>
                <div className="mb-1 flex items-center justify-between">
                  <span className="text-[11px] font-semibold opacity-75">
                    Value{formattedDetail?.isJson ? "（JSON 已格式化）" : selectedMsg.valueIsBinary ? "（二进制 Base64）" : ""}
                  </span>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => onCopy(formattedDetail?.formatted ?? "", "消息 Value")}
                      className="inline-flex items-center gap-1 text-[11px] opacity-75 hover:opacity-100"
                    >
                      <Copy className="h-3 w-3" />
                      复制
                    </button>
                    {selectedMsg.value && (
                      <button
                        type="button"
                        onClick={() =>
                          onOpenInJsonTool(formattedDetail?.formatted || selectedMsg.value || "")
                        }
                        className="inline-flex items-center gap-1 text-[11px] text-blue-500 hover:underline"
                      >
                        <Braces className="h-3 w-3" />
                        在 JSON 工具阅读
                      </button>
                    )}
                  </div>
                </div>
                <pre
                  className="font-mono-code max-h-[420px] select-text overflow-auto whitespace-pre-wrap break-all rounded-lg border p-3"
                  style={{
                    backgroundColor: "var(--wa-bg)",
                    borderColor: "var(--wa-border)",
                    fontSize: `${editorFontSize}px`,
                  }}
                >
                  {formattedDetail?.formatted || "<null>"}
                </pre>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
