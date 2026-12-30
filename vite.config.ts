import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

/**
 * 修复 `@xterm/xterm@6.0.0` 在 Rollup 生产打包中 `InputHandler.requestMode` 的死枚举 IIFE 缺陷。
 *
 * 上游预压缩代码包含未被引用的局部枚举 `let r; (P => ...)(r ||= {});`，Rollup 裁剪声明后会在
 * strict ESM 中产出 `(void 0 || (i = {}))`，导致 `vi` / `vim` / `tmux` 发送 DECRQM (`CSI ? Ps $ p`)
 * 时触发 `ReferenceError` 中断终端解析器（表现为光标隐藏不恢复且方向键无响应）。
 */
function patchXterm6DeadEnumPlugin(): Plugin {
  const deadEnumRe =
    /let\s+\w+;\(\w+=>\(\w+\[\w+\.NOT_RECOGNIZED=0\]="NOT_RECOGNIZED",\w+\[\w+\.SET=1\]="SET",\w+\[\w+\.RESET=2\]="RESET",\w+\[\w+\.PERMANENTLY_SET=3\]="PERMANENTLY_SET",\w+\[\w+\.PERMANENTLY_RESET=4\]="PERMANENTLY_RESET"\)\)\(\w+\|\|=\{\}\);/;
  return {
    name: "wa-patch-xterm6-request-mode-dead-enum",
    enforce: "pre",
    transform(code, id) {
      if (!id.includes("@xterm/xterm")) return null;
      if (!deadEnumRe.test(code)) return null;
      return {
        code: code.replace(deadEnumRe, ""),
        map: null,
      };
    },
  };
}

export default defineConfig({
  plugins: [patchXterm6DeadEnumPlugin(), react(), tailwindcss()],
  clearScreen: false,
  resolve: {
    alias: {
      "@": decodeURIComponent(new URL("./src", import.meta.url).pathname),
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**", "**/crates/**"],
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
  },
});
