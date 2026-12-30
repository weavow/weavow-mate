import { useState } from "react";
import { Copy, Fingerprint, GitCompare, Hash } from "lucide-react";
import {
  diffText,
  generateHashOrId,
  type HashAlgorithm,
  type HashOrIdMode,
  type HashOrIdResult,
  type TextDiffResult,
} from "@/lib/ipc/devtools";
import { useAppStore } from "@/stores/useAppStore";

/** Hash / HMAC 计算与 UUID v4 / v7 / ULID 批量生成面板。 */
export function HashIdPane() {
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [alg, setAlg] = useState<HashAlgorithm>("SHA256");
  const [useHmac, setUseHmac] = useState(false);
  const [input, setInput] = useState("weavow-mate");
  const [hmacKey, setHmacKey] = useState("");
  const [hashResult, setHashResult] = useState<HashOrIdResult | null>(null);

  const [idMode, setIdMode] = useState<HashOrIdMode>("UUID_V7");
  const [idCount, setIdCount] = useState(5);
  const [ids, setIds] = useState<string[]>([]);

  const runHash = async () => {
    try {
      const res = await generateHashOrId({
        mode: useHmac ? "HMAC" : "HASH",
        algorithm: alg,
        input,
        key: useHmac ? hmacKey : undefined,
      });
      setHashResult(res);
    } catch (err) {
      notifyError(err, "计算摘要失败");
    }
  };

  const runIds = async () => {
    try {
      const res = await generateHashOrId({
        mode: idMode,
        count: idCount,
      });
      setIds(res.items);
    } catch (err) {
      notifyError(err, "生成 ID 失败");
    }
  };

  const copy = (text: string, label: string) => {
    void navigator.clipboard.writeText(text);
    notify({ tone: "success", title: `已复制 ${label}` });
  };

  return (
    <div className="space-y-5 text-xs">
      {/* Hash & HMAC */}
      <section
        className="space-y-3 rounded-xl border p-4"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="inline-flex items-center gap-1.5 font-semibold">
            <Hash className="h-4 w-4 text-blue-500" />
            Hash 摘要 / HMAC 计算
          </span>
          <div className="flex flex-wrap items-center gap-2">
            <select
              value={alg}
              onChange={(e) => setAlg(e.target.value as HashAlgorithm)}
              className="rounded-lg border px-2 py-1"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            >
              <option value="MD5">MD5</option>
              <option value="SHA1">SHA-1</option>
              <option value="SHA256">SHA-256</option>
              <option value="SHA384">SHA-384</option>
              <option value="SHA512">SHA-512</option>
            </select>
            <label className="inline-flex cursor-pointer items-center gap-1">
              <input
                type="checkbox"
                checked={useHmac}
                onChange={(e) => setUseHmac(e.target.checked)}
                className="accent-blue-600"
              />
              启用 HMAC
            </label>
            <button
              type="button"
              onClick={() => void runHash()}
              className="rounded-lg bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500"
            >
              计算
            </button>
          </div>
        </div>

        <textarea
          rows={3}
          value={input}
          onChange={(e) => setInput(e.target.value)}
          spellCheck={false}
          placeholder="输入待计算原文..."
          className="font-mono-code w-full resize-none rounded-lg border p-2.5 outline-none select-text"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        />

        {useHmac && (
          <input
            type="password"
            value={hmacKey}
            onChange={(e) => setHmacKey(e.target.value)}
            placeholder="输入 HMAC Secret Key"
            className="w-full rounded-lg border px-3 py-1.5 outline-none"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
        )}

        {hashResult && (
          <div className="space-y-2">
            {(
              [
                ["Hex（小写）", hashResult.items[0] ?? ""],
                ["Hex（大写）", hashResult.hexUpper ?? ""],
                ["Base64", hashResult.base64 ?? ""],
              ] as [string, string][]
            ).map(([label, val]) => (
              <div
                key={label}
                className="flex items-center justify-between gap-2 rounded-lg border px-3 py-2"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                <div className="min-w-0">
                  <span className="text-[10px] opacity-60">{label}</span>
                  <div className="font-mono-code truncate text-[11px] select-text">{val}</div>
                </div>
                <button
                  type="button"
                  onClick={() => copy(val, label)}
                  className="rounded border p-1 opacity-75 hover:opacity-100"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  <Copy className="h-3.5 w-3.5" />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* 批量 ID 生成 */}
      <section
        className="space-y-3 rounded-xl border p-4"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="inline-flex items-center gap-1.5 font-semibold">
            <Fingerprint className="h-4 w-4 text-emerald-500" />
            UUID / ULID 批量生成器
          </span>
          <div className="flex items-center gap-2">
            <select
              value={idMode}
              onChange={(e) => setIdMode(e.target.value as HashOrIdMode)}
              className="rounded-lg border px-2 py-1"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            >
              <option value="UUID_V7">UUID v7（时间有序）</option>
              <option value="UUID_V4">UUID v4（随机）</option>
              <option value="ULID">ULID（时间有序）</option>
            </select>
            <input
              type="number"
              min={1}
              max={100}
              value={idCount}
              onChange={(e) => setIdCount(Number(e.target.value))}
              className="font-mono-code w-16 rounded-lg border px-2 py-1 text-right"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
            <button
              type="button"
              onClick={() => void runIds()}
              className="rounded-lg bg-emerald-600 px-3 py-1 font-medium text-white hover:bg-emerald-500"
            >
              生成
            </button>
            {ids.length > 0 && (
              <button
                type="button"
                onClick={() => copy(ids.join("\n"), `${ids.length} 条 ID`)}
                className="inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 hover:opacity-80"
                style={{ borderColor: "var(--wa-border)" }}
              >
                <Copy className="h-3 w-3" />
                复制全部
              </button>
            )}
          </div>
        </div>

        {ids.length > 0 && (
          <pre
            className="font-mono-code max-h-48 overflow-auto rounded-lg border p-3 text-xs leading-5 select-text"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            {ids.join("\n")}
          </pre>
        )}
      </section>
    </div>
  );
}

/** 通用双栏行级文本 Diff 面板。 */
export function TextDiffPane() {
  const notifyError = useAppStore((s) => s.notifyError);

  const [left, setLeft] = useState("server:\n  host: 127.0.0.1\n  port: 8080\n  tls: false");
  const [right, setRight] = useState("server:\n  host: 0.0.0.0\n  port: 8443\n  tls: true\n  timeout: 30s");
  const [ignoreWhitespace, setIgnoreWhitespace] = useState(false);
  const [ignoreCase, setIgnoreCase] = useState(false);
  const [result, setResult] = useState<TextDiffResult | null>(null);

  const runDiff = async () => {
    try {
      const res = await diffText({ left, right, ignoreWhitespace, ignoreCase });
      setResult(res);
    } catch (err) {
      notifyError(err, "文本对比失败");
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-3">
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input
              type="checkbox"
              checked={ignoreWhitespace}
              onChange={(e) => setIgnoreWhitespace(e.target.checked)}
              className="accent-blue-600"
            />
            忽略空白差异
          </label>
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input
              type="checkbox"
              checked={ignoreCase}
              onChange={(e) => setIgnoreCase(e.target.checked)}
              className="accent-blue-600"
            />
            忽略大小写
          </label>
        </div>

        <button
          type="button"
          onClick={() => void runDiff()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 font-medium text-white hover:bg-blue-500"
        >
          <GitCompare className="h-3.5 w-3.5" />
          执行行级对比
        </button>
      </div>

      <div className="grid h-44 shrink-0 grid-cols-2 gap-3">
        <textarea
          value={left}
          onChange={(e) => setLeft(e.target.value)}
          spellCheck={false}
          placeholder="左侧原始文本"
          className="font-mono-code resize-none rounded-xl border p-2.5 outline-none select-text"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        />
        <textarea
          value={right}
          onChange={(e) => setRight(e.target.value)}
          spellCheck={false}
          placeholder="右侧目标文本"
          className="font-mono-code resize-none rounded-xl border p-2.5 outline-none select-text"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        />
      </div>

      {result && (
        <div
          className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div
            className="flex items-center gap-3 border-b px-3 py-1.5 text-[11px]"
            style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-surface-muted)" }}
          >
            <span className="font-semibold text-emerald-600 dark:text-emerald-400">
              +{result.addedLines} 新增
            </span>
            <span className="font-semibold text-rose-600 dark:text-rose-400">
              -{result.removedLines} 删除
            </span>
            <span className="opacity-70">{result.unchangedLines} 行一致</span>
          </div>
          <div className="font-mono-code flex-1 overflow-auto text-xs">
            {result.lines.map((line, idx) => (
              <div
                key={`${idx}-${line.kind}`}
                className={`flex items-start gap-2 px-3 py-0.5 ${
                  line.kind === "INSERT"
                    ? "bg-emerald-500/15 text-emerald-800 dark:text-emerald-200"
                    : line.kind === "DELETE"
                      ? "bg-rose-500/15 text-rose-800 dark:text-rose-200"
                      : ""
                }`}
              >
                <span className="w-8 shrink-0 text-right text-[10px] opacity-45">
                  {line.oldLine ?? ""}
                </span>
                <span className="w-8 shrink-0 text-right text-[10px] opacity-45">
                  {line.newLine ?? ""}
                </span>
                <span className="w-3 shrink-0 font-bold">
                  {line.kind === "INSERT" ? "+" : line.kind === "DELETE" ? "-" : " "}
                </span>
                <span className="min-w-0 flex-1 whitespace-pre-wrap break-all select-text">
                  {line.text}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
