import { KeyRound, ShieldCheck } from "lucide-react";
import { useAppStore } from "@/stores/useAppStore";

/** 底部紧凑型桌面状态栏：展示版本、凭据托管状态、护栏状态与快捷键提示。 */
export function StatusBar() {
  const appVersion = useAppStore((s) => s.appVersion);
  const platform = useAppStore((s) => s.platform);
  const settings = useAppStore((s) => s.settings);
  const connectionCount = useAppStore((s) => s.connections.length);

  return (
    <footer
      className="flex h-6 shrink-0 items-center justify-between border-t px-3 text-[11px]"
      style={{
        backgroundColor: "var(--wa-rail)",
        borderColor: "var(--wa-border)",
        color: "var(--wa-text-muted)",
      }}
    >
      <div className="flex items-center gap-3">
        <span className="inline-flex items-center gap-1">
          <KeyRound className="h-3 w-3 text-emerald-500" />
          macOS Keychain
        </span>
        {settings.prodSafetyGuard && (
          <span className="inline-flex items-center gap-1">
            <ShieldCheck className="h-3 w-3 text-blue-500" />
            PROD 护栏开启
          </span>
        )}
        <span>已存连接：{connectionCount}</span>
      </div>

      <div className="font-mono-code flex items-center gap-3 text-[10px]">
        <span>⌘1~8 切模块 · ⌘T 新标签 · ⌘W 关闭 · ⌘K 命令</span>
        <span>
          v{appVersion} ({platform})
        </span>
      </div>
    </footer>
  );
}
