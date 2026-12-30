/**
 * JSON 工具模块强类型 IPC 客户端（`json_*`）。
 */

import { invokeIpc, isTauriRuntime } from "./client";

export type JsonNodeKind = "OBJECT" | "ARRAY" | "STRING" | "NUMBER" | "BOOL" | "NULL";
export type JsonFormatMode = "PRETTY" | "MINIFY" | "ESCAPE" | "UNESCAPE";
export type JsonQueryMode = "TEXT" | "JSONPATH";
export type JsonMatchKind = "KEY" | "VALUE" | "PATH";
export type JsonDiffKind = "ADDED" | "REMOVED" | "CHANGED" | "TYPE_CHANGED";

export interface JsonDocumentMeta {
  documentId: string;
  tabId: string;
  byteLen: number;
  nodeCount: number;
  maxDepth: number;
  rootKind: JsonNodeKind;
  isLargeMode: boolean;
  sourcePath?: string;
}

export interface JsonTextChunk {
  content: string;
  totalLines: number;
  totalBytes: number;
  lineOffset: number;
  returnedLines: number;
  truncated: boolean;
}

export interface JsonTreeRow {
  path: string;
  key: string;
  kind: JsonNodeKind;
  depth: number;
  childCount: number;
  expandable: boolean;
  expanded: boolean;
  preview: string;
}

export interface JsonTreeSlice {
  totalVisible: number;
  offset: number;
  items: JsonTreeRow[];
}

export interface JsonQueryMatch {
  path: string;
  key: string;
  kind: JsonNodeKind;
  matchKind: JsonMatchKind;
  preview: string;
  ancestorPaths: string[];
}

export interface JsonQueryResult {
  totalMatches: number;
  truncated: boolean;
  matches: JsonQueryMatch[];
}

export interface JsonDiffItem {
  path: string;
  kind: JsonDiffKind;
  leftPreview?: string;
  rightPreview?: string;
}

export interface JsonDiffSummary {
  added: number;
  removed: number;
  changed: number;
  typeChanged: number;
  unchanged: number;
  items: JsonDiffItem[];
  truncated: boolean;
}

export async function openJsonText(content: string, tabId: string): Promise<JsonDocumentMeta> {
  return invokeIpc<JsonDocumentMeta>("json_document_open_text", { content, tabId });
}

export async function openJsonFile(filePath: string, tabId: string): Promise<JsonDocumentMeta> {
  return invokeIpc<JsonDocumentMeta>("json_document_open_file", { filePath, tabId });
}

export async function closeJsonDocument(documentId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("json_document_close", { documentId });
}

export async function closeJsonTab(tabId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("json_tab_close", { tabId });
}

export async function formatJsonDocument(params: {
  documentId: string;
  mode: JsonFormatMode;
  indent?: number;
  sortKeys?: boolean;
  lineOffset?: number;
  lineLimit?: number;
}): Promise<JsonTextChunk> {
  return invokeIpc<JsonTextChunk>("json_format", params);
}

export async function transformRawJson(params: {
  rawText: string;
  mode: JsonFormatMode;
  indent?: number;
  sortKeys?: boolean;
}): Promise<string> {
  return invokeIpc<string>("json_transform_raw", params);
}

export async function fetchJsonTreeSlice(params: {
  documentId: string;
  expandedPaths: string[];
  offset: number;
  limit: number;
}): Promise<JsonTreeSlice> {
  return invokeIpc<JsonTreeSlice>("json_tree_slice", params);
}

export async function fetchJsonExpandablePaths(
  documentId: string,
  maxCount = 2000,
): Promise<string[]> {
  return invokeIpc<string[]>("json_expandable_paths", { documentId, maxCount });
}

export async function queryJsonDocument(params: {
  documentId: string;
  mode: JsonQueryMode;
  expression: string;
  limit?: number;
}): Promise<JsonQueryResult> {
  return invokeIpc<JsonQueryResult>("json_query", params);
}

export async function diffJsonDocuments(params: {
  leftDocumentId?: string;
  leftText?: string;
  rightDocumentId?: string;
  rightText?: string;
  ignoreKeyOrder?: boolean;
}): Promise<JsonDiffSummary> {
  return invokeIpc<JsonDiffSummary>("json_diff", params);
}
