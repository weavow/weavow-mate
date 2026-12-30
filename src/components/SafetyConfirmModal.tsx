import { useState } from "react";
import { AlertTriangle, ShieldAlert, X } from "lucide-react";
import { useAppStore } from "@/stores/useAppStore";
import { EnvironmentBadge } from "./EnvironmentBadge";

/**
 * 生产环境高危操作通用二次确认弹窗（SPEC-001 FR-06）。
 *
 * 用于承接 `WA_DB_SAFETY_BLOCKED` / `WA_REDIS_SAFETY_BLOCKED`，强制用户输入确认关键字。
 */
export function SafetyConfirmModal() {
  const safetyConfirm = useAppStore((s) => s.safetyConfirm);
  const closeSafetyConfirm = useAppStore((s) => s.closeSafetyConfirm);
  const [typed, setTyped] = useState("");

  if (!safetyConfirm) {
    return null;
  }

  const matched = typed.trim().toUpperCase() === safetyConfirm.confirmKeyword.toUpperCase();

  const handleClose = () => {
    setTyped("");
    closeSafetyConfirm();
  };

  const handleConfirm = () => {
    if (!matched) {
      return;
    }
    const callback = safetyConfirm.onConfirm;
    setTyped("");
    closeSafetyConfirm();
    callback();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-[2px]">
      <div
        className="w-full max-w-lg overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex items-center justify-between border-b bg-rose-500/10 px-4 py-3 border-rose-500/30">
          <div className="flex items-center gap-2 text-rose-600 dark:text-rose-400">
            <ShieldAlert className="h-4 w-4" />
            <span className="text-sm font-semibold">{safetyConfirm.title}</span>
            <EnvironmentBadge tag={safetyConfirm.environmentTag} />
          </div>
          <button
            type="button"
            onClick={handleClose}
            className="rounded p-1 opacity-70 hover:opacity-100"
            aria-label="关闭高危确认弹窗"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-3 p-4 text-xs">
          <div className="flex items-start gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 p-3 text-amber-800 dark:text-amber-200">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            <div>
              <div className="font-semibold">
                拦截类型：{safetyConfirm.statementType}
              </div>
              <p className="mt-0.5 leading-relaxed">{safetyConfirm.reason}</p>
            </div>
          </div>

          <div>
            <div className="mb-1 text-[11px] font-medium" style={{ color: "var(--wa-text-muted)" }}>
              待执行语句预览
            </div>
            <pre
              className="font-mono-code max-h-32 overflow-auto rounded-lg border p-2.5 text-[11px] select-text"
              style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
            >
              {safetyConfirm.statementPreview}
            </pre>
          </div>

          <div>
            <label className="mb-1 block text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              请输入 <strong className="text-rose-500">{safetyConfirm.confirmKeyword}</strong>{" "}
              以确认继续执行：
            </label>
            <input
              type="text"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              placeholder={`输入 ${safetyConfirm.confirmKeyword}`}
              autoFocus
              className="font-mono-code w-full rounded-lg border px-3 py-2 text-xs outline-none focus:ring-2 focus:ring-rose-500/40"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
          </div>
        </div>

        <div
          className="flex items-center justify-end gap-2 border-t px-4 py-3"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <button
            type="button"
            onClick={handleClose}
            className="rounded-lg border px-3 py-1.5 text-xs font-medium hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
          >
            取消
          </button>
          <button
            type="button"
            disabled={!matched}
            onClick={handleConfirm}
            className="rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-rose-500 disabled:cursor-not-allowed disabled:opacity-40"
          >
            确认执行高危操作
          </button>
        </div>
      </div>
    </div>
  );
}
