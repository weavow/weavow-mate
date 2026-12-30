import { describe, expect, it } from "vitest";
import { normalizeIpcError, WeavowIpcError } from "@/lib/ipc/client";

describe("IPC 错误信封归一化", () => {
  it("应正确识别标准 IpcError 对象", () => {
    const err = normalizeIpcError({
      code: "WA_DB_SAFETY_BLOCKED",
      category: "SAFETY_BLOCKED",
      retryable: false,
      message: "生产环境高危删除已拦截",
      details: { statementType: "DELETE" },
    });

    expect(err).toBeInstanceOf(WeavowIpcError);
    expect(err.code).toBe("WA_DB_SAFETY_BLOCKED");
    expect(err.category).toBe("SAFETY_BLOCKED");
    expect(err.retryable).toBe(false);
    expect(err.message).toBe("生产环境高危删除已拦截");
  });

  it("应将未知字符串错误降级为 WA_INTERNAL_UNEXPECTED", () => {
    const err = normalizeIpcError("unexpected runtime error");
    expect(err.code).toBe("WA_INTERNAL_UNEXPECTED");
    expect(err.category).toBe("INTERNAL_ERROR");
    expect(err.message).toBe("unexpected runtime error");
  });
});
