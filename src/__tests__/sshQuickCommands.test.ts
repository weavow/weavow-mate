import { beforeEach, describe, expect, it } from "vitest";
import type { SavedSnippet } from "@/lib/ipc/types";
import {
  QUICK_CMD_TAG_INPUT_ONLY,
  QUICK_CMD_TAG_PINNED,
  buildQuickCommandSnippetInput,
  formatTerminalCommandPayload,
  parseSshQuickCommands,
  parseTagString,
} from "@/modules/ssh/quickCommandUtils";
import { useAppStore } from "@/stores/useAppStore";

describe("SSH Quick Commands & Batch Input helpers", () => {
  beforeEach(() => {
    useAppStore.setState({
      sshBatchHistory: [],
      tabSessions: {},
    });
  });

  it("parses SSH quick commands, strips internal markers, and sorts pinned first", () => {
    const snippets: SavedSnippet[] = [
      {
        id: "json-1",
        module: "JSON",
        title: "JSON 示例",
        content: "{}",
        tags: ["json"],
        createdAtMs: 100,
        updatedAtMs: 300,
      },
      {
        id: "ssh-1",
        module: "SSH",
        title: "查看监听端口",
        content: "ss -tulpn",
        tags: ["网络"],
        createdAtMs: 100,
        updatedAtMs: 500,
      },
      {
        id: "ssh-2",
        module: "SSH",
        title: "跟踪日志",
        content: "tail -f ",
        tags: ["日志", QUICK_CMD_TAG_INPUT_ONLY, QUICK_CMD_TAG_PINNED],
        createdAtMs: 100,
        updatedAtMs: 200,
      },
    ];

    const parsed = parseSshQuickCommands(snippets);
    expect(parsed).toHaveLength(2);
    expect(parsed[0].id).toBe("ssh-2");
    expect(parsed[0].pinned).toBe(true);
    expect(parsed[0].inputOnly).toBe(true);
    expect(parsed[0].userTags).toEqual(["日志"]);
    expect(parsed[1].id).toBe("ssh-1");
    expect(parsed[1].pinned).toBe(false);
    expect(parsed[1].inputOnly).toBe(false);
  });

  it("builds SaveSnippetInput preserving flags and deduplicating user tags", () => {
    const input = buildQuickCommandSnippetInput({
      title: "  K8s Pods  ",
      command: "kubectl get pods -A",
      userTags: ["k8s", "巡检", "k8s", QUICK_CMD_TAG_PINNED],
      inputOnly: true,
      pinned: true,
    });
    expect(input.module).toBe("SSH");
    expect(input.title).toBe("K8s Pods");
    expect(input.tags).toEqual([
      "k8s",
      "巡检",
      QUICK_CMD_TAG_INPUT_ONLY,
      QUICK_CMD_TAG_PINNED,
    ]);
  });

  it("formats PTY payloads for auto-execute and inputOnly modes", () => {
    expect(formatTerminalCommandPayload("df -h", false)).toBe("df -h\r");
    expect(formatTerminalCommandPayload("cd /var/log\r\nls -la\n", false)).toBe(
      "cd /var/log\rls -la\r",
    );
    expect(formatTerminalCommandPayload("tail -f /var/log/app.log\n", true)).toBe(
      "tail -f /var/log/app.log",
    );
    expect(formatTerminalCommandPayload("", false)).toBe("");
  });

  it("parses tag strings with English/Chinese commas and spaces", () => {
    expect(parseTagString("k8s, 巡检，生产 k8s")).toEqual(["k8s", "巡检", "生产"]);
  });

  it("deduplicates sshBatchHistory and stores session broadcast metadata", () => {
    const store = useAppStore.getState();
    store.pushSshBatchHistory("uptime");
    store.pushSshBatchHistory("df -h");
    store.pushSshBatchHistory("uptime");
    expect(useAppStore.getState().sshBatchHistory).toEqual(["uptime", "df -h"]);

    store.registerTabSession("tab-ssh-1", "SSH", "sess-1", {
      label: "prod-k8s (root@10.0.0.1)",
      environmentTag: "PROD",
    });
    expect(useAppStore.getState().tabSessions["tab-ssh-1"]).toEqual({
      kind: "SSH",
      sessionId: "sess-1",
      label: "prod-k8s (root@10.0.0.1)",
      environmentTag: "PROD",
    });

    store.clearSshBatchHistory();
    expect(useAppStore.getState().sshBatchHistory).toEqual([]);
  });
});
