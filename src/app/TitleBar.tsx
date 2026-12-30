import { PanelLeft, Plus, Search, X } from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { ModuleIcon } from "@/components/ModuleIcon";
import { useAppStore } from "@/stores/useAppStore";

/**
 * macOS 原生 Overlay 标题栏与多标签容器。
 *
 * 左侧为红黄绿交通灯留出 78px 安全区；空白区域支持原生窗口拖拽（data-tauri-drag-region）。
 */
export function TitleBar() {
  const workspace = useAppStore((s) => s.workspace);
  const toggleSidebar = useAppStore((s) => s.toggleSidebar);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const closeTab = useAppStore((s) => s.closeTab);
  const openNewTab = useAppStore((s) => s.openNewTab);
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);

  return (
    <header
      data-tauri-drag-region
      className="flex h-10 shrink-0 items-center border-b pr-3 pl-[78px]"
      style={{ backgroundColor: "var(--wa-rail)", borderColor: "var(--wa-border)" }}
    >
      <button
        type="button"
        onClick={toggleSidebar}
        title="切换资源侧栏 (⌘B)"
        className="mr-2 flex h-7 w-7 shrink-0 items-center justify-center rounded-md opacity-75 transition hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
      >
        <PanelLeft className="h-4 w-4" />
      </button>

      {/* 多标签页滚动容器 */}
      <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto py-1">
        {workspace.tabs.map((tab) => {
          const isActive = tab.id === workspace.activeTabId;
          return (
            <div
              key={tab.id}
              onClick={() => setActiveTab(tab.id)}
              role="tab"
              aria-selected={isActive}
              className={`group flex h-7 max-w-[200px] shrink-0 cursor-pointer items-center gap-1.5 rounded-md border px-2.5 text-xs transition ${
                isActive ? "font-medium shadow-xs" : "border-transparent opacity-75 hover:opacity-100"
              }`}
              style={
                isActive
                  ? {
                      backgroundColor: "var(--wa-surface)",
                      borderColor: "var(--wa-border)",
                    }
                  : undefined
              }
            >
              <ModuleIcon module={tab.module} className="h-3.5 w-3.5 shrink-0 opacity-80" />
              {tab.environmentTag && <EnvironmentBadge tag={tab.environmentTag} compact />}
              <span className="truncate">{tab.title}</span>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  closeTab(tab.id);
                }}
                title="关闭标签 (⌘W)"
                className="ml-0.5 rounded p-0.5 opacity-0 transition hover:bg-black/10 group-hover:opacity-80 dark:hover:bg-white/15"
              >
                <X className="h-3 w-3" />
              </button>
            </div>
          );
        })}

        <button
          type="button"
          onClick={() => openNewTab()}
          title="新建标签页 (⌘T)"
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md opacity-65 transition hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
        >
          <Plus className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Cmd+K 命令面板入口 */}
      <button
        type="button"
        onClick={() => setCommandPaletteOpen(true)}
        className="ml-2 flex h-7 shrink-0 items-center gap-2 rounded-md border px-2.5 text-[11px] transition hover:opacity-100"
        style={{
          backgroundColor: "var(--wa-surface)",
          borderColor: "var(--wa-border)",
          color: "var(--wa-text-muted)",
        }}
      >
        <Search className="h-3 w-3" />
        <span>命令面板</span>
        <kbd className="font-mono-code rounded border px-1 text-[10px]" style={{ borderColor: "var(--wa-border)" }}>
          ⌘K
        </kbd>
      </button>
    </header>
  );
}
