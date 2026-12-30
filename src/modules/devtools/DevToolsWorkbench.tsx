import { useState } from "react";
import { Binary, Clock, GitCompare, Hash, KeyRound, Regex } from "lucide-react";
import { HashIdPane, TextDiffPane } from "./HashIdAndDiffPanes";
import { JwtPane, RegexPane } from "./JwtAndRegexPanes";
import { CodecPane, TimestampPane } from "./TimestampAndCodecPanes";

type DevToolTab = "TIMESTAMP" | "CODEC" | "JWT" | "REGEX" | "HASH_ID" | "TEXT_DIFF";

const TOOLS: { id: DevToolTab; label: string; icon: React.ReactNode }[] = [
  { id: "TIMESTAMP", label: "时间戳转换", icon: <Clock className="h-3.5 w-3.5" /> },
  { id: "CODEC", label: "编解码", icon: <Binary className="h-3.5 w-3.5" /> },
  { id: "JWT", label: "JWT 解析验签", icon: <KeyRound className="h-3.5 w-3.5" /> },
  { id: "REGEX", label: "正则测试", icon: <Regex className="h-3.5 w-3.5" /> },
  { id: "HASH_ID", label: "Hash / UUID", icon: <Hash className="h-3.5 w-3.5" /> },
  { id: "TEXT_DIFF", label: "文本 Diff", icon: <GitCompare className="h-3.5 w-3.5" /> },
];

/**
 * 高频开发小工具箱主工作台（M1a，100% 本地离线 Rust 计算）。
 */
export function DevToolsWorkbench() {
  const [activeTool, setActiveTool] = useState<DevToolTab>("TIMESTAMP");

  return (
    <main
      className="flex min-w-0 flex-1 flex-col overflow-hidden"
      style={{ backgroundColor: "var(--wa-bg)" }}
    >
      {/* 顶部 6 大子工具切换栏 */}
      <div
        className="flex shrink-0 items-center justify-between gap-2 border-b px-4 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-1">
          {TOOLS.map((tool) => (
            <button
              key={tool.id}
              type="button"
              onClick={() => setActiveTool(tool.id)}
              className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 font-medium transition ${
                activeTool === tool.id
                  ? "bg-blue-600 text-white"
                  : "opacity-75 hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
              }`}
            >
              {tool.icon}
              {tool.label}
            </button>
          ))}
        </div>
        <span className="hidden text-[11px] opacity-60 lg:inline">
          100% 本地离线 Rust 计算 · 数据零上传
        </span>
      </div>

      {/* 子工具视图区 */}
      <div className="min-h-0 flex-1 overflow-auto p-5">
        <div className="mx-auto flex h-full max-w-5xl flex-col">
          {activeTool === "TIMESTAMP" && <TimestampPane />}
          {activeTool === "CODEC" && <CodecPane />}
          {activeTool === "JWT" && <JwtPane />}
          {activeTool === "REGEX" && <RegexPane />}
          {activeTool === "HASH_ID" && <HashIdPane />}
          {activeTool === "TEXT_DIFF" && <TextDiffPane />}
        </div>
      </div>
    </main>
  );
}
