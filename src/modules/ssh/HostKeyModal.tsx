import { AlertTriangle, ShieldCheck, X } from "lucide-react";

export interface HostKeyPrompt {
  changed: boolean;
  host: string;
  port: number;
  algorithm: string;
  fingerprintSha256: string;
  expectedFingerprint?: string;
}

interface HostKeyModalProps {
  prompt: HostKeyPrompt | null;
  onCancel: () => void;
  onTrust: (persist: boolean) => void;
}

/**
 * SSH Host Key 指纹首次确认（TOFU）与变更强警告弹窗。
 */
export function HostKeyModal({ prompt, onCancel, onTrust }: HostKeyModalProps) {
  if (!prompt) {
    return null;
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-[2px]">
      <div
        className="w-full max-w-lg overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div
          className={`flex items-center justify-between border-b px-4 py-3 ${
            prompt.changed
              ? "border-rose-500/40 bg-rose-500/15 text-rose-600 dark:text-rose-300"
              : "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300"
          }`}
        >
          <div className="flex items-center gap-2 text-sm font-semibold">
            {prompt.changed ? (
              <AlertTriangle className="h-4 w-4" />
            ) : (
              <ShieldCheck className="h-4 w-4" />
            )}
            <span>
              {prompt.changed
                ? "高危警告：SSH 主机公钥指纹发生变更"
                : "首次连接：请核验 SSH 主机公钥指纹"}
            </span>
          </div>
          <button
            type="button"
            onClick={onCancel}
            className="rounded p-1 opacity-70 hover:opacity-100"
            aria-label="关闭指纹确认"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-3 p-4 text-xs">
          <p className="leading-relaxed opacity-85">
            {prompt.changed
              ? "远端主机返回的公钥指纹与本地 known_hosts 记录不一致。这可能是服务器重装导致，也可能是中间人攻击（MITM），请务必向运维核实后再决定是否替换。"
              : "这是首次连接到该 SSH 主机，请确认下方 SHA-256 指纹与目标服务器一致。"}
          </p>

          <div
            className="font-mono-code space-y-1.5 rounded-lg border p-3 text-[11px] select-text"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            <div>
              <span className="opacity-60">目标主机：</span>
              {prompt.host}:{prompt.port}
            </div>
            <div>
              <span className="opacity-60">公钥算法：</span>
              {prompt.algorithm}
            </div>
            {prompt.expectedFingerprint && (
              <div className="break-all text-rose-600 dark:text-rose-400">
                <span className="opacity-70">历史指纹：</span>
                {prompt.expectedFingerprint}
              </div>
            )}
            <div className="break-all font-semibold text-blue-600 dark:text-blue-400">
              <span className="font-normal opacity-70">当前指纹：</span>
              {prompt.fingerprintSha256}
            </div>
          </div>
        </div>

        <div
          className="flex flex-wrap items-center justify-end gap-2 border-t px-4 py-3 text-xs"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <button
            type="button"
            onClick={onCancel}
            className="rounded-lg border px-3 py-1.5 font-medium hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
          >
            拒绝连接
          </button>
          <button
            type="button"
            onClick={() => onTrust(false)}
            className="rounded-lg border px-3 py-1.5 font-medium hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
          >
            仅本次信任
          </button>
          <button
            type="button"
            onClick={() => onTrust(true)}
            className={`rounded-lg px-3.5 py-1.5 font-semibold text-white ${
              prompt.changed
                ? "bg-rose-600 hover:bg-rose-500"
                : "bg-blue-600 hover:bg-blue-500"
            }`}
          >
            {prompt.changed ? "替换指纹并继续" : "写入 known_hosts 并连接"}
          </button>
        </div>
      </div>
    </div>
  );
}
