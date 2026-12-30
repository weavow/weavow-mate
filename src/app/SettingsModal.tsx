import { useState } from "react";
import { Download, FolderOpen, ShieldCheck, X } from "lucide-react";
import { exportDiagnostics } from "@/lib/ipc/api";
import { pickSaveFilePath } from "@/lib/ipc/client";
import type { ThemeMode } from "@/lib/ipc/types";
import { useAppStore } from "@/stores/useAppStore";

/** 偏好设置与脱敏诊断导出弹窗（⌘,）。 */
export function SettingsModal() {
  const open = useAppStore((s) => s.settingsOpen);
  const setOpen = useAppStore((s) => s.setSettingsOpen);
  const settings = useAppStore((s) => s.settings);
  const patchSettings = useAppStore((s) => s.patchSettings);
  const dataDir = useAppStore((s) => s.dataDir);
  const logDir = useAppStore((s) => s.logDir);
  const appVersion = useAppStore((s) => s.appVersion);
  const platform = useAppStore((s) => s.platform);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [exporting, setExporting] = useState(false);

  if (!open) {
    return null;
  }

  const handleExportDiagnostics = async () => {
    setExporting(true);
    try {
      const targetPath = await pickSaveFilePath(
        "weavow-diagnostics-sanitized.json",
        "脱敏诊断日志包",
        ["json"],
      );
      if (!targetPath) return;
      const res = await exportDiagnostics(targetPath);
      notify({
        tone: "success",
        title: "脱敏诊断包已导出",
        detail: `已汇总 ${res.count} 份日志文件（${Math.round(res.sizeBytes / 1024)} KiB），不含密码与正文数据`,
      });
    } catch (err) {
      notifyError(err, "导出诊断包失败");
    } finally {
      setExporting(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[2px]"
      onClick={() => setOpen(false)}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[85vh] w-full max-w-xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <span className="text-sm font-semibold">偏好设置</span>
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="rounded p-1 opacity-70 hover:opacity-100"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-5 overflow-y-auto p-4 text-xs">
          {/* 外观设置 */}
          <section className="space-y-2.5">
            <h3 className="text-[11px] font-semibold uppercase tracking-wider opacity-60">
              外观与工作台
            </h3>
            <div className="flex items-center justify-between">
              <span>主题模式</span>
              <div className="flex gap-1">
                {(
                  [
                    ["SYSTEM", "跟随系统"],
                    ["LIGHT", "浅色"],
                    ["DARK", "深色"],
                  ] as [ThemeMode, string][]
                ).map(([mode, label]) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => void patchSettings({ theme: mode })}
                    className={`rounded-md border px-2.5 py-1 transition ${
                      settings.theme === mode
                        ? "border-blue-500 bg-blue-500/15 font-medium text-blue-600 dark:text-blue-300"
                        : "opacity-75"
                    }`}
                    style={settings.theme === mode ? undefined : { borderColor: "var(--wa-border)" }}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            <div className="flex items-center justify-between">
              <span>编辑器 / 终端字号（11~22px）</span>
              <input
                type="number"
                min={11}
                max={22}
                value={settings.editorFontSize}
                onChange={(e) =>
                  void patchSettings({ editorFontSize: Number(e.target.value) })
                }
                className="font-mono-code w-20 rounded-md border px-2 py-1 text-right"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
            </div>

            <label className="flex cursor-pointer items-center justify-between">
              <span>启动时恢复上次打开的标签页（默认关闭）</span>
              <input
                type="checkbox"
                checked={settings.restoreTabsOnLaunch}
                onChange={(e) =>
                  void patchSettings({ restoreTabsOnLaunch: e.target.checked })
                }
                className="h-4 w-4 accent-blue-600"
              />
            </label>
          </section>

          {/* 安全护栏 */}
          <section className="space-y-2.5 border-t pt-4" style={{ borderColor: "var(--wa-border)" }}>
            <h3 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider opacity-60">
              <ShieldCheck className="h-3.5 w-3.5 text-emerald-500" />
              安全与执行护栏
            </h3>
            <label className="flex cursor-pointer items-center justify-between">
              <div>
                <div className="font-medium">PROD 生产环境高危语句二次确认</div>
                <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  拦截无 WHERE 的 DELETE/UPDATE、DROP、TRUNCATE 与 Redis FLUSHALL
                </div>
              </div>
              <input
                type="checkbox"
                checked={settings.prodSafetyGuard}
                onChange={(e) =>
                  void patchSettings({ prodSafetyGuard: e.target.checked })
                }
                className="h-4 w-4 accent-blue-600"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <div>
                <div className="font-medium">SSH 严格主机指纹校验（known_hosts）</div>
                <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  首次连接弹窗核验指纹，指纹变更默认阻断连接
                </div>
              </div>
              <input
                type="checkbox"
                checked={settings.strictHostKeyCheck}
                onChange={(e) =>
                  void patchSettings({ strictHostKeyCheck: e.target.checked })
                }
                className="h-4 w-4 accent-blue-600"
              />
            </label>
          </section>

          {/* 默认安全限额 */}
          <section className="space-y-2.5 border-t pt-4" style={{ borderColor: "var(--wa-border)" }}>
            <h3 className="text-[11px] font-semibold uppercase tracking-wider opacity-60">
              模块默认限额
            </h3>
            <div className="grid grid-cols-3 gap-3">
              <div>
                <label className="mb-1 block text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  SQL 默认行数上限
                </label>
                <input
                  type="number"
                  min={10}
                  max={100000}
                  value={settings.dbDefaultRowLimit}
                  onChange={(e) =>
                    void patchSettings({ dbDefaultRowLimit: Number(e.target.value) })
                  }
                  className="font-mono-code w-full rounded-md border px-2 py-1"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
              <div>
                <label className="mb-1 block text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  SQL 超时（ms）
                </label>
                <input
                  type="number"
                  min={0}
                  max={600000}
                  value={settings.dbQueryTimeoutMs}
                  onChange={(e) =>
                    void patchSettings({ dbQueryTimeoutMs: Number(e.target.value) })
                  }
                  className="font-mono-code w-full rounded-md border px-2 py-1"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
              <div>
                <label className="mb-1 block text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  SFTP 并发传输数
                </label>
                <input
                  type="number"
                  min={1}
                  max={8}
                  value={settings.sftpMaxConcurrentTransfers}
                  onChange={(e) =>
                    void patchSettings({
                      sftpMaxConcurrentTransfers: Number(e.target.value),
                    })
                  }
                  className="font-mono-code w-full rounded-md border px-2 py-1"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
            </div>
          </section>

          {/* 本地存储与诊断 */}
          <section className="space-y-2 border-t pt-4" style={{ borderColor: "var(--wa-border)" }}>
            <h3 className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider opacity-60">
              <FolderOpen className="h-3.5 w-3.5" />
              本地数据路径与脱敏诊断
            </h3>
            <div
              className="font-mono-code space-y-1 rounded-lg border p-2.5 text-[11px] select-text"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            >
              <div>版本：{appVersion} ({platform})</div>
              <div className="truncate">数据目录：{dataDir}</div>
              <div className="truncate">日志目录：{logDir}</div>
              <div>凭据托管：macOS Keychain (com.weavow.mate.credentials)</div>
            </div>

            <button
              type="button"
              disabled={exporting}
              onClick={() => void handleExportDiagnostics()}
              className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 font-medium hover:opacity-80 disabled:opacity-40"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <Download className="h-3.5 w-3.5" />
              {exporting ? "正在导出..." : "导出脱敏诊断日志包"}
            </button>
          </section>
        </div>
      </div>
    </div>
  );
}
