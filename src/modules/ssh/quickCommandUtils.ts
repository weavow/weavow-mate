import type { SaveSnippetInput, SavedSnippet } from "@/lib/ipc/types";

/** 内部保留标签：标记该快捷命令仅填入终端、不自动追加回车。 */
export const QUICK_CMD_TAG_INPUT_ONLY = "__wa:input_only";
/** 内部保留标签：标记该快捷命令置顶显示在终端底部快捷条。 */
export const QUICK_CMD_TAG_PINNED = "__wa:pinned";

const INTERNAL_TAGS = new Set([QUICK_CMD_TAG_INPUT_ONLY, QUICK_CMD_TAG_PINNED]);

export interface SshQuickCommand {
  id: string;
  title: string;
  command: string;
  userTags: string[];
  inputOnly: boolean;
  pinned: boolean;
  updatedAtMs: number;
}

export interface SshQuickCommandDraft {
  id?: string;
  title: string;
  command: string;
  userTags: string[];
  inputOnly: boolean;
  pinned: boolean;
}

/** 内置常用运维快捷命令预设（供用户首次空列表时一键导入）。 */
export const DEFAULT_SSH_QUICK_COMMANDS: Omit<SshQuickCommandDraft, "id">[] = [
  {
    title: "K8s 所有 Pod",
    command: "kubectl get pods -A",
    userTags: ["k8s"],
    inputOnly: false,
    pinned: true,
  },
  {
    title: "磁盘空间",
    command: "df -h",
    userTags: ["系统"],
    inputOnly: false,
    pinned: true,
  },
  {
    title: "内存占用",
    command: "free -h",
    userTags: ["系统"],
    inputOnly: false,
    pinned: true,
  },
  {
    title: "监听端口",
    command: "ss -tulpn",
    userTags: ["网络"],
    inputOnly: false,
    pinned: false,
  },
  {
    title: "Docker 运行容器",
    command: "docker ps --format 'table {{.Names}}\\t{{.Status}}\\t{{.Ports}}'",
    userTags: ["docker"],
    inputOnly: false,
    pinned: false,
  },
  {
    title: "跟踪日志模板",
    command: "tail -n 200 -f ",
    userTags: ["日志"],
    inputOnly: true,
    pinned: true,
  },
];

/** 从持久化片段中过滤并解析 SSH 快捷命令（自动剥离内部控制标签）。 */
export function parseSshQuickCommands(snippets: SavedSnippet[]): SshQuickCommand[] {
  return snippets
    .filter((s) => s.module === "SSH")
    .map((s) => {
      const tagSet = new Set(s.tags);
      const userTags = s.tags.filter((t) => !INTERNAL_TAGS.has(t));
      return {
        id: s.id,
        title: s.title,
        command: s.content,
        userTags,
        inputOnly: tagSet.has(QUICK_CMD_TAG_INPUT_ONLY),
        pinned: tagSet.has(QUICK_CMD_TAG_PINNED),
        updatedAtMs: s.updatedAtMs,
      };
    })
    .sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      return b.updatedAtMs - a.updatedAtMs;
    });
}

/** 将前端快捷命令表单转为后端 `SaveSnippetInput` 载荷。 */
export function buildQuickCommandSnippetInput(draft: SshQuickCommandDraft): SaveSnippetInput {
  const cleanTags = Array.from(
    new Set(
      draft.userTags
        .map((t) => t.trim())
        .filter((t) => t.length > 0 && !INTERNAL_TAGS.has(t)),
    ),
  );
  if (draft.inputOnly) {
    cleanTags.push(QUICK_CMD_TAG_INPUT_ONLY);
  }
  if (draft.pinned) {
    cleanTags.push(QUICK_CMD_TAG_PINNED);
  }
  return {
    id: draft.id,
    module: "SSH",
    title: draft.title.trim(),
    content: draft.command,
    tags: cleanTags,
  };
}

/**
 * 将命令文本规范化为发往远端 PTY 的实际字节文本。
 *
 * - 将 `\r\n` 与 `\n` 统一转为 PTY 标准的 `\r`；
 * - 当 `inputOnly` 为 `false`（自动执行）时确保末尾包含 `\r`；
 * - 当 `inputOnly` 为 `true`（仅输入不回车）时去除末尾换行以便用户继续补充参数。
 */
export function formatTerminalCommandPayload(command: string, inputOnly: boolean): string {
  if (!command) return "";
  const normalized = command.replace(/\r\n/g, "\r").replace(/\n/g, "\r");
  if (inputOnly) {
    return normalized.replace(/\r+$/g, "");
  }
  return normalized.endsWith("\r") ? normalized : `${normalized}\r`;
}

/** 将逗号或空格分隔的标签输入解析为去重标签数组。 */
export function parseTagString(raw: string): string[] {
  return Array.from(
    new Set(
      raw
        .split(/[,，\s]+/)
        .map((item) => item.trim())
        .filter((item) => item.length > 0 && !INTERNAL_TAGS.has(item)),
    ),
  );
}
