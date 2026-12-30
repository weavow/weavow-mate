import { useRef, useState } from "react";
import { Send, Terminal, Trash2, X } from "lucide-react";
import { normalizeIpcError } from "@/lib/ipc/client";
import {
  executeRedisCommand,
  type RedisCommandResult,
  type RedisSessionInfo,
} from "@/lib/ipc/redis";
import { useAppStore } from "@/stores/useAppStore";

interface RedisCliPaneProps {
  open: boolean;
  session: RedisSessionInfo | null;
  onClose: () => void;
  onAfterMutate?: () => void;
}

/**
 * Redis 内置交互命令行抽屉（支持命令历史 `↑/↓`、快捷诊断指令与 `PROD`/只读护栏）。
 */
export function RedisCliPane({ open, session, onClose, onAfterMutate }: RedisCliPaneProps) {
  const requestSafetyConfirm = useAppStore((s) => s.requestSafetyConfirm);
  const notifyError = useAppStore((s) => s.notifyError);

  const [input, setInput] = useState("");
  const [logs, setLogs] = useState<RedisCommandResult[]>([]);
  const [history, setHistory] = useState<string[]>([]);
  const [cursor, setCursor] = useState(-1);
  const [running, setRunning] = useState(false);

  const logEndRef = useRef<HTMLDivElement | null>(null);

  if (!open) return null;

  const runCommand = async (line: string, confirmToken?: string) => {
    if (!session) return;
    const trimmed = line.trim();
    if (!trimmed) return;
    setRunning(true);
    try {
      const res = await executeRedisCommand({
        sessionId: session.sessionId,
        commandLine: trimmed,
        confirmToken,
      });
      setLogs((prev) => [...prev.slice(-199), res]);
      setHistory((prev) => [trimmed, ...prev.filter((h) => h !== trimmed)].slice(0, 50));
      setCursor(-1);
      setInput("");
      requestAnimationFrame(() => logEndRef.current?.scrollIntoView({ behavior: "smooth" }));
      if (!res.isError) {
        onAfterMutate?.();
      }
    } catch (err) {
      const normalized = normalizeIpcError(err);
      if (normalized.code === "WA_REDIS_SAFETY_BLOCKED") {
        const details = normalized.details ?? {};
        const token = typeof details.confirmToken === "string" ? details.confirmToken : undefined;
        const stmtType = String(details.statementType ?? "DANGEROUS CMD");
        requestSafetyConfirm({
          title: "生产 Redis 高危命令二次确认",
          environmentTag: session.environmentTag,
          statementType: stmtType,
          reason: normalized.message,
          statementPreview: trimmed,
          confirmKeyword: "CONFIRM",
          onConfirm: () => {
            void runCommand(trimmed, token);
          },
        });
        return;
      }
      setLogs((prev) => [
        ...prev.slice(-199),
        {
          commandLine: trimmed,
          output: `${normalized.code}: ${normalized.message}`,
          valueType: "ERROR",
          executionMs: 0,
          isError: true,
        },
      ]);
      notifyError(normalized, "Redis 命令被拦截或执行失败");
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="flex h-60 shrink-0 flex-col border-t border-[#253043] bg-[#0f131a] text-[#e6edf3]">
      <div className="flex shrink-0 items-center justify-between border-b border-[#202938] px-3 py-1.5 text-xs">
        <div className="flex items-center gap-2">
          <Terminal className="h-3.5 w-3.5 text-emerald-400" />
          <span className="font-semibold">Redis CLI</span>
          {session && (
            <span className="font-mono-code text-[11px] text-slate-400">
              {session.host}:{session.port} [db{session.dbIndex}]
            </span>
          )}
          <div className="ml-2 hidden items-center gap-1 sm:flex">
            {["PING", "DBSIZE", "INFO server"].map((cmd) => (
              <button
                key={cmd}
                type="button"
                disabled={!session || running}
                onClick={() => void runCommand(cmd)}
                className="font-mono-code rounded border border-[#2a3447] bg-[#1a2230] px-1.5 py-0.2 text-[10px] text-slate-300 hover:text-white disabled:opacity-40"
              >
                {cmd}
              </button>
            ))}
          </div>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setLogs([])}
            className="rounded p-1 text-slate-400 hover:bg-white/10 hover:text-white"
            title="清空输出"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-slate-400 hover:bg-white/10 hover:text-white"
            title="收起 CLI"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* 输出日志区 */}
      <div className="font-mono-code min-h-0 flex-1 space-y-2 overflow-y-auto px-3 py-2 text-xs select-text">
        {logs.length === 0 ? (
          <div className="text-slate-500">
            输入原生 Redis 命令回车执行（例如：PING、GET key、TTL key）；支持 ↑/↓ 翻阅历史。
          </div>
        ) : (
          logs.map((entry, idx) => (
            <div key={idx} className="space-y-0.5">
              <div className="flex items-center justify-between gap-2 text-blue-400">
                <span>&gt; {entry.commandLine}</span>
                <span className="text-[10px] text-slate-500">{entry.executionMs} ms</span>
              </div>
              <pre
                className={`whitespace-pre-wrap break-all ${
                  entry.isError ? "text-rose-400" : "text-emerald-200"
                }`}
              >
                {entry.output}
              </pre>
            </div>
          ))
        )}
        <div ref={logEndRef} />
      </div>

      {/* 底部命令输入行 */}
      <div className="flex shrink-0 items-center gap-2 border-t border-[#202938] bg-[#141923] px-3 py-1.5">
        <span className="font-mono-code text-xs text-emerald-400">&gt;</span>
        <input
          value={input}
          disabled={!session || running}
          onChange={(e) => {
            setInput(e.target.value);
            setCursor(-1);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              void runCommand(input);
            } else if (e.key === "ArrowUp" && history.length > 0) {
              e.preventDefault();
              const next = Math.min(cursor + 1, history.length - 1);
              setCursor(next);
              setInput(history[next] ?? "");
            } else if (e.key === "ArrowDown" && cursor >= 0) {
              e.preventDefault();
              const next = cursor - 1;
              setCursor(next);
              setInput(next >= 0 ? (history[next] ?? "") : "");
            }
          }}
          placeholder={session ? "输入 Redis 命令并回车..." : "请先连接 Redis"}
          className="font-mono-code min-w-0 flex-1 bg-transparent text-xs text-slate-100 outline-none placeholder:text-slate-500"
        />
        <button
          type="button"
          disabled={!session || running || !input.trim()}
          onClick={() => void runCommand(input)}
          className="inline-flex items-center gap-1 rounded bg-blue-600 px-2.5 py-1 text-xs font-medium text-white hover:bg-blue-500 disabled:opacity-40"
        >
          <Send className="h-3 w-3" />
          执行
        </button>
      </div>
    </div>
  );
}
