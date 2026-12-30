import { DatabaseWorkbench } from "@/modules/database/DatabaseWorkbench";
import { DevToolsWorkbench } from "@/modules/devtools/DevToolsWorkbench";
import { EsWorkbench } from "@/modules/es/EsWorkbench";
import { JsonWorkbench } from "@/modules/json/JsonWorkbench";
import { KafkaWorkbench } from "@/modules/kafka/KafkaWorkbench";
import { RedisWorkbench } from "@/modules/redis/RedisWorkbench";
import { SftpWorkbench } from "@/modules/sftp/SftpWorkbench";
import { SshWorkbench } from "@/modules/ssh/SshWorkbench";
import { useAppStore } from "@/stores/useAppStore";

/**
 * 主区多标签视图宿主（覆盖首期全部六大工具模块）。
 *
 * 所有打开的标签页均保持挂载并通过 `hidden` 切换显示，确保在 JSON / SSH / SFTP / 数据库 /
 * Redis / 工具箱间切换标签时活跃会话、终端滚动缓冲、查询结果与传输队列均不会断开或重置；
 * 关闭标签时卸载并自动回收底层 Rust 资源与 SSH 隧道租约。
 */
export function ModuleWorkspaceView() {
  const workspace = useAppStore((s) => s.workspace);
  const activeTabId = workspace.activeTabId ?? workspace.tabs[0]?.id;

  return (
    <div className="flex min-w-0 flex-1 overflow-hidden">
      {workspace.tabs.map((tab) => {
        const isActive = tab.id === activeTabId;
        return (
          <div
            key={tab.id}
            className={isActive ? "flex min-w-0 flex-1 overflow-hidden" : "hidden"}
          >
            {tab.module === "JSON" ? (
              <JsonWorkbench tabId={tab.id} />
            ) : tab.module === "DEVTOOLS" ? (
              <DevToolsWorkbench />
            ) : tab.module === "SSH" ? (
              <SshWorkbench
                tabId={tab.id}
                initialConnectionId={tab.connectionId}
                isActive={isActive}
              />
            ) : tab.module === "SFTP" ? (
              <SftpWorkbench tabId={tab.id} initialConnectionId={tab.connectionId} />
            ) : tab.module === "DATABASE" ? (
              <DatabaseWorkbench tabId={tab.id} initialConnectionId={tab.connectionId} />
            ) : tab.module === "ELASTICSEARCH" ? (
              <EsWorkbench tabId={tab.id} initialConnectionId={tab.connectionId} />
            ) : tab.module === "KAFKA" ? (
              <KafkaWorkbench tabId={tab.id} initialConnectionId={tab.connectionId} />
            ) : (
              <RedisWorkbench tabId={tab.id} initialConnectionId={tab.connectionId} />
            )}
          </div>
        );
      })}
    </div>
  );
}
