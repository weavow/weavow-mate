import { Component, type ErrorInfo, type ReactNode } from "react";
import { logFrontendError } from "@/lib/ipc/api";

interface Props {
  children: ReactNode;
}

interface State {
  hasError: boolean;
  message: string;
}

/** 全局前端 ErrorBoundary，自动将脱敏异常摘要上报至 Rust 滚动日志。 */
export class ErrorBoundary extends Component<Props, State> {
  public state: State = { hasError: false, message: "" };

  public static getDerivedStateFromError(error: Error): State {
    return { hasError: true, message: error.message || "界面渲染异常" };
  }

  public componentDidCatch(error: Error, info: ErrorInfo): void {
    void logFrontendError({
      level: "error",
      module: "shell",
      message: error.message,
      stack: info.componentStack ?? error.stack,
    });
  }

  public render() {
    if (this.state.hasError) {
      return (
        <div className="flex h-screen flex-col items-center justify-center gap-3 p-6 text-center">
          <div className="text-base font-semibold">工作台界面遇到未预期错误</div>
          <p className="max-w-md text-xs opacity-75">{this.state.message}</p>
          <button
            type="button"
            onClick={() => this.setState({ hasError: false, message: "" })}
            className="rounded-lg bg-blue-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-blue-500"
          >
            重新加载界面
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
