import { useEffect } from "react";
import { X } from "lucide-react";
import { ConnectionModal } from "@/components/ConnectionModal";
import { SafetyConfirmModal } from "@/components/SafetyConfirmModal";
import { MODULE_REGISTRY } from "@/lib/ipc/types";
import { ModuleWorkspaceView } from "@/modules/ModuleWorkspaceView";
import { useAppStore } from "@/stores/useAppStore";
import { ActivityRail } from "./ActivityRail";
import { CommandPalette } from "./CommandPalette";
import { ErrorBoundary } from "./ErrorBoundary";
import { SettingsModal } from "./SettingsModal";
import { Sidebar } from "./Sidebar";
import { StatusBar } from "./StatusBar";
import { TitleBar } from "./TitleBar";

/**
 * Weavow Mate 主工作台外壳。
 *
 * 负责启动引导、macOS 系统深浅色实时同步、全局 `Cmd` 快捷键分发与通知提示条渲染。
 */
export function App() {
  const initialize = useAppStore((s) => s.initialize);
  const settings = useAppStore((s) => s.settings);
  const toast = useAppStore((s) => s.toast);
  const clearToast = useAppStore((s) => s.clearToast);

  // 启动加载 BootstrapSnapshot
  useEffect(() => {
    void initialize();
  }, [initialize]);

  // 跟随 macOS 系统外观或用户手动主题
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const applyTheme = () => {
      const dark =
        settings.theme === "DARK" || (settings.theme === "SYSTEM" && media.matches);
      document.documentElement.dataset.theme = dark ? "dark" : "light";
      document.documentElement.classList.toggle("dark", dark);
    };
    applyTheme();
    media.addEventListener("change", applyTheme);
    return () => media.removeEventListener("change", applyTheme);
  }, [settings.theme]);

  // 应用基础字号与等宽字体变量
  useEffect(() => {
    document.documentElement.style.fontSize = `${settings.uiFontSize}px`;
    document.documentElement.style.setProperty("--wa-font-mono", settings.editorFontFamily);
  }, [settings.uiFontSize, settings.editorFontFamily]);

  // 自动关闭轻提示条
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => clearToast(), 4000);
    return () => clearTimeout(timer);
  }, [toast, clearToast]);

  // 全局 macOS 快捷键（仅匹配 Cmd+K / Cmd+T / Cmd+W / Cmd+, / Cmd+B / Cmd+1~6，严禁拦截 Ctrl 组合键以免冲突 vi/tmux/bash）
  useEffect(() => {
    const isMac = /mac/i.test(navigator.platform);
    const onKeyDown = (e: KeyboardEvent) => {
      const mod = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (!mod) return;
      const store = useAppStore.getState();

      if (e.key.toLowerCase() === "k") {
        e.preventDefault();
        store.setCommandPaletteOpen(!store.commandPaletteOpen);
        return;
      }
      if (e.key === ",") {
        e.preventDefault();
        store.setSettingsOpen(!store.settingsOpen);
        return;
      }
      if (e.key.toLowerCase() === "b") {
        e.preventDefault();
        store.toggleSidebar();
        return;
      }
      if (e.key.toLowerCase() === "t") {
        e.preventDefault();
        store.openNewTab();
        return;
      }
      if (e.key.toLowerCase() === "w") {
        const activeId = store.workspace.activeTabId;
        if (activeId) {
          e.preventDefault();
          store.closeTab(activeId);
        }
        return;
      }

      const num = Number(e.key);
      if (num >= 1 && num <= MODULE_REGISTRY.length) {
        e.preventDefault();
        const target = MODULE_REGISTRY[num - 1];
        if (target) {
          store.setActiveModule(target.id);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <ErrorBoundary>
      <div className="flex h-screen w-screen flex-col overflow-hidden">
        <TitleBar />
        <div className="flex min-h-0 flex-1 overflow-hidden">
          <ActivityRail />
          <Sidebar />
          <ModuleWorkspaceView />
        </div>
        <StatusBar />

        <CommandPalette />
        <SettingsModal />
        <ConnectionModal />
        <SafetyConfirmModal />

        {toast && (
          <div className="fixed right-4 bottom-9 z-50 max-w-sm">
            <div
              className={`flex items-start gap-2.5 rounded-lg border px-3.5 py-2.5 text-xs shadow-lg ${
                toast.tone === "error"
                  ? "border-rose-500/40 bg-rose-950/90 text-rose-100"
                  : toast.tone === "warning"
                    ? "border-amber-500/40 bg-amber-950/90 text-amber-100"
                    : toast.tone === "success"
                      ? "border-emerald-500/40 bg-emerald-950/90 text-emerald-100"
                      : "border-slate-500/40 bg-slate-900/95 text-slate-100"
              }`}
            >
              <div className="min-w-0 flex-1">
                <div className="font-semibold">{toast.title}</div>
                {toast.detail && <div className="mt-0.5 opacity-85">{toast.detail}</div>}
              </div>
              <button
                type="button"
                onClick={clearToast}
                className="rounded p-0.5 opacity-70 hover:opacity-100"
                aria-label="关闭通知"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        )}
      </div>
    </ErrorBoundary>
  );
}
