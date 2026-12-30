/**
 * Elasticsearch 可视化与 REST / DSL 控制台强类型 IPC 封装（`es_*`）。
 */

import { invokeIpc, isTauriRuntime } from "./client";
import type { QueryHistoryItem } from "./db";
import type { EnvironmentTag } from "./types";

export interface EsSessionInfo {
  sessionId: string;
  connectionId: string;
  connectionName: string;
  host: string;
  port: number;
  scheme: string;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
  viaSshTunnel: boolean;
  clusterName: string;
  serverVersion: string;
  luceneVersion: string;
  distribution: string;
}

export interface EsNodeInfo {
  name: string;
  ip: string;
  nodeRole: string;
  isMaster: boolean;
  heapPercent: string;
  ramPercent: string;
  cpu: string;
  load1m: string;
}

export interface EsClusterOverview {
  clusterName: string;
  status: string;
  numberOfNodes: number;
  numberOfDataNodes: number;
  activePrimaryShards: number;
  activeShards: number;
  relocatingShards: number;
  initializingShards: number;
  unassignedShards: number;
  indicesCount: number;
  docsCount: number;
  storeSizeBytes: number;
  nodes: EsNodeInfo[];
}

export interface EsIndexSummary {
  index: string;
  health: string;
  status: string;
  uuid: string;
  pri: number;
  rep: number;
  docsCount: number;
  docsDeleted: number;
  storeSizeBytes: number;
  aliases: string[];
  isSystem: boolean;
}

export interface EsFieldMeta {
  path: string;
  fieldType: string;
}

export interface EsIndexDetail {
  index: string;
  mappingJson: string;
  settingsJson: string;
  aliasesJson: string;
  fields: EsFieldMeta[];
}

export type EsIndexAction = "OPEN" | "CLOSE" | "REFRESH" | "FLUSH" | "DELETE";

export interface EsRestResponse {
  status: number;
  ok: boolean;
  method: string;
  path: string;
  contentType: string;
  body: string;
  isJson: boolean;
  durationMs: number;
  sizeBytes: number;
}

export async function openEsSession(
  connectionId: string,
  oneTimeSecret?: string,
): Promise<EsSessionInfo> {
  return invokeIpc<EsSessionInfo>("es_session_open", {
    connectionId,
    oneTimeSecret: oneTimeSecret || undefined,
  });
}

export async function closeEsSession(sessionId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("es_session_close", { sessionId });
}

export async function getEsClusterOverview(sessionId: string): Promise<EsClusterOverview> {
  return invokeIpc<EsClusterOverview>("es_cluster_overview", { sessionId });
}

export async function listEsIndices(sessionId: string): Promise<EsIndexSummary[]> {
  return invokeIpc<EsIndexSummary[]>("es_indices_list", { sessionId });
}

export async function getEsIndexDetail(
  sessionId: string,
  index: string,
): Promise<EsIndexDetail> {
  return invokeIpc<EsIndexDetail>("es_index_detail", { sessionId, index });
}

export async function runEsIndexAction(params: {
  sessionId: string;
  index: string;
  action: EsIndexAction;
  confirmToken?: string;
}): Promise<EsRestResponse> {
  return invokeIpc<EsRestResponse>("es_index_action", {
    sessionId: params.sessionId,
    index: params.index,
    action: params.action,
    confirmToken: params.confirmToken,
  });
}

export async function executeEsRest(params: {
  sessionId: string;
  method: string;
  path: string;
  body?: string;
  confirmToken?: string;
  recordHistory?: boolean;
}): Promise<EsRestResponse> {
  return invokeIpc<EsRestResponse>("es_rest_execute", {
    sessionId: params.sessionId,
    method: params.method,
    path: params.path,
    body: params.body || undefined,
    confirmToken: params.confirmToken,
    recordHistory: params.recordHistory ?? true,
  });
}

export async function listEsHistory(params?: {
  connectionId?: string;
  keyword?: string;
  limit?: number;
}): Promise<QueryHistoryItem[]> {
  if (!isTauriRuntime()) return [];
  return invokeIpc<QueryHistoryItem[]>("es_history_list", {
    connectionId: params?.connectionId,
    keyword: params?.keyword,
    limit: params?.limit ?? 80,
  });
}
