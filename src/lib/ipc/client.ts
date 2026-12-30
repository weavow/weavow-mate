/**
 * 唯一允许导入 `@tauri-apps/api` 与 `@tauri-apps/plugin-dialog` 的 IPC 底层封装。
 *
 * 规范来源：`_ai/conventions/rust/frontend.md`。
 */

import { Channel, invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { ErrorCategory, IpcErrorPayload } from "./types";

/** 标准化后的前端 IPC 异常类，携带稳定 `WA_*` 错误码与分类。 */
export class WeavowIpcError extends Error {
  public readonly code: string;
  public readonly category: ErrorCategory;
  public readonly retryable: boolean;
  public readonly details?: Record<string, unknown>;

  constructor(payload: IpcErrorPayload) {
    super(payload.message);
    this.name = "WeavowIpcError";
    this.code = payload.code;
    this.category = payload.category;
    this.retryable = payload.retryable;
    this.details = payload.details;
  }
}

/** 检测当前是否运行在真实 Tauri 桌面容器内。 */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** 将未知异常归一化为 `WeavowIpcError`。 */
export function normalizeIpcError(raw: unknown): WeavowIpcError {
  if (raw instanceof WeavowIpcError) {
    return raw;
  }

  if (typeof raw === "object" && raw !== null) {
    const candidate = raw as Partial<IpcErrorPayload>;
    if (typeof candidate.code === "string" && typeof candidate.message === "string") {
      return new WeavowIpcError({
        code: candidate.code,
        category: candidate.category ?? "INTERNAL_ERROR",
        retryable: Boolean(candidate.retryable),
        message: candidate.message,
        details: candidate.details,
      });
    }
  }

  if (typeof raw === "string") {
    try {
      const parsed = JSON.parse(raw) as Partial<IpcErrorPayload>;
      if (typeof parsed.code === "string" && typeof parsed.message === "string") {
        return new WeavowIpcError({
          code: parsed.code,
          category: parsed.category ?? "INTERNAL_ERROR",
          retryable: Boolean(parsed.retryable),
          message: parsed.message,
          details: parsed.details,
        });
      }
    } catch {
      return new WeavowIpcError({
        code: "WA_INTERNAL_UNEXPECTED",
        category: "INTERNAL_ERROR",
        retryable: false,
        message: raw,
      });
    }
  }

  return new WeavowIpcError({
    code: "WA_INTERNAL_UNEXPECTED",
    category: "INTERNAL_ERROR",
    retryable: false,
    message: raw instanceof Error ? raw.message : "发生未预期的桌面通信异常",
  });
}

/** 执行强类型 Tauri IPC Command 调用并统一转换错误信封。 */
export async function invokeIpc<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw normalizeIpcError(err);
  }
}

/** 调起 macOS 原生文件保存对话框。 */
export async function pickSaveFilePath(
  defaultPath: string,
  filterName: string,
  extensions: string[],
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return save({
    defaultPath,
    filters: [{ name: filterName, extensions }],
  });
}

/** 创建绑定回调函数的 Tauri 2 定向流 `Channel`。 */
export function createIpcChannel<T>(onMessage: (payload: T) => void): Channel<T> {
  const ch = new Channel<T>();
  ch.onmessage = onMessage;
  return ch;
}

/** 调起 macOS 原生文件选择对话框（用于打开本地大 JSON 文件或选择上传文件）。 */
export async function pickOpenFilePath(
  filterName?: string,
  extensions?: string[],
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const picked = await open({
    multiple: false,
    directory: false,
    filters:
      filterName && extensions && extensions.length > 0
        ? [{ name: filterName, extensions }]
        : undefined,
  });
  return typeof picked === "string" ? picked : null;
}
