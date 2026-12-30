import { beforeEach, describe, expect, it } from "vitest";
import { useAppStore } from "@/stores/useAppStore";

describe("useAppStore 工作台多标签与模块切换", () => {
  beforeEach(() => {
    useAppStore.setState({
      workspace: {
        activeModule: "JSON",
        sidebarOpen: true,
        sidebarWidth: 260,
        activeTabId: "tab-init",
        tabs: [{ id: "tab-init", module: "JSON", title: "JSON 格式化" }],
      },
      commandPaletteOpen: false,
    });
  });

  it("切换未打开的新模块时自动创建对应标签并激活", () => {
    useAppStore.getState().setActiveModule("DATABASE");
    const ws = useAppStore.getState().workspace;
    expect(ws.activeModule).toBe("DATABASE");
    expect(ws.tabs).toHaveLength(2);
    expect(ws.tabs[1]?.module).toBe("DATABASE");
    expect(ws.activeTabId).toBe(ws.tabs[1]?.id);
  });

  it("打开带 PROD 标识的连接标签且重复打开不产生重复标签", () => {
    const prodConn = {
      id: "conn-prod-1",
      kind: "MYSQL" as const,
      name: "生产订单库",
      environmentTag: "PROD" as const,
      readOnly: true,
      host: "10.0.0.10",
      port: 3306,
      hasSshTunnel: true,
      hasSecret: true,
    };

    useAppStore.getState().openConnectionTab(prodConn);
    useAppStore.getState().openConnectionTab(prodConn);

    const ws = useAppStore.getState().workspace;
    const matching = ws.tabs.filter((t) => t.connectionId === "conn-prod-1");
    expect(matching).toHaveLength(1);
    expect(matching[0]?.environmentTag).toBe("PROD");
    expect(matching[0]?.module).toBe("DATABASE");
  });

  it("关闭最后一个标签时自动兜底保留可用工作标签", () => {
    useAppStore.getState().closeTab("tab-init");
    const ws = useAppStore.getState().workspace;
    expect(ws.tabs).toHaveLength(1);
    expect(ws.activeTabId).toBe(ws.tabs[0]?.id);
  });

  it("从活跃 SSH 一键打开联动 SFTP 标签并登记会话", () => {
    useAppStore.getState().openLinkedSftpTab({
      sftpSessionId: "sftp_linked_01",
      connectionId: "conn-ssh-1",
      connectionName: "生产跳板机",
      linkedSshSessionId: "ssh_01",
      environmentTag: "PROD",
      homeDir: "/home/ops",
    });
    const state = useAppStore.getState();
    const active = state.workspace.tabs.find((t) => t.id === state.workspace.activeTabId);
    expect(active?.module).toBe("SFTP");
    expect(active?.environmentTag).toBe("PROD");
    expect(active && state.tabSessions[active.id]?.sessionId).toBe("sftp_linked_01");
  });
});
