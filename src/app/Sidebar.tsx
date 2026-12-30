import { useMemo, useState } from "react";
import {
  Download,
  Edit3,
  FolderPlus,
  KeyRound,
  Lock,
  Plus,
  Search,
  Trash2,
} from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { ConnectionKindIcon } from "@/components/ModuleIcon";
import { exportSanitizedConnections } from "@/lib/ipc/api";
import { pickSaveFilePath } from "@/lib/ipc/client";
import { MODULE_MAP, type ConnectionKind } from "@/lib/ipc/types";
import { useAppStore } from "@/stores/useAppStore";

/** 左侧可折叠资源侧栏：按当前工具模块展示远程连接树或本地常用片段。 */
export function Sidebar() {
  const workspace = useAppStore((s) => s.workspace);
  const connections = useAppStore((s) => s.connections);
  const groups = useAppStore((s) => s.groups);
  const snippets = useAppStore((s) => s.snippets);
  const openConnectionTab = useAppStore((s) => s.openConnectionTab);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const removeConnection = useAppStore((s) => s.removeConnection);
  const upsertGroup = useAppStore((s) => s.upsertGroup);
  const upsertSnippet = useAppStore((s) => s.upsertSnippet);
  const removeSnippet = useAppStore((s) => s.removeSnippet);
  const loadSnippetIntoWorkspace = useAppStore((s) => s.loadSnippetIntoWorkspace);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [keyword, setKeyword] = useState("");
  const [newGroupName, setNewGroupName] = useState("");
  const [showGroupInput, setShowGroupInput] = useState(false);

  const activeModule = workspace.activeModule;
  const descriptor = MODULE_MAP[activeModule];
  const isRemoteModule = descriptor.connectionKinds.length > 0;

  const filteredConnections = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return connections.filter((c) => {
      if (!descriptor.connectionKinds.includes(c.kind)) {
        return false;
      }
      if (!kw) return true;
      return (
        c.name.toLowerCase().includes(kw) ||
        c.host.toLowerCase().includes(kw) ||
        c.environmentTag.toLowerCase().includes(kw)
      );
    });
  }, [connections, descriptor.connectionKinds, keyword]);

  const filteredSnippets = useMemo(() => {
    const kw = keyword.trim().toLowerCase();
    return snippets.filter((s) => {
      if (s.module !== activeModule) return false;
      if (!kw) return true;
      return (
        s.title.toLowerCase().includes(kw) || s.content.toLowerCase().includes(kw)
      );
    });
  }, [snippets, activeModule, keyword]);

  if (!workspace.sidebarOpen) {
    return null;
  }

  const defaultKind: ConnectionKind = descriptor.connectionKinds[0] ?? "SSH";

  const handleCreateGroup = async () => {
    if (!newGroupName.trim()) return;
    try {
      await upsertGroup({ kind: "ALL", name: newGroupName.trim() });
      setNewGroupName("");
      setShowGroupInput(false);
    } catch (err) {
      notifyError(err, "新建分组失败");
    }
  };

  const handleExportSanitized = async () => {
    try {
      const target = await pickSaveFilePath(
        "weavow-connections-sanitized.json",
        "JSON 配置文件",
        ["json"],
      );
      if (!target) return;
      const res = await exportSanitizedConnections(target);
      notify({
        tone: "success",
        title: `已导出 ${res.count} 条脱敏连接配置`,
        detail: "导出文件不包含任何密码与 macOS 钥匙串凭据",
      });
    } catch (err) {
      notifyError(err, "导出连接配置失败");
    }
  };

  const handleQuickAddSnippet = async () => {
    try {
      await upsertSnippet({
        module: activeModule,
        title: `${descriptor.shortLabel} 示例片段`,
        content:
          activeModule === "JSON"
            ? '{"service":"weavow-mate","status":"ok"}'
            : "2026-12-27T21:00:00+08:00",
        tags: ["示例"],
      });
    } catch (err) {
      notifyError(err, "新增片段失败");
    }
  };

  const groupNameMap = new Map(groups.map((g) => [g.id, g.name]));

  return (
    <aside
      className="flex shrink-0 flex-col border-r"
      style={{
        width: `${workspace.sidebarWidth}px`,
        backgroundColor: "var(--wa-surface)",
        borderColor: "var(--wa-border)",
      }}
    >
      {/* 头部标题与操作按钮 */}
      <div
        className="flex items-center justify-between border-b px-3 py-2.5"
        style={{ borderColor: "var(--wa-border)" }}
      >
        <span className="text-xs font-semibold tracking-wide">
          {isRemoteModule ? `${descriptor.shortLabel} 连接` : `${descriptor.shortLabel} 片段`}
        </span>
        <div className="flex items-center gap-1">
          {isRemoteModule ? (
            <>
              <button
                type="button"
                onClick={() => setShowGroupInput((v) => !v)}
                title="新建分组"
                className="rounded p-1 opacity-70 hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
              >
                <FolderPlus className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => void handleExportSanitized()}
                title="导出脱敏连接配置"
                className="rounded p-1 opacity-70 hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
              >
                <Download className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => openConnectionModal({ defaultKind })}
                title="新建连接"
                className="rounded bg-blue-600 p-1 text-white hover:bg-blue-500"
              >
                <Plus className="h-3.5 w-3.5" />
              </button>
            </>
          ) : (
            <button
              type="button"
              onClick={() => void handleQuickAddSnippet()}
              title="保存示例片段"
              className="rounded bg-blue-600 p-1 text-white hover:bg-blue-500"
            >
              <Plus className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>

      {/* 检索栏 */}
      <div className="border-b p-2" style={{ borderColor: "var(--wa-border)" }}>
        <div
          className="flex items-center gap-1.5 rounded-md border px-2 py-1"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        >
          <Search className="h-3.5 w-3.5 opacity-50" />
          <input
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            placeholder={isRemoteModule ? "搜索名称 / 主机 / PROD..." : "搜索常用片段..."}
            className="w-full bg-transparent text-xs outline-none"
          />
        </div>
        {showGroupInput && isRemoteModule && (
          <div className="mt-2 flex items-center gap-1">
            <input
              value={newGroupName}
              onChange={(e) => setNewGroupName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleCreateGroup();
              }}
              placeholder="输入新分组名称"
              className="flex-1 rounded border px-2 py-1 text-xs outline-none"
              style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
            />
            <button
              type="button"
              onClick={() => void handleCreateGroup()}
              className="rounded bg-blue-600 px-2 py-1 text-[11px] font-medium text-white"
            >
              添加
            </button>
          </div>
        )}
      </div>

      {/* 资源列表 */}
      <div className="flex-1 overflow-y-auto p-2">
        {isRemoteModule ? (
          filteredConnections.length === 0 ? (
            <div className="px-2 py-8 text-center text-xs" style={{ color: "var(--wa-text-muted)" }}>
              <p>暂无 {descriptor.shortLabel} 连接</p>
              <button
                type="button"
                onClick={() => openConnectionModal({ defaultKind })}
                className="mt-2 inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-[11px] font-medium hover:opacity-100"
                style={{ borderColor: "var(--wa-border)" }}
              >
                <Plus className="h-3 w-3" />
                新建连接
              </button>
            </div>
          ) : (
            <div className="space-y-1">
              {filteredConnections.map((conn) => (
                <div
                  key={conn.id}
                  onClick={() => openConnectionTab(conn, activeModule === "SFTP" ? "SFTP" : undefined)}
                  className="group flex cursor-pointer items-start justify-between rounded-lg border border-transparent px-2.5 py-2 transition hover:border-blue-500/30 hover:bg-blue-500/5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <ConnectionKindIcon kind={conn.kind} className="h-3.5 w-3.5 shrink-0 opacity-75" />
                      <span className="truncate text-xs font-medium">{conn.name}</span>
                    </div>
                    <div
                      className="font-mono-code mt-0.5 truncate text-[11px]"
                      style={{ color: "var(--wa-text-muted)" }}
                    >
                      {conn.host}:{conn.port}
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-1">
                      <EnvironmentBadge tag={conn.environmentTag} />
                      {conn.readOnly && (
                        <span className="inline-flex items-center gap-0.5 rounded bg-slate-500/15 px-1 py-0.5 text-[10px]">
                          <Lock className="h-2.5 w-2.5" />
                          只读
                        </span>
                      )}
                      {conn.hasSecret && (
                        <span
                          title="凭据托管于 macOS Keychain"
                          className="inline-flex items-center text-emerald-500"
                        >
                          <KeyRound className="h-3 w-3" />
                        </span>
                      )}
                      {conn.groupId && groupNameMap.has(conn.groupId) && (
                        <span
                          className="rounded px-1 py-0.5 text-[10px]"
                          style={{
                            backgroundColor: "var(--wa-surface-muted)",
                            color: "var(--wa-text-muted)",
                          }}
                        >
                          {groupNameMap.get(conn.groupId)}
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="ml-1 flex shrink-0 items-center gap-0.5 opacity-0 transition group-hover:opacity-100">
                    <button
                      type="button"
                      title="编辑连接"
                      onClick={(e) => {
                        e.stopPropagation();
                        openConnectionModal({ editingId: conn.id });
                      }}
                      className="rounded p-1 hover:bg-black/10 dark:hover:bg-white/10"
                    >
                      <Edit3 className="h-3 w-3" />
                    </button>
                    <button
                      type="button"
                      title="删除连接"
                      onClick={(e) => {
                        e.stopPropagation();
                        void removeConnection(conn.id).catch((err) =>
                          notifyError(err, "删除连接失败"),
                        );
                      }}
                      className="rounded p-1 text-rose-500 hover:bg-rose-500/10"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )
        ) : filteredSnippets.length === 0 ? (
          <div className="px-2 py-8 text-center text-xs" style={{ color: "var(--wa-text-muted)" }}>
            <p>暂无 {descriptor.shortLabel} 常用片段</p>
            <p className="mt-1 text-[11px] opacity-80">可点击右上角 + 保存常用模板</p>
          </div>
        ) : (
          <div className="space-y-1">
            {filteredSnippets.map((item) => (
              <div
                key={item.id}
                onClick={() => loadSnippetIntoWorkspace(item.module, item.content)}
                className="group cursor-pointer rounded-lg border px-2.5 py-2 text-xs transition hover:border-blue-500/40"
                style={{ borderColor: "var(--wa-border)", backgroundColor: "var(--wa-bg)" }}
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="truncate font-medium">{item.title}</span>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      void removeSnippet(item.id).catch((err) => notifyError(err, "删除片段失败"));
                    }}
                    className="rounded p-0.5 text-rose-500 opacity-0 hover:bg-rose-500/10 group-hover:opacity-100"
                    title="删除片段"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
                <pre
                  className="font-mono-code mt-1 truncate text-[10px]"
                  style={{ color: "var(--wa-text-muted)" }}
                >
                  {item.content}
                </pre>
              </div>
            ))}
          </div>
        )}
      </div>
    </aside>
  );
}
