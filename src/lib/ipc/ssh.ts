/**
 * SSH 交互终端、端口转发与联动 SFTP 强类型 IPC 客户端（`ssh_*` / `sftp_*`）。
 */

import { createIpcChannel, invokeIpc, isTauriRuntime } from "./client";
import type { EnvironmentTag } from "./types";

export type SessionState =
  | "IDLE"
  | "CONNECTING"
  | "VERIFYING_HOST_KEY"
  | "CONNECTED"
  | "RECONNECTING"
  | "DISCONNECTED"
  | "ERROR";

export type SshStreamEventKind = "DATA" | "STATE";
export type TransferDirection = "UPLOAD" | "DOWNLOAD";
export type TransferControlAction = "PAUSE" | "RESUME" | "CANCEL";
export type TransferState =
  | "QUEUED"
  | "RUNNING"
  | "PAUSED"
  | "COMPLETED"
  | "FAILED"
  | "CANCELED";

export interface SshSessionInfo {
  sessionId: string;
  connectionId: string;
  connectionName: string;
  host: string;
  port: number;
  username: string;
  environmentTag: EnvironmentTag;
  state: SessionState;
}

export interface SshOutputChunk {
  sessionId: string;
  kind: SshStreamEventKind;
  dataBase64?: string;
  state?: SessionState;
  message?: string;
}

export interface KnownHostRecord {
  id: string;
  host: string;
  port: number;
  algorithm: string;
  fingerprintSha256: string;
  firstSeenAtMs: number;
  lastVerifiedAtMs: number;
}

export interface PortForwardRule {
  localPort: number;
  remoteHost: string;
  remotePort: number;
  label?: string;
}

export interface PortForwardInfo {
  forwardId: string;
  sessionId: string;
  localAddr: string;
  localPort: number;
  remoteHost: string;
  remotePort: number;
  label?: string;
}

export interface SftpSessionInfo {
  sftpSessionId: string;
  connectionId: string;
  connectionName: string;
  linkedSshSessionId?: string;
  environmentTag: EnvironmentTag;
  homeDir: string;
}

export interface SftpEntry {
  name: string;
  path: string;
  isDir: boolean;
  isSymlink: boolean;
  size: number;
  permissions: number;
  permissionsOctal: string;
  modifiedMs?: number;
  symlinkTarget?: string;
}

export interface SftpDirListing {
  currentPath: string;
  entries: SftpEntry[];
}

export type SftpFsMutation =
  | { op: "MKDIR"; path: string }
  | { op: "RENAME"; oldPath: string; newPath: string }
  | { op: "DELETE"; path: string; isDir: boolean }
  | { op: "CHMOD"; path: string; mode: number };

export interface SftpTextFile {
  path: string;
  content: string;
  sizeBytes: number;
  encoding: string;
}

export interface TransferProgress {
  taskId: string;
  direction: TransferDirection;
  localPath: string;
  remotePath: string;
  state: TransferState;
  bytesTransferred: number;
  totalBytes: number;
  speedBytesPerSec: number;
  errorMessage?: string;
}

/** 将 UTF-8 字符串安全编码为 Base64（兼容中文与控制字符）。 */
export function utf8ToBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i] ?? 0);
  }
  return btoa(binary);
}

/** 将 Base64 字节解码为 Uint8Array（直接喂给 `xterm.write(bytes)`）。 */
export function base64ToBytes(b64: string): Uint8Array {
  const binary = atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

export async function openSshSession(params: {
  connectionId: string;
  cols: number;
  rows: number;
  oneTimeSecret?: string;
  onOutput: (chunk: SshOutputChunk) => void;
}): Promise<SshSessionInfo> {
  const onOutputChannel = createIpcChannel<SshOutputChunk>(params.onOutput);
  return invokeIpc<SshSessionInfo>("ssh_session_open", {
    connectionId: params.connectionId,
    cols: params.cols,
    rows: params.rows,
    oneTimeSecret: params.oneTimeSecret,
    onOutput: onOutputChannel,
  });
}

export async function writeSshSession(sessionId: string, text: string): Promise<void> {
  await invokeIpc<void>("ssh_session_write", {
    sessionId,
    dataBase64: utf8ToBase64(text),
  });
}

export async function resizeSshSession(
  sessionId: string,
  cols: number,
  rows: number,
): Promise<void> {
  await invokeIpc<void>("ssh_session_resize", { sessionId, cols, rows });
}

export async function closeSshSession(sessionId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("ssh_session_close", { sessionId });
}

export async function trustSshHostKey(params: {
  host: string;
  port: number;
  algorithm: string;
  fingerprintSha256: string;
  persist: boolean;
}): Promise<void> {
  await invokeIpc<void>("ssh_host_key_trust", params);
}

export async function listKnownHosts(): Promise<KnownHostRecord[]> {
  return invokeIpc<KnownHostRecord[]>("ssh_known_hosts_list");
}

export async function deleteKnownHost(id: string): Promise<void> {
  await invokeIpc<void>("ssh_known_hosts_delete", { id });
}

export async function startPortForward(
  sessionId: string,
  rule: PortForwardRule,
): Promise<PortForwardInfo> {
  return invokeIpc<PortForwardInfo>("ssh_forward_start", { sessionId, rule });
}

export async function stopPortForward(forwardId: string): Promise<void> {
  await invokeIpc<void>("ssh_forward_stop", { forwardId });
}

export async function listPortForwards(sessionId: string): Promise<PortForwardInfo[]> {
  return invokeIpc<PortForwardInfo[]>("ssh_forward_list", { sessionId });
}

export async function openSftpStandalone(
  connectionId: string,
  oneTimeSecret?: string,
): Promise<SftpSessionInfo> {
  return invokeIpc<SftpSessionInfo>("sftp_open", { connectionId, oneTimeSecret });
}

export async function openSftpFromSsh(sshSessionId: string): Promise<SftpSessionInfo> {
  return invokeIpc<SftpSessionInfo>("sftp_open_from_ssh", { sshSessionId });
}

export async function closeSftpSession(sftpSessionId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invokeIpc<void>("sftp_close", { sftpSessionId });
}

export async function listSftpDir(
  sftpSessionId: string,
  remotePath: string,
): Promise<SftpDirListing> {
  return invokeIpc<SftpDirListing>("sftp_list_dir", { sftpSessionId, remotePath });
}

export async function mutateSftpFs(
  sftpSessionId: string,
  mutation: SftpFsMutation,
): Promise<void> {
  await invokeIpc<void>("sftp_fs_mutate", { sftpSessionId, mutation });
}

export async function readSftpTextFile(
  sftpSessionId: string,
  remotePath: string,
): Promise<SftpTextFile> {
  return invokeIpc<SftpTextFile>("sftp_file_read_text", { sftpSessionId, remotePath });
}

export async function writeSftpTextFile(
  sftpSessionId: string,
  remotePath: string,
  content: string,
): Promise<void> {
  await invokeIpc<void>("sftp_file_write_text", { sftpSessionId, remotePath, content });
}

export async function startSftpTransfer(params: {
  sftpSessionId: string;
  direction: TransferDirection;
  localPath: string;
  remotePath: string;
  onProgress: (progress: TransferProgress) => void;
}): Promise<string> {
  const onProgressChannel = createIpcChannel<TransferProgress>(params.onProgress);
  return invokeIpc<string>("sftp_transfer_start", {
    sftpSessionId: params.sftpSessionId,
    direction: params.direction,
    localPath: params.localPath,
    remotePath: params.remotePath,
    onProgress: onProgressChannel,
  });
}

export async function controlSftpTransfer(
  taskId: string,
  action: TransferControlAction,
): Promise<void> {
  await invokeIpc<void>("sftp_transfer_control", { taskId, action });
}
