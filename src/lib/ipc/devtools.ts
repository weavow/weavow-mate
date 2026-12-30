/**
 * 高频开发小工具箱强类型 IPC 客户端（`devtools_*`）。
 */

import { invokeIpc } from "./client";

export type TimestampUnit = "AUTO" | "SECONDS" | "MILLISECONDS" | "MICROSECONDS";
export type CodecKind = "BASE64" | "BASE64_URL" | "URL" | "UNICODE" | "HEX";
export type CodecMode = "ENCODE" | "DECODE";
export type JwtTimeStatus = "VALID" | "EXPIRED" | "NOT_YET_VALID" | "NO_EXPIRY";
export type JwtSignatureStatus =
  | "NOT_CHECKED"
  | "VERIFIED"
  | "INVALID"
  | "UNSUPPORTED_ALGORITHM";
export type HashOrIdMode = "HASH" | "HMAC" | "UUID_V4" | "UUID_V7" | "ULID";
export type HashAlgorithm = "MD5" | "SHA1" | "SHA256" | "SHA384" | "SHA512";
export type TextDiffKind = "EQUAL" | "INSERT" | "DELETE";

export interface TimestampResult {
  unixSeconds: number;
  unixMillis: number;
  unixMicros: number;
  utcIso: string;
  localFormatted: string;
  targetFormatted: string;
  targetTimezone: string;
  relative: string;
}

export interface CodecResult {
  output: string;
  inputBytes: number;
  outputBytes: number;
}

export interface JwtInspectResult {
  headerJson: string;
  payloadJson: string;
  signature: string;
  algorithm?: string;
  issuedAt?: string;
  notBefore?: string;
  expiresAt?: string;
  timeStatus: JwtTimeStatus;
  signatureStatus: JwtSignatureStatus;
  statusMessage: string;
}

export interface RegexCaptureGroup {
  index: number;
  name?: string;
  text?: string;
  start?: number;
  end?: number;
}

export interface RegexMatchItem {
  index: number;
  fullMatch: string;
  start: number;
  end: number;
  groups: RegexCaptureGroup[];
}

export interface RegexTestResult {
  matched: boolean;
  totalMatches: number;
  truncated: boolean;
  matches: RegexMatchItem[];
  replacedPreview?: string;
}

export interface HashOrIdResult {
  items: string[];
  hexUpper?: string;
  base64?: string;
}

export interface TextDiffLine {
  kind: TextDiffKind;
  oldLine?: number;
  newLine?: number;
  text: string;
}

export interface TextDiffResult {
  addedLines: number;
  removedLines: number;
  unchangedLines: number;
  lines: TextDiffLine[];
}

export async function convertTimestamp(params: {
  input: string;
  timezone?: string;
  unit?: TimestampUnit;
}): Promise<TimestampResult> {
  return invokeIpc<TimestampResult>("devtools_timestamp_convert", params);
}

export async function transformCodec(params: {
  kind: CodecKind;
  mode: CodecMode;
  input: string;
}): Promise<CodecResult> {
  return invokeIpc<CodecResult>("devtools_codec_transform", params);
}

export async function inspectJwt(params: {
  token: string;
  verifySecret?: string;
}): Promise<JwtInspectResult> {
  return invokeIpc<JwtInspectResult>("devtools_jwt_inspect", params);
}

export async function testRegex(params: {
  pattern: string;
  flags?: string;
  text: string;
  replacement?: string;
}): Promise<RegexTestResult> {
  return invokeIpc<RegexTestResult>("devtools_regex_test", params);
}

export async function generateHashOrId(params: {
  mode: HashOrIdMode;
  algorithm?: HashAlgorithm;
  input?: string;
  key?: string;
  count?: number;
}): Promise<HashOrIdResult> {
  return invokeIpc<HashOrIdResult>("devtools_hash_and_id", params);
}

export async function diffText(params: {
  left: string;
  right: string;
  ignoreWhitespace?: boolean;
  ignoreCase?: boolean;
}): Promise<TextDiffResult> {
  return invokeIpc<TextDiffResult>("devtools_text_diff", params);
}
