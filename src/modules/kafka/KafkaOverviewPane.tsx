import { AlertTriangle, Crown, RefreshCw, Server } from "lucide-react";
import type { KafkaClusterOverview } from "@/lib/ipc/kafka";

interface KafkaOverviewPaneProps {
  overview: KafkaClusterOverview | null;
  loading: boolean;
  onRefresh: () => void;
  editorFontSize: number;
}

/** Kafka 集群概览面板：展示 Cluster ID、Controller、健康指标与 Broker 节点表。 */
export function KafkaOverviewPane({
  overview,
  loading,
  onRefresh,
  editorFontSize,
}: KafkaOverviewPaneProps) {
  if (!overview) {
    return (
      <div className="flex flex-1 items-center justify-center text-xs opacity-60">
        {loading ? "正在采集 Kafka 集群元数据..." : "暂无集群概览数据"}
      </div>
    );
  }

  const healthy = overview.underReplicatedPartitions === 0 && overview.offlinePartitions === 0;

  return (
    <div className="flex-1 overflow-auto p-4">
      <div className="mx-auto max-w-5xl space-y-4">
        {/* 集群头部横幅 */}
        <div
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-4"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div className="flex items-center gap-3">
            <div
              className={`flex h-10 w-10 items-center justify-center rounded-xl ${
                healthy
                  ? "bg-emerald-500/15 text-emerald-500"
                  : "bg-amber-500/15 text-amber-500"
              }`}
            >
              {healthy ? <Server className="h-5 w-5" /> : <AlertTriangle className="h-5 w-5" />}
            </div>
            <div>
              <div className="flex items-center gap-2">
                <span className="text-sm font-semibold">
                  集群 ID：{overview.clusterId || "（未返回）"}
                </span>
                <span
                  className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                    healthy
                      ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                      : "bg-amber-500/15 text-amber-700 dark:text-amber-300"
                  }`}
                >
                  {healthy ? "健康" : "存在告警分区"}
                </span>
              </div>
              <div className="mt-0.5 text-xs" style={{ color: "var(--wa-text-muted)" }}>
                Controller Broker: #{overview.controllerId} · 已协商协议 API：{overview.apiVersionCount} 项
              </div>
            </div>
          </div>

          <button
            type="button"
            disabled={loading}
            onClick={onRefresh}
            className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium hover:opacity-80 disabled:opacity-40"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            刷新元数据
          </button>
        </div>

        {/* 6 项核心指标卡片 */}
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
          <MetricCard label="在线 Brokers" value={String(overview.brokers.length)} />
          <MetricCard label="业务 Topics" value={String(overview.topicCount)} />
          <MetricCard label="内部 Topics" value={String(overview.internalTopicCount)} />
          <MetricCard label="总分区数" value={String(overview.totalPartitions)} />
          <MetricCard
            label="副本不足分区"
            value={String(overview.underReplicatedPartitions)}
            tone={overview.underReplicatedPartitions > 0 ? "warn" : "normal"}
          />
          <MetricCard
            label="离线分区"
            value={String(overview.offlinePartitions)}
            tone={overview.offlinePartitions > 0 ? "danger" : "normal"}
          />
        </div>

        {/* Broker 节点列表 */}
        <div
          className="overflow-hidden rounded-xl border"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div
            className="flex items-center justify-between border-b px-4 py-2.5 text-xs font-semibold"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <span>Broker 节点列表（{overview.brokers.length}）</span>
          </div>
          <div className="overflow-x-auto">
            <table
              className="font-mono-code w-full border-collapse text-left"
              style={{ fontSize: `${editorFontSize}px` }}
            >
              <thead>
                <tr
                  className="border-b text-[11px] font-medium"
                  style={{
                    backgroundColor: "var(--wa-surface-muted)",
                    borderColor: "var(--wa-border)",
                    color: "var(--wa-text-muted)",
                  }}
                >
                  <th className="px-4 py-2">Node ID</th>
                  <th className="px-4 py-2">地址（Host:Port）</th>
                  <th className="px-4 py-2">机架（Rack）</th>
                  <th className="px-4 py-2">角色</th>
                </tr>
              </thead>
              <tbody>
                {overview.brokers.map((b) => (
                  <tr
                    key={b.nodeId}
                    className="border-b last:border-b-0"
                    style={{ borderColor: "var(--wa-border)" }}
                  >
                    <td className="px-4 py-2 font-semibold">#{b.nodeId}</td>
                    <td className="select-text px-4 py-2">
                      {b.host}:{b.port}
                    </td>
                    <td className="px-4 py-2 opacity-75">{b.rack || "-"}</td>
                    <td className="px-4 py-2">
                      {b.isController ? (
                        <span className="inline-flex items-center gap-1 rounded bg-amber-500/15 px-2 py-0.5 text-[11px] font-semibold text-amber-600 dark:text-amber-300">
                          <Crown className="h-3 w-3" />
                          Controller
                        </span>
                      ) : (
                        <span className="text-xs opacity-65">Broker</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </div>
  );
}

function MetricCard({
  label,
  value,
  tone = "normal",
}: {
  label: string;
  value: string;
  tone?: "normal" | "warn" | "danger";
}) {
  const valueClass =
    tone === "danger"
      ? "text-rose-500"
      : tone === "warn"
        ? "text-amber-500"
        : "";
  return (
    <div
      className="rounded-xl border p-3"
      style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
    >
      <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
        {label}
      </div>
      <div className={`mt-1 text-lg font-bold tabular-nums ${valueClass}`}>{value}</div>
    </div>
  );
}
