import { useState } from "react";
import { ArrowRight, Network, Plus, Square, X } from "lucide-react";
import {
  startPortForward,
  stopPortForward,
  type PortForwardInfo,
} from "@/lib/ipc/ssh";
import { useAppStore } from "@/stores/useAppStore";

interface PortForwardDrawerProps {
  open: boolean;
  sessionId: string | null;
  forwards: PortForwardInfo[];
  onChangeForwards: (next: PortForwardInfo[]) => void;
  onClose: () => void;
}

/** 本地回环端口转发管理抽屉（强制绑定 127.0.0.1，严禁暴露局域网）。 */
export function PortForwardDrawer({
  open,
  sessionId,
  forwards,
  onChangeForwards,
  onClose,
}: PortForwardDrawerProps) {
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [localPort, setLocalPort] = useState(0);
  const [remoteHost, setRemoteHost] = useState("127.0.0.1");
  const [remotePort, setRemotePort] = useState(3306);
  const [label, setLabel] = useState("");
  const [submitting, setSubmitting] = useState(false);

  if (!open) {
    return null;
  }

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!sessionId) return;
    setSubmitting(true);
    try {
      const created = await startPortForward(sessionId, {
        localPort: Number(localPort),
        remoteHost: remoteHost.trim(),
        remotePort: Number(remotePort),
        label: label.trim() || undefined,
      });
      onChangeForwards([...forwards, created]);
      setLabel("");
      notify({
        tone: "success",
        title: `端口转发已开启：${created.localAddr}`,
        detail: `流量已转发至 ${created.remoteHost}:${created.remotePort}`,
      });
    } catch (err) {
      notifyError(err, "启动端口转发失败");
    } finally {
      setSubmitting(false);
    }
  };

  const handleStop = async (forwardId: string) => {
    try {
      await stopPortForward(forwardId);
      onChangeForwards(forwards.filter((f) => f.forwardId !== forwardId));
      notify({ tone: "info", title: "端口转发已停止" });
    } catch (err) {
      notifyError(err, "停止端口转发失败");
    }
  };

  return (
    <div
      className="flex w-80 shrink-0 flex-col border-l text-xs"
      style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
    >
      <div
        className="flex items-center justify-between border-b px-3 py-2"
        style={{ borderColor: "var(--wa-border)" }}
      >
        <span className="inline-flex items-center gap-1.5 font-semibold">
          <Network className="h-3.5 w-3.5 text-blue-500" />
          本地端口转发（仅 127.0.0.1）
        </span>
        <button
          type="button"
          onClick={onClose}
          className="rounded p-1 opacity-70 hover:opacity-100"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <form
        onSubmit={(e) => void handleAdd(e)}
        className="space-y-2 border-b p-3"
        style={{ borderColor: "var(--wa-border)" }}
      >
        <div className="grid grid-cols-2 gap-2">
          <div>
            <label className="mb-0.5 block text-[11px] opacity-70">本地端口（0=自动）</label>
            <input
              type="number"
              min={0}
              max={65535}
              value={localPort}
              onChange={(e) => setLocalPort(Number(e.target.value))}
              className="font-mono-code w-full rounded border px-2 py-1"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
          </div>
          <div>
            <label className="mb-0.5 block text-[11px] opacity-70">远端目标端口</label>
            <input
              type="number"
              min={1}
              max={65535}
              required
              value={remotePort}
              onChange={(e) => setRemotePort(Number(e.target.value))}
              className="font-mono-code w-full rounded border px-2 py-1"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
          </div>
        </div>
        <div>
          <label className="mb-0.5 block text-[11px] opacity-70">远端目标主机</label>
          <input
            required
            value={remoteHost}
            onChange={(e) => setRemoteHost(e.target.value)}
            placeholder="127.0.0.1 或内网 DB IP"
            className="font-mono-code w-full rounded border px-2 py-1"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
        </div>
        <div>
          <input
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            placeholder="备注（可选，如 MySQL 隧道）"
            className="w-full rounded border px-2 py-1"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
        </div>
        <button
          type="submit"
          disabled={!sessionId || submitting}
          className="inline-flex w-full items-center justify-center gap-1 rounded-lg bg-blue-600 py-1.5 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
        >
          <Plus className="h-3.5 w-3.5" />
          开启本地转发
        </button>
      </form>

      <div className="flex-1 space-y-2 overflow-y-auto p-3">
        {forwards.length === 0 ? (
          <div className="py-8 text-center text-[11px] opacity-60">暂无运行中的端口转发</div>
        ) : (
          forwards.map((f) => (
            <div
              key={f.forwardId}
              className="rounded-lg border p-2.5"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-medium">{f.label ?? "本地端口转发"}</span>
                <button
                  type="button"
                  onClick={() => void handleStop(f.forwardId)}
                  className="inline-flex items-center gap-1 rounded bg-rose-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-rose-600 hover:bg-rose-500/25 dark:text-rose-300"
                >
                  <Square className="h-2.5 w-2.5" />
                  停止
                </button>
              </div>
              <div className="font-mono-code mt-1 flex items-center gap-1 text-[11px] opacity-80 select-text">
                <span>{f.localAddr}</span>
                <ArrowRight className="h-3 w-3 shrink-0" />
                <span className="truncate">
                  {f.remoteHost}:{f.remotePort}
                </span>
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
