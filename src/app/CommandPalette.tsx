import { useEffect, useMemo, useState } from "react";
import { Command, Plus, Search, Settings, ShieldAlert } from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { ConnectionKindIcon, ModuleIcon } from "@/components/ModuleIcon";
import { MODULE_REGISTRY } from "@/lib/ipc/types";
import { useAppStore } from "@/stores/useAppStore";

interface PaletteItem {
  id: string;
  group: string;
  title: string;
  subtitle?: string;
  shortcut?: string;
  run: () => void;
  icon: React.ReactNode;
  badge?: React.ReactNode;
}

/** macOS Spotlight 风格的全局命令面板（⌘K）。 */
export function CommandPalette() {
  const open = useAppStore((s) => s.commandPaletteOpen);
  const setOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const connections = useAppStore((s) => s.connections);
  const setActiveModule = useAppStore((s) => s.setActiveModule);
  const openConnectionTab = useAppStore((s) => s.openConnectionTab);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const setSettingsOpen = useAppStore((s) => s.setSettingsOpen);
  const requestSafetyConfirm = useAppStore((s) => s.requestSafetyConfirm);
  const notify = useAppStore((s) => s.notify);

  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);

  const items = useMemo<PaletteItem[]>(() => {
    const list: PaletteItem[] = [
      ...MODULE_REGISTRY.map((mod) => ({
        id: `mod-${mod.id}`,
        group: "工具模块",
        title: `切换到 ${mod.label}`,
        subtitle: mod.description,
        shortcut: mod.shortcut,
        icon: <ModuleIcon module={mod.id} className="h-4 w-4 text-blue-500" />,
        run: () => setActiveModule(mod.id),
      })),
      ...connections.map((conn) => ({
        id: `conn-${conn.id}`,
        group: "已保存连接",
        title: conn.name,
        subtitle: `${conn.kind} · ${conn.host}:${conn.port}`,
        icon: <ConnectionKindIcon kind={conn.kind} className="h-4 w-4 opacity-80" />,
        badge: <EnvironmentBadge tag={conn.environmentTag} />,
        run: () => openConnectionTab(conn),
      })),
      {
        id: "act-new-conn",
        group: "快捷操作",
        title: "新建远程连接（SSH / MySQL / PostgreSQL / Redis）",
        icon: <Plus className="h-4 w-4 text-emerald-500" />,
        run: () => openConnectionModal(),
      },
      {
        id: "act-settings",
        group: "快捷操作",
        title: "打开偏好设置与脱敏诊断导出",
        shortcut: "⌘,",
        icon: <Settings className="h-4 w-4 opacity-80" />,
        run: () => setSettingsOpen(true),
      },
      {
        id: "act-safety-demo",
        group: "安全演练",
        title: "预览 PROD 高危操作安全护栏二次确认",
        icon: <ShieldAlert className="h-4 w-4 text-rose-500" />,
        run: () =>
          requestSafetyConfirm({
            title: "生产环境高危语句拦截（WA_DB_SAFETY_BLOCKED）",
            environmentTag: "PROD",
            statementType: "DELETE（缺少 WHERE）",
            reason: "当前连接为生产环境（PROD），检测到缺少 WHERE 条件的 DELETE 语句，可能清空整张业务表。",
            statementPreview: "DELETE FROM orders;",
            confirmKeyword: "PROD-CONFIRM",
            onConfirm: () =>
              notify({ tone: "warning", title: "已通过二次确认演练（M0 未实际执行远端语句）" }),
          }),
      },
    ];

    const kw = query.trim().toLowerCase();
    if (!kw) return list;
    return list.filter(
      (item) =>
        item.title.toLowerCase().includes(kw) ||
        (item.subtitle && item.subtitle.toLowerCase().includes(kw)) ||
        item.group.toLowerCase().includes(kw),
    );
  }, [
    connections,
    query,
    setActiveModule,
    openConnectionTab,
    openConnectionModal,
    setSettingsOpen,
    requestSafetyConfirm,
    notify,
  ]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query, open]);

  if (!open) {
    return null;
  }

  const executeItem = (item?: PaletteItem) => {
    if (!item) return;
    setOpen(false);
    setQuery("");
    item.run();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/45 pt-[12vh] backdrop-blur-[2px]"
      onClick={() => setOpen(false)}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-xl overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div
          className="flex items-center gap-2 border-b px-3.5 py-3"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <Search className="h-4 w-4 opacity-50" />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                setOpen(false);
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIdx((i) => Math.min(i + 1, Math.max(0, items.length - 1)));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIdx((i) => Math.max(0, i - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                executeItem(items[selectedIdx]);
              }
            }}
            placeholder="搜索工具模块、已保存连接或快捷命令..."
            className="flex-1 bg-transparent text-sm outline-none"
          />
          <kbd
            className="font-mono-code rounded border px-1.5 py-0.5 text-[10px] opacity-60"
            style={{ borderColor: "var(--wa-border)" }}
          >
            ESC
          </kbd>
        </div>

        <div className="max-h-80 overflow-y-auto p-1.5">
          {items.length === 0 ? (
            <div className="py-10 text-center text-xs opacity-60">未找到匹配的模块或命令</div>
          ) : (
            items.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                onMouseEnter={() => setSelectedIdx(idx)}
                onClick={() => executeItem(item)}
                className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-xs transition ${
                  idx === selectedIdx ? "bg-blue-500/15" : ""
                }`}
              >
                <div className="flex min-w-0 items-center gap-2.5">
                  {item.icon}
                  <div className="min-w-0">
                    <div className="flex items-center gap-2 font-medium">
                      <span className="truncate">{item.title}</span>
                      {item.badge}
                    </div>
                    {item.subtitle && (
                      <div
                        className="truncate text-[11px]"
                        style={{ color: "var(--wa-text-muted)" }}
                      >
                        {item.subtitle}
                      </div>
                    )}
                  </div>
                </div>
                <div className="ml-2 flex shrink-0 items-center gap-2">
                  <span className="text-[10px] opacity-55">{item.group}</span>
                  {item.shortcut && (
                    <kbd
                      className="font-mono-code rounded border px-1.5 py-0.5 text-[10px]"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      {item.shortcut}
                    </kbd>
                  )}
                </div>
              </button>
            ))
          )}
        </div>

        <div
          className="flex items-center justify-between border-t px-3.5 py-2 text-[10px]"
          style={{ borderColor: "var(--wa-border)", color: "var(--wa-text-muted)" }}
        >
          <span className="flex items-center gap-1">
            <Command className="h-3 w-3" /> Weavow Mate 命令面板
          </span>
          <span>↑↓ 选择 · Enter 执行</span>
        </div>
      </div>
    </div>
  );
}
