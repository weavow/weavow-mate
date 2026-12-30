import { Settings } from "lucide-react";
import { ModuleIcon } from "@/components/ModuleIcon";
import { MODULE_REGISTRY } from "@/lib/ipc/types";
import { useAppStore } from "@/stores/useAppStore";

/** 左侧固定 56px 工具模块切换栏（⌘1 ~ ⌘6 + 设置 ⌘,）。 */
export function ActivityRail() {
  const activeModule = useAppStore((s) => s.workspace.activeModule);
  const setActiveModule = useAppStore((s) => s.setActiveModule);
  const setSettingsOpen = useAppStore((s) => s.setSettingsOpen);

  return (
    <aside
      className="flex w-14 shrink-0 flex-col items-center justify-between border-r py-2.5"
      style={{ backgroundColor: "var(--wa-rail)", borderColor: "var(--wa-border)" }}
    >
      <nav className="flex flex-col items-center gap-1.5" aria-label="工具模块导航">
        {MODULE_REGISTRY.map((mod) => {
          const active = mod.id === activeModule;
          return (
            <button
              key={mod.id}
              type="button"
              onClick={() => setActiveModule(mod.id)}
              title={`${mod.label} (${mod.shortcut})`}
              className={`group relative flex h-10 w-10 flex-col items-center justify-center rounded-lg transition ${
                active
                  ? "text-blue-600 dark:text-blue-400"
                  : "opacity-70 hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
              }`}
              style={active ? { backgroundColor: "var(--wa-accent-soft)" } : undefined}
            >
              <ModuleIcon module={mod.id} className="h-[18px] w-[18px]" />
              <span className="mt-0.5 text-[9px] font-medium leading-none">{mod.shortLabel}</span>
            </button>
          );
        })}
      </nav>

      <button
        type="button"
        onClick={() => setSettingsOpen(true)}
        title="偏好设置 (⌘,)"
        className="flex h-9 w-9 items-center justify-center rounded-lg opacity-75 transition hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
      >
        <Settings className="h-[18px] w-[18px]" />
      </button>
    </aside>
  );
}
