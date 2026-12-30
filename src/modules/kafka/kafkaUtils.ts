/**
 * Kafka 前端纯辅助函数：时间戳/字节/保留时长格式化与 JSON 美化检测。
 */

export function formatKafkaTimestamp(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) {
    return "-";
  }
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) {
    return String(ms);
  }
  const pad = (n: number, len = 2) => String(n).padStart(len, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}

export function formatKafkaBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KiB", "MiB", "GiB"];
  let value = bytes / 1024;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[idx]}`;
}

export function tryFormatKafkaJson(raw?: string): { formatted: string; isJson: boolean } {
  if (!raw) {
    return { formatted: "", isJson: false };
  }
  const trimmed = raw.trim();
  if (
    !(trimmed.startsWith("{") && trimmed.endsWith("}")) &&
    !(trimmed.startsWith("[") && trimmed.endsWith("]"))
  ) {
    return { formatted: raw, isJson: false };
  }
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return { formatted: JSON.stringify(parsed, null, 2), isJson: true };
  } catch {
    return { formatted: raw, isJson: false };
  }
}

export function formatKafkaConfigHint(name: string, value?: string): string | null {
  if (!value) return null;
  const num = Number(value);
  if (!Number.isFinite(num) || num < 0) return null;

  if (name.endsWith(".ms")) {
    if (num === 0) return "0 ms";
    const secs = num / 1000;
    if (secs < 60) return `${secs}s`;
    const mins = secs / 60;
    if (mins < 60) return `${mins.toFixed(1)}m`;
    const hours = mins / 60;
    if (hours < 24) return `${hours.toFixed(1)}h`;
    const days = hours / 24;
    return `${days.toFixed(days % 1 === 0 ? 0 : 1)}d`;
  }
  if (name.endsWith(".bytes")) {
    return formatKafkaBytes(num);
  }
  return null;
}

export const KAFKA_PRODUCER_TEMPLATES: Array<{ label: string; key: string; value: string }> = [
  {
    label: "订单事件 JSON",
    key: "order-10001",
    value: JSON.stringify(
      {
        eventType: "ORDER_PAID",
        orderId: "ord_20261229_001",
        amount: 199.5,
        currency: "CNY",
        timestamp: Date.now(),
      },
      null,
      2,
    ),
  },
  {
    label: "心跳探测文本",
    key: "ping",
    value: "hello-kafka-from-weavow",
  },
];
