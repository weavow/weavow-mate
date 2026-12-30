/**
 * M0 全量强类型 IPC 业务方法（`app_*` / `workspace_*` / `connection_*` / `secret_*`）。
 *
 * 在纯浏览器预览模式（非 Tauri 容器）下提供最小只读兜底数据，便于开发调试与单测隔离。
 */

import { invokeIpc, isTauriRuntime } from "./client";
import type {
  AppSettings,
  AppSettingsPatch,
  BootstrapSnapshot,
  ConnectionGroup,
  ConnectionKind,
  ConnectionProfile,
  ConnectionSummary,
  ConnectionTestResult,
  ExportFileResult,
  GroupKind,
  ModuleId,
  SaveConnectionInput,
  SaveGroupInput,
  SaveSnippetInput,
  SavedSnippet,
  WorkspaceLayout,
} from "./types";

const FALLBACK_SETTINGS: AppSettings = {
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

export async function bootstrapApp(): Promise<BootstrapSnapshot> {
  if (!isTauriRuntime()) {
    return {
      appVersion: "0.1.0-preview",
      platform: "browser-preview",
      dataDir: "~/Library/Application Support/com.weavow.mate",
      logDir: "~/Library/Logs/com.weavow.mate",
      settings: FALLBACK_SETTINGS,
      workspace: {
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
      },
      groups: [],
      connections: [],
      snippets: [],
    };
  }
  return invokeIpc<BootstrapSnapshot>("app_bootstrap");
}

export async function getSettings(): Promise<AppSettings> {
  return invokeIpc<AppSettings>("app_settings_get");
}

export async function updateSettings(patch: AppSettingsPatch): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    return { ...FALLBACK_SETTINGS, ...patch };
  }
  return invokeIpc<AppSettings>("app_settings_update", { patch });
}

export async function exportDiagnostics(targetPath: string): Promise<ExportFileResult> {
  return invokeIpc<ExportFileResult>("app_diagnostics_export", { targetPath });
}

export async function logFrontendError(payload: {
  level: "warn" | "error";
  module: string;
  message: string;
  stack?: string;
}): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invokeIpc<void>("app_log_frontend_error", payload);
}

export async function saveWorkspaceLayout(layout: WorkspaceLayout): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invokeIpc<void>("workspace_layout_save", { layout });
}

export async function listSnippets(
  module?: ModuleId,
  query?: string,
): Promise<SavedSnippet[]> {
  return invokeIpc<SavedSnippet[]>("workspace_snippet_list", { module, query });
}

export async function saveSnippet(snippet: SaveSnippetInput): Promise<SavedSnippet> {
  return invokeIpc<SavedSnippet>("workspace_snippet_save", { snippet });
}

export async function deleteSnippet(snippetId: string): Promise<void> {
  await invokeIpc<void>("workspace_snippet_delete", { snippetId });
}

export async function listGroups(kind?: GroupKind): Promise<ConnectionGroup[]> {
  return invokeIpc<ConnectionGroup[]>("connection_group_list", { kind });
}

export async function saveGroup(group: SaveGroupInput): Promise<ConnectionGroup> {
  return invokeIpc<ConnectionGroup>("connection_group_save", { group });
}

export async function deleteGroup(groupId: string): Promise<void> {
  await invokeIpc<void>("connection_group_delete", { groupId });
}

export async function listConnections(filters?: {
  kind?: ConnectionKind;
  groupId?: string;
  keyword?: string;
}): Promise<ConnectionSummary[]> {
  return invokeIpc<ConnectionSummary[]>("connection_list", filters ?? {});
}

export async function getConnection(connectionId: string): Promise<ConnectionProfile> {
  return invokeIpc<ConnectionProfile>("connection_get", { connectionId });
}

export async function saveConnection(
  profile: SaveConnectionInput,
  secrets?: Record<string, string>,
): Promise<ConnectionProfile> {
  return invokeIpc<ConnectionProfile>("connection_save", { profile, secrets });
}

export async function deleteConnection(connectionId: string): Promise<void> {
  await invokeIpc<void>("connection_delete", { connectionId });
}

export async function testConnection(
  profile: SaveConnectionInput,
  secrets?: Record<string, string>,
): Promise<ConnectionTestResult> {
  return invokeIpc<ConnectionTestResult>("connection_test", { profile, secrets });
}

export async function exportSanitizedConnections(
  targetPath: string,
  connectionIds?: string[],
): Promise<ExportFileResult> {
  return invokeIpc<ExportFileResult>("connection_export_sanitized", {
    targetPath,
    connectionIds,
  });
}

export async function deleteSecretRef(secretRef: string): Promise<void> {
  await invokeIpc<void>("secret_delete", { secretRef });
}
