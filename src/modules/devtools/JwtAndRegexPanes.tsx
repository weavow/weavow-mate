import { useState } from "react";
import { CheckCircle2, KeyRound, Regex, ShieldAlert, ShieldCheck } from "lucide-react";
import {
  inspectJwt,
  testRegex,
  type JwtInspectResult,
  type RegexTestResult,
} from "@/lib/ipc/devtools";
import { useAppStore } from "@/stores/useAppStore";

const SAMPLE_JWT =
  "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1c2VyXzEwMDEiLCJuYW1lIjoiV2Vhdm93IERldiIsInJvbGUiOiJhZG1pbiIsImlhdCI6MTc2MDAwMDAwMCwiZXhwIjo0MTAyNDQ0ODAwfQ.TJVA95OrM7E2cBab30RMHrHDcEfxjoYZgeFONFh7HgQ";

/** JWT 本地结构解析与 HMAC 验签面板。 */
export function JwtPane() {
  const notifyError = useAppStore((s) => s.notifyError);
  const [token, setToken] = useState(SAMPLE_JWT);
  const [secret, setSecret] = useState("");
  const [result, setResult] = useState<JwtInspectResult | null>(null);

  const runInspect = async () => {
    try {
      const res = await inspectJwt({
        token,
        verifySecret: secret || undefined,
      });
      setResult(res);
    } catch (err) {
      notifyError(err, "JWT 解析失败");
    }
  };

  return (
    <div className="space-y-4 text-xs">
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <span className="font-medium opacity-75">JWT 令牌（自动识别并剥离 Bearer 前缀，100% 本地解析）</span>
          <button
            type="button"
            onClick={() => void runInspect()}
            className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 font-medium text-white hover:bg-blue-500"
          >
            <KeyRound className="h-3.5 w-3.5" />
            解析 / 验签
          </button>
        </div>

        <textarea
          rows={3}
          value={token}
          onChange={(e) => setToken(e.target.value)}
          spellCheck={false}
          placeholder="粘贴 eyJ... 三段式 JWT"
          className="font-mono-code w-full resize-none rounded-xl border p-3 outline-none focus:ring-2 focus:ring-blue-500/40 select-text"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        />

        <div className="flex items-center gap-2">
          <input
            type="password"
            value={secret}
            onChange={(e) => setSecret(e.target.value)}
            placeholder="可选：输入 HMAC 密钥验证 HS256 / HS384 / HS512 签名（绝不落盘或外传）"
            className="w-full rounded-lg border px-3 py-1.5 outline-none focus:ring-2 focus:ring-blue-500/40"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
        </div>
      </div>

      {result && (
        <div className="space-y-3">
          <div
            className="flex flex-wrap items-center gap-2 rounded-xl border px-3.5 py-2.5"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <span className="font-mono-code rounded bg-blue-500/15 px-2 py-0.5 font-semibold text-blue-600 dark:text-blue-300">
              {result.algorithm ?? "UNKNOWN"}
            </span>
            <span
              className={`inline-flex items-center gap-1 rounded px-2 py-0.5 font-semibold ${
                result.timeStatus === "VALID"
                  ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                  : result.timeStatus === "EXPIRED"
                    ? "bg-rose-500/15 text-rose-700 dark:text-rose-300"
                    : "bg-amber-500/15 text-amber-700 dark:text-amber-300"
              }`}
            >
              {result.timeStatus === "VALID" ? (
                <CheckCircle2 className="h-3.5 w-3.5" />
              ) : (
                <ShieldAlert className="h-3.5 w-3.5" />
              )}
              {result.timeStatus}
            </span>
            {result.signatureStatus !== "NOT_CHECKED" && (
              <span
                className={`inline-flex items-center gap-1 rounded px-2 py-0.5 font-semibold ${
                  result.signatureStatus === "VERIFIED"
                    ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                    : "bg-rose-500/15 text-rose-700 dark:text-rose-300"
                }`}
              >
                <ShieldCheck className="h-3.5 w-3.5" />
                签名：{result.signatureStatus}
              </span>
            )}
            <span className="opacity-75">{result.statusMessage}</span>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div className="flex flex-col">
              <span className="mb-1 text-[11px] font-medium opacity-70">Header</span>
              <pre
                className="font-mono-code max-h-64 overflow-auto rounded-xl border p-3 text-xs select-text"
                style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
              >
                {result.headerJson}
              </pre>
            </div>
            <div className="flex flex-col">
              <span className="mb-1 text-[11px] font-medium opacity-70">Payload</span>
              <pre
                className="font-mono-code max-h-64 overflow-auto rounded-xl border p-3 text-xs select-text"
                style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
              >
                {result.payloadJson}
              </pre>
            </div>
          </div>

          {(result.issuedAt || result.notBefore || result.expiresAt) && (
            <div
              className="font-mono-code grid grid-cols-1 gap-2 rounded-xl border p-3 text-[11px] sm:grid-cols-3"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div>iat：{result.issuedAt ?? "—"}</div>
              <div>nbf：{result.notBefore ?? "—"}</div>
              <div>exp：{result.expiresAt ?? "—"}</div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** 线性时间正则表达式测试与捕获组高亮面板。 */
export function RegexPane() {
  const notifyError = useAppStore((s) => s.notifyError);

  const [pattern, setPattern] = useState(String.raw`(?P<user>[a-zA-Z0-9._-]+)@(?P<domain>[a-zA-Z0-9.-]+)`);
  const [flags, setFlags] = useState("i");
  const [text, setText] = useState("运维告警联系人：ops@weavow.dev，研发：alice.li@example.com");
  const [replacement, setReplacement] = useState("$user [at] $domain");
  const [result, setResult] = useState<RegexTestResult | null>(null);

  const toggleFlag = (ch: string) => {
    setFlags((prev) => (prev.includes(ch) ? prev.replace(ch, "") : `${prev}${ch}`));
  };

  const runTest = async () => {
    try {
      const res = await testRegex({
        pattern,
        flags,
        text,
        replacement: replacement || undefined,
      });
      setResult(res);
    } catch (err) {
      notifyError(err, "正则执行失败");
    }
  };

  return (
    <div className="space-y-3 text-xs">
      <div className="flex flex-wrap items-center gap-2">
        <div
          className="flex min-w-[260px] flex-1 items-center rounded-lg border px-2.5 py-1.5"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <span className="font-mono-code mr-1 opacity-50">/</span>
          <input
            value={pattern}
            onChange={(e) => setPattern(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void runTest();
            }}
            className="font-mono-code flex-1 bg-transparent outline-none"
            placeholder="输入 Rust / PCRE 风格正则表达式"
          />
          <span className="font-mono-code ml-1 opacity-50">/{flags}</span>
        </div>

        <div className="flex items-center gap-1">
          {(
            [
              ["i", "忽略大小写"],
              ["m", "多行 ^/$"],
              ["s", "点号含换行"],
              ["x", "忽略空白"],
            ] as [string, string][]
          ).map(([f, title]) => (
            <button
              key={f}
              type="button"
              title={title}
              onClick={() => toggleFlag(f)}
              className={`font-mono-code rounded border px-2 py-1.5 font-semibold ${
                flags.includes(f)
                  ? "border-blue-500 bg-blue-500/15 text-blue-600 dark:text-blue-300"
                  : "opacity-65"
              }`}
              style={flags.includes(f) ? undefined : { borderColor: "var(--wa-border)" }}
            >
              {f}
            </button>
          ))}
        </div>

        <button
          type="button"
          onClick={() => void runTest()}
          className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 font-medium text-white hover:bg-blue-500"
        >
          <Regex className="h-3.5 w-3.5" />
          执行测试
        </button>
      </div>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
        <div>
          <span className="mb-1 block text-[11px] font-medium opacity-70">测试文本</span>
          <textarea
            rows={5}
            value={text}
            onChange={(e) => setText(e.target.value)}
            spellCheck={false}
            className="font-mono-code w-full resize-none rounded-xl border p-2.5 outline-none select-text"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
        </div>
        <div>
          <span className="mb-1 block text-[11px] font-medium opacity-70">
            替换模板（选填，支持 $1 / $name 引用捕获组）
          </span>
          <input
            value={replacement}
            onChange={(e) => setReplacement(e.target.value)}
            className="font-mono-code mb-2 w-full rounded-lg border px-2.5 py-1.5 outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
          {result?.replacedPreview !== undefined && (
            <pre
              className="font-mono-code max-h-24 overflow-auto rounded-lg border p-2.5 text-[11px] select-text"
              style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
            >
              {result.replacedPreview}
            </pre>
          )}
        </div>
      </div>

      {result && (
        <div
          className="rounded-xl border p-3"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div className="mb-2 font-semibold">
            命中 {result.totalMatches} 处匹配
            {result.truncated ? `（仅展示前 ${result.matches.length} 处）` : ""}
          </div>
          {result.matches.length === 0 ? (
            <div className="opacity-60">未匹配到任何内容</div>
          ) : (
            <div className="max-h-56 space-y-2 overflow-auto">
              {result.matches.map((m) => (
                <div
                  key={`${m.index}-${m.start}`}
                  className="rounded-lg border p-2.5"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                >
                  <div className="font-mono-code flex items-center justify-between">
                    <span className="font-semibold text-emerald-600 dark:text-emerald-400 select-text">
                      #{m.index + 1}: {m.fullMatch}
                    </span>
                    <span className="text-[10px] opacity-60">
                      [{m.start}..{m.end}]
                    </span>
                  </div>
                  {m.groups.length > 0 && (
                    <div className="mt-1.5 flex flex-wrap gap-1.5">
                      {m.groups.map((g) => (
                        <span
                          key={g.index}
                          className="font-mono-code rounded border px-1.5 py-0.5 text-[11px]"
                          style={{
                            borderColor: "var(--wa-border)",
                            backgroundColor: "var(--wa-surface)",
                          }}
                        >
                          {g.name ? `${g.name}($${g.index})` : `$${g.index}`}:{" "}
                          <strong>{g.text ?? "null"}</strong>
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
