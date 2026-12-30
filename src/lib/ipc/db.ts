/**
 * 数据库客户端（MySQL / PostgreSQL）强类型 IPC 封装（`db_*`）。
 */

import { invokeIpc, isTauriRuntime } from "./client";
import type { EnvironmentTag, ModuleId } from "./types";

export type DbEngineKind = "MYSQL" | "POSTGRESQL";

export interface DbSessionInfo {
  sessionId: string;
  connectionId: string;
  connectionName: string;
  kind: DbEngineKind;
  host: string;
  port: number;
  currentDatabase?: string;
  defaultSchema?: string;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
  viaSshTunnel: boolean;
  serverVersion: string;
}

export type DbMetadataScope =
  | "DATABASES"
  | "SCHEMAS"
  | "TABLES"
  | "COLUMNS"
  | "INDEXES"
  | "TABLE_DDL";

export interface DbMetadataTarget {
  database?: string;
  schema?: string;
  table?: string;
}

export interface DbMetadataNode {
  kind: string;
  name: string;
  database?: string;
  schema?: string;
  dataType?: string;
  nullable?: boolean;
  isPrimaryKey?: boolean;
  defaultValue?: string;
  extra?: string;
  comment?: string;
  ddl?: string;
}

export interface DbColumnMeta {
  name: string;
  typeName: string;
}

export interface DbQueryResult {
  queryId: string;
  columns: DbColumnMeta[];
  rows: (string | null)[][];
  rowCount: number;
  affectedRows: number;
  truncated: boolean;
  executionMs: number;
  statementType: string;
  database?: string;
  message?: string;
}

export type DbExportFormat = "CSV" | "JSON" | "SQL_INSERT";

export interface DbExportResult {
  rowsExported: number;
  filePath: string;
  sizeBytes: number;
}

export interface QueryHistoryItem {
  id: string;
  connectionId?: string;
  module: ModuleId;
  databaseName?: string;
  statement: string;
  status: string;
  durationMs: number;
  rowCount: number;
  executedAtMs: number;
}

export async function openDbSession(
  connectionId: string,
  oneTimeSecret?: string,
): Promise<DbSessionInfo> {
  return invokeIpc<DbSessionInfo>("db_session_open", {
    connectionId,
    oneTimeSecret: oneTimeSecret || undefined,
  });
}

export async function closeDbSession(sessionId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("db_session_close", { sessionId });
}

export async function listDbMetadata(
  sessionId: string,
  scope: DbMetadataScope,
  target?: DbMetadataTarget,
): Promise<DbMetadataNode[]> {
  return invokeIpc<DbMetadataNode[]>("db_metadata_list", {
    sessionId,
    scope,
    target,
  });
}

export async function executeDbQuery(params: {
  sessionId: string;
  database?: string;
  sql: string;
  limit?: number;
  timeoutMs?: number;
  confirmToken?: string;
}): Promise<DbQueryResult> {
  return invokeIpc<DbQueryResult>("db_query_execute", {
    sessionId: params.sessionId,
    database: params.database || undefined,
    sql: params.sql,
    limit: params.limit,
    timeoutMs: params.timeoutMs,
    confirmToken: params.confirmToken,
  });
}

export async function cancelDbQuery(sessionId: string, queryId: string): Promise<void> {
  await invokeIpc<void>("db_query_cancel", { sessionId, queryId });
}

export async function exportDbResult(params: {
  sessionId: string;
  queryId: string;
  format: DbExportFormat;
  targetPath: string;
  tableHint?: string;
}): Promise<DbExportResult> {
  return invokeIpc<DbExportResult>("db_result_export", {
    sessionId: params.sessionId,
    queryId: params.queryId,
    format: params.format,
    targetPath: params.targetPath,
    tableHint: params.tableHint,
  });
}

export async function listDbHistory(params?: {
  connectionId?: string;
  keyword?: string;
  limit?: number;
}): Promise<QueryHistoryItem[]> {
  if (!isTauriRuntime()) return [];
  return invokeIpc<QueryHistoryItem[]>("db_history_list", {
    connectionId: params?.connectionId,
    keyword: params?.keyword,
    limit: params?.limit ?? 100,
  });
}
