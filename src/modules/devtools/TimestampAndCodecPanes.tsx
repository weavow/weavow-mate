import { useEffect, useState } from "react";
import { ArrowDownUp, Clock, Copy, RefreshCw } from "lucide-react";
import {
  convertTimestamp,
  transformCodec,
  type CodecKind,
  type CodecMode,
  type CodecResult,
  type TimestampResult,
  type TimestampUnit,
} from "@/lib/ipc/devtools";
import { useAppStore } from "@/stores/useAppStore";

const TIMEZONES = [
  "Asia/Shanghai",
  "UTC",
  "Asia/Tokyo",
  "America/New_York",
  "America/Los_Angeles",
  "Europe/London",
  "+08:00",
];

/** 时间戳与多时区日期互转面板。 */
export function TimestampPane() {
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [input, setInput] = useState("now");
  const [timezone, setTimezone] = useState("Asia/Shanghai");
  const [unit, setUnit] = useState<TimestampUnit>("AUTO");
  const [result, setResult] = useState<TimestampResult | null>(null);

  const runConvert = async (overrideInput?: string) => {
    try {
      const res = await convertTimestamp({
        input: overrideInput ?? input,
        timezone,
        unit,
      });
      setResult(res);
    } catch (err) {
      notifyError(err, "时间戳转换失败");
    }
  };

  useEffect(() => {
    void runConvert("now");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const copyVal = (val: string, label: string) => {
    void navigator.clipboard.writeText(val);
    notify({ tone: "success", title: `已复制 ${label}` });
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <input
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void runConvert();
          }}
          placeholder="输入 Unix 秒/毫秒/微秒，或 YYYY-MM-DD HH:MM:SS / ISO-8601 / now"
          className="font-mono-code min-w-[260px] flex-1 rounded-lg border px-3 py-2 outline-none focus:ring-2 focus:ring-blue-500/40"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        />

        <select
          value={unit}
          onChange={(e) => setUnit(e.target.value as TimestampUnit)}
          className="rounded-lg border px-2.5 py-2"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <option value="AUTO">自动识别单位</option>
          <option value="SECONDS">秒 (s)</option>
          <option value="MILLISECONDS">毫秒 (ms)</option>
          <option value="MICROSECONDS">微秒 (μs)</option>
        </select>

        <select
          value={timezone}
          onChange={(e) => setTimezone(e.target.value)}
          className="rounded-lg border px-2.5 py-2"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          {TIMEZONES.map((tz) => (
            <option key={tz} value={tz}>
              {tz}
            </option>
          ))}
        </select>

        <button
          type="button"
          onClick={() => void runConvert()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-2 font-medium text-white hover:bg-blue-500"
        >
          <Clock className="h-3.5 w-3.5" />
          转换
        </button>

        <button
          type="button"
          onClick={() => {
            setInput("now");
            void runConvert("now");
          }}
          className="inline-flex items-center gap-1 rounded-lg border px-2.5 py-2 hover:opacity-80"
          style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
        >
          <RefreshCw className="h-3.5 w-3.5" />
          当前时间
        </button>
      </div>

      {result && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {(
            [
              ["Unix 秒（10 位）", String(result.unixSeconds)],
              ["Unix 毫秒（13 位）", String(result.unixMillis)],
              ["Unix 微秒（16 位）", String(result.unixMicros)],
              ["相对当前时间", result.relative],
              [`目标时区（${result.targetTimezone}）`, result.targetFormatted],
              ["本机时区", result.localFormatted],
              ["UTC ISO-8601 (RFC 3339)", result.utcIso],
            ] as [string, string][]
          ).map(([label, val]) => (
            <div
              key={label}
              className="flex items-center justify-between gap-2 rounded-xl border p-3"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div className="min-w-0">
                <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  {label}
                </div>
                <div className="font-mono-code mt-1 truncate text-xs font-semibold select-text">
                  {val}
                </div>
              </div>
              <button
                type="button"
                onClick={() => copyVal(val, label)}
                className="rounded-md border p-1.5 opacity-70 hover:opacity-100"
                style={{ borderColor: "var(--wa-border)" }}
                title={`复制 ${label}`}
              >
                <Copy className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** Base64 / Base64URL / URL / Unicode / Hex 本地编解码面板。 */
export function CodecPane() {
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [kind, setKind] = useState<CodecKind>("BASE64");
  const [input, setInput] = useState("Hello Weavow Mate! 你好世界");
  const [output, setOutput] = useState("");
  const [stats, setStats] = useState<CodecResult | null>(null);

  const run = async (mode: CodecMode) => {
    try {
      const res = await transformCodec({ kind, mode, input });
      setOutput(res.output);
      setStats(res);
    } catch (err) {
      notifyError(err, mode === "ENCODE" ? "编码失败" : "解码失败");
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1">
          {(
            [
              ["BASE64", "Base64"],
              ["BASE64_URL", "Base64URL"],
              ["URL", "URL 百分号"],
              ["UNICODE", "Unicode \\uXXXX"],
              ["HEX", "Hex 十六进制"],
            ] as [CodecKind, string][]
          ).map(([k, label]) => (
            <button
              key={k}
              type="button"
              onClick={() => setKind(k)}
              className={`rounded-md border px-2.5 py-1 font-medium transition ${
                kind === k
                  ? "border-blue-500 bg-blue-500/15 text-blue-600 dark:text-blue-300"
                  : "opacity-75 hover:opacity-100"
              }`}
              style={kind === k ? undefined : { borderColor: "var(--wa-border)" }}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => void run("ENCODE")}
            className="rounded-lg bg-blue-600 px-3 py-1.5 font-medium text-white hover:bg-blue-500"
          >
            编码 Encode
          </button>
          <button
            type="button"
            onClick={() => void run("DECODE")}
            className="rounded-lg border px-3 py-1.5 font-medium hover:opacity-80"
            style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
          >
            解码 Decode
          </button>
          <button
            type="button"
            onClick={() => {
              setInput(output);
              setOutput(input);
            }}
            className="inline-flex items-center gap-1 rounded-lg border px-2.5 py-1.5 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface)" }}
          >
            <ArrowDownUp className="h-3.5 w-3.5" />
            交换
          </button>
        </div>
      </div>

      <div className="grid min-h-[280px] flex-1 grid-cols-1 gap-3 md:grid-cols-2">
        <div className="flex flex-col">
          <span className="mb-1 text-[11px] font-medium opacity-70">输入内容</span>
          <textarea
            value={input}
            onChange={(e) => setInput(e.target.value)}
            spellCheck={false}
            className="font-mono-code flex-1 resize-none rounded-xl border p-3 outline-none focus:ring-2 focus:ring-blue-500/40 select-text"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
        </div>
        <div className="flex flex-col">
          <div className="mb-1 flex items-center justify-between text-[11px]">
            <span className="font-medium opacity-70">
              输出结果
              {stats ? `（${stats.inputBytes} B → ${stats.outputBytes} B）` : ""}
            </span>
            {output && (
              <button
                type="button"
                onClick={() => {
                  void navigator.clipboard.writeText(output);
                  notify({ tone: "success", title: "已复制转换结果" });
                }}
                className="inline-flex items-center gap-1 text-blue-500 hover:underline"
              >
                <Copy className="h-3 w-3" />
                复制
              </button>
            )}
          </div>
          <textarea
            readOnly
            value={output}
            spellCheck={false}
            className="font-mono-code flex-1 resize-none rounded-xl border p-3 outline-none select-text"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
        </div>
      </div>
    </div>
  );
}
