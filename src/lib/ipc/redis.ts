/**
 * Redis 可视化客户端与内置 CLI 强类型 IPC 封装（`redis_*`）。
 */

import { invokeIpc, isTauriRuntime } from "./client";
import type { EnvironmentTag } from "./types";

export type RedisKeyType = "STRING" | "HASH" | "LIST" | "SET" | "ZSET" | "STREAM" | "UNKNOWN";

export interface RedisSessionInfo {
  sessionId: string;
  connectionId: string;
  connectionName: string;
  host: string;
  port: number;
  dbIndex: number;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
  viaSshTunnel: boolean;
  serverVersion: string;
  dbSize: number;
  keyDelimiter: string;
}

export interface RedisKeySummary {
  key: string;
  keyType: RedisKeyType;
  ttlSeconds: number;
}

export interface RedisNamespaceNode {
  name: string;
  fullPath: string;
  isLeaf: boolean;
  keyCount: number;
  keyType?: RedisKeyType;
  ttlSeconds?: number;
  children: RedisNamespaceNode[];
}

export interface RedisScanPage {
  cursor: string;
  finished: boolean;
  scannedCount: number;
  keys: RedisKeySummary[];
  tree: RedisNamespaceNode[];
}

export interface RedisHashEntry {
  field: string;
  value: string;
}

export interface RedisZSetEntry {
  member: string;
  score: number;
}

export interface RedisStreamEntry {
  id: string;
  fields: RedisHashEntry[];
}

export interface RedisKeyValue {
  key: string;
  keyType: RedisKeyType;
  ttlSeconds: number;
  encoding?: string;
  totalLen: number;
  cursor: string;
  finished: boolean;
  stringValue?: string;
  hashEntries?: RedisHashEntry[];
  listItems?: string[];
  setMembers?: string[];
  zsetMembers?: RedisZSetEntry[];
  streamEntries?: RedisStreamEntry[];
}

export type RedisKeyMutation =
  | { op: "SET_STRING"; value: string; ttlSeconds?: number }
  | { op: "HSET"; field: string; value: string }
  | { op: "HDEL"; field: string }
  | { op: "LPUSH"; value: string }
  | { op: "RPUSH"; value: string }
  | { op: "LSET"; index: number; value: string }
  | { op: "LREM"; count: number; value: string }
  | { op: "SADD"; member: string }
  | { op: "SREM"; member: string }
  | { op: "ZADD"; member: string; score: number }
  | { op: "ZREM"; member: string }
  | { op: "EXPIRE"; ttlSeconds: number }
  | { op: "PERSIST" }
  | { op: "RENAME"; newKey: string }
  | { op: "DEL" };

export interface RedisCommandResult {
  commandLine: string;
  output: string;
  valueType: string;
  executionMs: number;
  isError: boolean;
}

export async function openRedisSession(
  connectionId: string,
  dbIndex?: number,
  oneTimeSecret?: string,
): Promise<RedisSessionInfo> {
  return invokeIpc<RedisSessionInfo>("redis_session_open", {
    connectionId,
    dbIndex,
    oneTimeSecret: oneTimeSecret || undefined,
  });
}

export async function closeRedisSession(sessionId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("redis_session_close", { sessionId });
}

export async function selectRedisDb(
  sessionId: string,
  dbIndex: number,
): Promise<RedisSessionInfo> {
  return invokeIpc<RedisSessionInfo>("redis_select_db", { sessionId, dbIndex });
}

export async function scanRedisKeys(params: {
  sessionId: string;
  pattern?: string;
  cursor?: string;
  count?: number;
  delimiter?: string;
}): Promise<RedisScanPage> {
  return invokeIpc<RedisScanPage>("redis_scan_keys", {
    sessionId: params.sessionId,
    pattern: params.pattern || "*",
    cursor: params.cursor || "0",
    count: params.count ?? 200,
    delimiter: params.delimiter,
  });
}

export async function getRedisKeyValue(params: {
  sessionId: string;
  key: string;
  cursor?: string;
  count?: number;
}): Promise<RedisKeyValue> {
  return invokeIpc<RedisKeyValue>("redis_key_get", {
    sessionId: params.sessionId,
    key: params.key,
    cursor: params.cursor,
    count: params.count ?? 100,
  });
}

export async function mutateRedisKey(params: {
  sessionId: string;
  key: string;
  mutation: RedisKeyMutation;
  confirmToken?: string;
}): Promise<void> {
  await invokeIpc<void>("redis_key_mutate", {
    sessionId: params.sessionId,
    key: params.key,
    mutation: params.mutation,
    confirmToken: params.confirmToken,
  });
}

export async function executeRedisCommand(params: {
  sessionId: string;
  commandLine: string;
  confirmToken?: string;
}): Promise<RedisCommandResult> {
  return invokeIpc<RedisCommandResult>("redis_command_execute", {
    sessionId: params.sessionId,
    commandLine: params.commandLine,
    confirmToken: params.confirmToken,
  });
}
