import { create } from "zustand";
import {
  bootstrapApp,
  deleteConnection as apiDeleteConnection,
  deleteSnippet as apiDeleteSnippet,
  listConnections,
  listGroups,
  listSnippets,
  saveConnection as apiSaveConnection,
  saveGroup as apiSaveGroup,
  saveSnippet as apiSaveSnippet,
  saveWorkspaceLayout,
  updateSettings as apiUpdateSettings,
} from "@/lib/ipc/api";
import { closeDbSession } from "@/lib/ipc/db";
import { closeEsSession } from "@/lib/ipc/es";
import { closeJsonTab } from "@/lib/ipc/json";
import { closeKafkaSession } from "@/lib/ipc/kafka";
import { closeRedisSession } from "@/lib/ipc/redis";
import { closeSftpSession, closeSshSession, type SftpSessionInfo } from "@/lib/ipc/ssh";
import { normalizeIpcError, type WeavowIpcError } from "@/lib/ipc/client";
import {
  MODULE_MAP,
  type AppSettings,
  type AppSettingsPatch,
  type ConnectionGroup,
  type ConnectionKind,
  type ConnectionSummary,
  type EnvironmentTag,
  type ModuleId,
  type SaveConnectionInput,
  type SaveGroupInput,
  type SaveSnippetInput,
  type SavedSnippet,
  type TabState,
  type WorkspaceLayout,
} from "@/lib/ipc/types";

export interface ToastNotice {
  id: string;
  tone: "info" | "success" | "warning" | "error";
  title: string;
  detail?: string;
}

export interface SafetyConfirmRequest {
  title: string;
  environmentTag: "PROD" | "STAGING" | "DEV";
  statementType: string;
  reason: string;
  statementPreview: string;
  confirmKeyword: string;
  onConfirm: () => void;
}

interface AppStoreState {
  initialized: boolean;
  loading: boolean;
  appVersion: string;
  platform: string;
  dataDir: string;
  logDir: string;
  settings: AppSettings;
  workspace: WorkspaceLayout;
  groups: ConnectionGroup[];
  connections: ConnectionSummary[];
  snippets: SavedSnippet[];
  commandPaletteOpen: boolean;
  settingsOpen: boolean;
  connectionModal: {
    open: boolean;
    editingId?: string;
    defaultKind?: ConnectionKind;
  };
  safetyConfirm: SafetyConfirmRequest | null;
  toast: ToastNotice | null;
  pendingSnippetLoad: { module: ModuleId; content: string; nonce: number } | null;
  /** 仅运行期内存映射：记录标签关联的活跃后端 sessionId，用于关闭标签自动回收与 SSH 批量广播。 */
  tabSessions: Record<
    string,
    {
      kind: "SSH" | "SFTP" | "DATABASE" | "REDIS" | "ELASTICSEARCH" | "KAFKA";
      sessionId: string;
      label?: string;
      environmentTag?: EnvironmentTag;
    }
  >;
  /** 从活跃 SSH 一键联动打开 SFTP 时暂存的已认证 SFTP 会话元信息。 */
  linkedSftpInit: Record<string, SftpSessionInfo>;
  /** SSH Batch Input 本次会话内存历史记录（去重，最多 50 条，不落盘以防敏感参数泄露）。 */
  sshBatchHistory: string[];

  initialize: () => Promise<void>;
  setActiveModule: (module: ModuleId) => void;
  toggleSidebar: () => void;
  openNewTab: (module?: ModuleId) => void;
  openConnectionTab: (conn: ConnectionSummary, moduleOverride?: ModuleId) => void;
  openLinkedSftpTab: (sftpInfo: SftpSessionInfo) => void;
  registerTabSession: (
    tabId: string,
    kind: "SSH" | "SFTP" | "DATABASE" | "REDIS" | "ELASTICSEARCH" | "KAFKA",
    sessionId: string,
    meta?: { label?: string; environmentTag?: EnvironmentTag },
  ) => void;
  unregisterTabSession: (tabId: string) => void;
  pushSshBatchHistory: (command: string) => void;
  clearSshBatchHistory: () => void;
  setActiveTab: (tabId: string) => void;
  closeTab: (tabId: string) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setSettingsOpen: (open: boolean) => void;
  openConnectionModal: (opts?: { editingId?: string; defaultKind?: ConnectionKind }) => void;
  closeConnectionModal: () => void;
  requestSafetyConfirm: (req: SafetyConfirmRequest) => void;
  closeSafetyConfirm: () => void;
  notify: (notice: Omit<ToastNotice, "id">) => void;
  notifyError: (err: unknown, fallbackTitle?: string) => WeavowIpcError;
  clearToast: () => void;
  loadSnippetIntoWorkspace: (module: ModuleId, content: string) => void;
  consumePendingSnippet: () => void;

  patchSettings: (patch: AppSettingsPatch) => Promise<void>;
  refreshResources: () => Promise<void>;
  upsertConnection: (
    profile: SaveConnectionInput,
    secrets?: Record<string, string>,
  ) => Promise<void>;
  removeConnection: (connectionId: string) => Promise<void>;
  upsertGroup: (group: SaveGroupInput) => Promise<void>;
  upsertSnippet: (snippet: SaveSnippetInput) => Promise<void>;
  removeSnippet: (snippetId: string) => Promise<void>;
}

const DEFAULT_SETTINGS: AppSettings = {
  theme: "SYSTEM",
  uiFontSize: 13,
  editorFontFamily: "SF Mono, JetBrains Mono, Menlo, monospace",
  editorFontSize: 13,
  restoreTabsOnLaunch: false,
  logRetentionDays: 7,
  prodSafetyGuard: true,
  strictHostKeyCheck: true,
  jsonDefaultIndent: 2,
  jsonLargeFileThresholdBytes: 2 * 1024 * 1024,
  dbDefaultRowLimit: 1000,
  dbQueryTimeoutMs: 30000,
  sftpMaxConcurrentTransfers: 3,
};

const DEFAULT_LAYOUT: WorkspaceLayout = {
  activeModule: "JSON",
  sidebarOpen: true,
  sidebarWidth: 260,
  activeTabId: "tab-welcome-json",
  tabs: [
    {
      id: "tab-welcome-json",
      module: "JSON",
      title: "JSON 格式化",
    },
  ],
};

let persistTimer: ReturnType<typeof setTimeout> | null = null;

function schedulePersistWorkspace(layout: WorkspaceLayout): void {
  if (persistTimer) {
    clearTimeout(persistTimer);
  }
  persistTimer = setTimeout(() => {
    void saveWorkspaceLayout(layout).catch(() => {
      // 布局自动保存失败不阻断用户交互
    });
  }, 250);
}

function defaultModuleForConnectionKind(kind: ConnectionKind): ModuleId {
  switch (kind) {
    case "SSH":
      return "SSH";
    case "MYSQL":
    case "POSTGRESQL":
      return "DATABASE";
    case "REDIS":
      return "REDIS";
    case "ELASTICSEARCH":
      return "ELASTICSEARCH";
    case "KAFKA":
      return "KAFKA";
  }
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  initialized: false,
  loading: true,
  appVersion: "0.1.0",
  platform: "macos",
  dataDir: "",
  logDir: "",
  settings: DEFAULT_SETTINGS,
  workspace: DEFAULT_LAYOUT,
  groups: [],
  connections: [],
  snippets: [],
  commandPaletteOpen: false,
  settingsOpen: false,
  connectionModal: { open: false },
  safetyConfirm: null,
  toast: null,
  pendingSnippetLoad: null,
  tabSessions: {},
  linkedSftpInit: {},
  sshBatchHistory: [],

  initialize: async () => {
    set({ loading: true });
    try {
      const snap = await bootstrapApp();
      set({
        initialized: true,
        loading: false,
        appVersion: snap.appVersion,
        platform: snap.platform,
        dataDir: snap.dataDir,
        logDir: snap.logDir,
        settings: snap.settings,
        workspace: snap.workspace,
        groups: snap.groups,
        connections: snap.connections,
        snippets: snap.snippets,
      });
    } catch (err) {
      set({ initialized: true, loading: false });
      get().notifyError(err, "初始化工作台失败");
    }
  },

  setActiveModule: (module) => {
    const { workspace } = get();
    const existingTab = workspace.tabs.find((t) => t.module === module);
    let nextLayout: WorkspaceLayout;
    if (existingTab) {
      nextLayout = {
        ...workspace,
        activeModule: module,
        activeTabId: existingTab.id,
      };
    } else {
      const newTab: TabState = {
        id: `tab-${module.toLowerCase()}-${Date.now()}`,
        module,
        title: MODULE_MAP[module].shortLabel,
      };
      nextLayout = {
        ...workspace,
        activeModule: module,
        activeTabId: newTab.id,
        tabs: [...workspace.tabs, newTab],
      };
    }
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
  },

  toggleSidebar: () => {
    const { workspace } = get();
    const nextLayout: WorkspaceLayout = {
      ...workspace,
      sidebarOpen: !workspace.sidebarOpen,
    };
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
  },

  openNewTab: (module) => {
    const { workspace } = get();
    const targetModule = module ?? workspace.activeModule;
    const count = workspace.tabs.filter((t) => t.module === targetModule).length + 1;
    const newTab: TabState = {
      id: `tab-${targetModule.toLowerCase()}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      module: targetModule,
      title: `${MODULE_MAP[targetModule].shortLabel} #${count}`,
    };
    const nextLayout: WorkspaceLayout = {
      ...workspace,
      activeModule: targetModule,
      activeTabId: newTab.id,
      tabs: [...workspace.tabs, newTab],
    };
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
  },

  openConnectionTab: (conn, moduleOverride) => {
    const { workspace } = get();
    const targetModule = moduleOverride ?? defaultModuleForConnectionKind(conn.kind);
    const existing = workspace.tabs.find(
      (t) => t.connectionId === conn.id && t.module === targetModule,
    );
    if (existing) {
      const nextLayout: WorkspaceLayout = {
        ...workspace,
        activeModule: targetModule,
        activeTabId: existing.id,
      };
      set({ workspace: nextLayout });
      schedulePersistWorkspace(nextLayout);
      return;
    }

    const tab: TabState = {
      id: `tab-conn-${conn.id}-${targetModule.toLowerCase()}`,
      module: targetModule,
      title: moduleOverride === "SFTP" ? `SFTP · ${conn.name}` : conn.name,
      connectionId: conn.id,
      environmentTag: conn.environmentTag,
    };
    const nextLayout: WorkspaceLayout = {
      ...workspace,
      activeModule: targetModule,
      activeTabId: tab.id,
      tabs: [...workspace.tabs, tab],
    };
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
  },

  openLinkedSftpTab: (sftpInfo) => {
    const { workspace, linkedSftpInit, tabSessions } = get();
    const tabId = `tab-sftp-linked-${sftpInfo.sftpSessionId}`;
    const tab: TabState = {
      id: tabId,
      module: "SFTP",
      title: `SFTP · ${sftpInfo.connectionName}`,
      connectionId: sftpInfo.connectionId,
      environmentTag: sftpInfo.environmentTag,
    };
    const nextLayout: WorkspaceLayout = {
      ...workspace,
      activeModule: "SFTP",
      activeTabId: tabId,
      tabs: [...workspace.tabs, tab],
    };
    set({
      workspace: nextLayout,
      linkedSftpInit: { ...linkedSftpInit, [tabId]: sftpInfo },
      tabSessions: {
        ...tabSessions,
        [tabId]: { kind: "SFTP", sessionId: sftpInfo.sftpSessionId },
      },
    });
    schedulePersistWorkspace(nextLayout);
  },

  registerTabSession: (tabId, kind, sessionId, meta) => {
    set((s) => ({
      tabSessions: {
        ...s.tabSessions,
        [tabId]: {
          kind,
          sessionId,
          label: meta?.label,
          environmentTag: meta?.environmentTag,
        },
      },
    }));
  },

  unregisterTabSession: (tabId) => {
    set((s) => {
      const next = { ...s.tabSessions };
      delete next[tabId];
      return { tabSessions: next };
    });
  },

  pushSshBatchHistory: (command) => {
    const trimmed = command.trim();
    if (!trimmed) return;
    set((s) => {
      const deduped = s.sshBatchHistory.filter((item) => item !== trimmed);
      return { sshBatchHistory: [trimmed, ...deduped].slice(0, 50) };
    });
  },

  clearSshBatchHistory: () => set({ sshBatchHistory: [] }),

  setActiveTab: (tabId) => {
    const { workspace } = get();
    const target = workspace.tabs.find((t) => t.id === tabId);
    if (!target) {
      return;
    }
    const nextLayout: WorkspaceLayout = {
      ...workspace,
      activeModule: target.module,
      activeTabId: tabId,
    };
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
  },

  closeTab: (tabId) => {
    const { workspace } = get();
    const targetTab = workspace.tabs.find((t) => t.id === tabId);
    const idx = workspace.tabs.findIndex((t) => t.id === tabId);
    if (idx === -1) {
      return;
    }
    if (targetTab?.module === "JSON") {
      void closeJsonTab(tabId).catch(() => {});
    }
    const activeSess = get().tabSessions[tabId];
    if (activeSess) {
      if (activeSess.kind === "SSH") {
        void closeSshSession(activeSess.sessionId).catch(() => {});
      } else if (activeSess.kind === "SFTP") {
        void closeSftpSession(activeSess.sessionId).catch(() => {});
      } else if (activeSess.kind === "DATABASE") {
        void closeDbSession(activeSess.sessionId).catch(() => {});
      } else if (activeSess.kind === "REDIS") {
        void closeRedisSession(activeSess.sessionId).catch(() => {});
      } else if (activeSess.kind === "ELASTICSEARCH") {
        void closeEsSession(activeSess.sessionId).catch(() => {});
      } else {
        void closeKafkaSession(activeSess.sessionId).catch(() => {});
      }
      const nextSessions = { ...get().tabSessions };
      delete nextSessions[tabId];
      const nextLinked = { ...get().linkedSftpInit };
      delete nextLinked[tabId];
      set({ tabSessions: nextSessions, linkedSftpInit: nextLinked });
    }
    const remaining = workspace.tabs.filter((t) => t.id !== tabId);
    let nextLayout: WorkspaceLayout;
    if (remaining.length === 0) {
      const fallback: TabState = {
        id: `tab-${workspace.activeModule.toLowerCase()}-${Date.now()}`,
        module: workspace.activeModule,
        title: MODULE_MAP[workspace.activeModule].shortLabel,
      };
      nextLayout = {
        ...workspace,
        activeTabId: fallback.id,
        tabs: [fallback],
      };
    } else {
      const nextActive =
        workspace.activeTabId === tabId
          ? remaining[Math.max(0, idx - 1)]
          : remaining.find((t) => t.id === workspace.activeTabId) ?? remaining[0];
      nextLayout = {
        ...workspace,
        activeModule: nextActive.module,
        activeTabId: nextActive.id,
        tabs: remaining,
      };
    }
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
  },

  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),
  setSettingsOpen: (open) => set({ settingsOpen: open }),
  openConnectionModal: (opts) =>
    set({
      connectionModal: {
        open: true,
        editingId: opts?.editingId,
        defaultKind: opts?.defaultKind,
      },
    }),
  closeConnectionModal: () => set({ connectionModal: { open: false } }),
  requestSafetyConfirm: (req) => set({ safetyConfirm: req }),
  closeSafetyConfirm: () => set({ safetyConfirm: null }),

  notify: (notice) =>
    set({
      toast: { ...notice, id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}` },
    }),

  notifyError: (err, fallbackTitle) => {
    const normalized = normalizeIpcError(err);
    get().notify({
      tone: "error",
      title: fallbackTitle ?? `操作失败（${normalized.code}）`,
      detail: normalized.message,
    });
    return normalized;
  },

  clearToast: () => set({ toast: null }),

  loadSnippetIntoWorkspace: (module, content) => {
    get().setActiveModule(module);
    set({ pendingSnippetLoad: { module, content, nonce: Date.now() } });
  },

  consumePendingSnippet: () => set({ pendingSnippetLoad: null }),

  patchSettings: async (patch) => {
    try {
      const updated = await apiUpdateSettings(patch);
      set({ settings: updated });
      get().notify({ tone: "success", title: "设置已保存" });
    } catch (err) {
      get().notifyError(err, "保存设置失败");
    }
  },

  refreshResources: async () => {
    try {
      const [groups, connections, snippets] = await Promise.all([
        listGroups(),
        listConnections(),
        listSnippets(),
      ]);
      set({ groups, connections, snippets });
    } catch (err) {
      get().notifyError(err, "刷新资源列表失败");
    }
  },

  upsertConnection: async (profile, secrets) => {
    const saved = await apiSaveConnection(profile, secrets);
    await get().refreshResources();
    // 同步更新已打开标签页的名称与环境标签
    const { workspace } = get();
    const nextTabs = workspace.tabs.map((tab) =>
      tab.connectionId === saved.id
        ? {
            ...tab,
            title: tab.module === "SFTP" ? `SFTP · ${saved.name}` : saved.name,
            environmentTag: saved.environmentTag,
          }
        : tab,
    );
    const nextLayout = { ...workspace, tabs: nextTabs };
    set({ workspace: nextLayout });
    schedulePersistWorkspace(nextLayout);
    get().notify({
      tone: "success",
      title: `连接“${saved.name}”已保存`,
      detail: saved.hasSecret ? "敏感凭据已写入 macOS 钥匙串" : undefined,
    });
  },

  removeConnection: async (connectionId) => {
    await apiDeleteConnection(connectionId);
    const { workspace } = get();
    const tabsToClose = workspace.tabs
      .filter((t) => t.connectionId === connectionId)
      .map((t) => t.id);
    for (const tid of tabsToClose) {
      get().closeTab(tid);
    }
    await get().refreshResources();
    get().notify({
      tone: "info",
      title: "连接及关联钥匙串凭据已删除",
    });
  },

  upsertGroup: async (group) => {
    await apiSaveGroup(group);
    await get().refreshResources();
    get().notify({ tone: "success", title: "连接分组已更新" });
  },

  upsertSnippet: async (snippet) => {
    await apiSaveSnippet(snippet);
    await get().refreshResources();
    get().notify({ tone: "success", title: "常用片段已保存" });
  },

  removeSnippet: async (snippetId) => {
    await apiDeleteSnippet(snippetId);
    await get().refreshResources();
    get().notify({ tone: "info", title: "常用片段已删除" });
  },
}));
