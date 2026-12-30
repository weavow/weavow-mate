import { Activity, Database, HardDrive, Layers, RefreshCw, Server, Star } from "lucide-react";
import type { EsClusterOverview, EsSessionInfo } from "@/lib/ipc/es";
import { formatEsBytes } from "./esQueryUtils";

interface EsOverviewPaneProps {
  session: EsSessionInfo;
  overview: EsClusterOverview | null;
  loading: boolean;
  onRefresh: () => void;
}

function healthStyle(status: string): { dot: string; badge: string; label: string } {
  const s = status.toLowerCase();
  if (s === "green") {
    return {
      dot: "bg-emerald-500",
      badge: "border-emerald-500/40 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300",
      label: "GREEN · 健康",
    };
  }
  if (s === "yellow") {
    return {
      dot: "bg-amber-500",
      badge: "border-amber-500/40 bg-amber-500/15 text-amber-700 dark:text-amber-300",
      label: "YELLOW · 副本未齐",
    };
  }
  if (s === "red") {
    return {
      dot: "bg-rose-500",
      badge: "border-rose-500/40 bg-rose-500/15 text-rose-700 dark:text-rose-300",
      label: "RED · 存在不可用主分片",
    };
  }
  return {
    dot: "bg-slate-400",
    badge: "border-slate-500/30 bg-slate-500/10 text-slate-600 dark:text-slate-300",
    label: status || "UNKNOWN",
  };
}

/**
 * Elasticsearch 集群概览视图（健康状态、分片统计、文档与存储汇总、节点资源表）。
 */
export function EsOverviewPane({ session, overview, loading, onRefresh }: EsOverviewPaneProps) {
  const health = healthStyle(overview?.status ?? "unknown");

  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <div className="mx-auto max-w-6xl space-y-4">
        {/* 集群健康头卡 */}
        <div
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-4"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div className="flex flex-wrap items-center gap-3">
            <div className={`inline-flex items-center gap-2 rounded-lg border px-3 py-1.5 text-xs font-semibold ${health.badge}`}>
              <span className={`h-2.5 w-2.5 rounded-full ${health.dot}`} />
              {health.label}
            </div>
            <div>
              <div className="text-sm font-semibold">
                {overview?.clusterName || session.clusterName}
              </div>
              <div className="font-mono-code text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                {session.scheme}://{session.host}:{session.port} · {session.distribution}{" "}
                {session.serverVersion} (Lucene {session.luceneVersion})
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
            刷新概览
          </button>
        </div>

        {/* 6 项核心指标卡片 */}
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-6">
          {[
            {
              label: "节点 / 数据节点",
              value: overview ? `${overview.numberOfNodes} / ${overview.numberOfDataNodes}` : "-",
              icon: Server,
              accent: "text-blue-500",
            },
            {
              label: "索引总数",
              value: overview ? overview.indicesCount.toLocaleString() : "-",
              icon: Database,
              accent: "text-indigo-500",
            },
            {
              label: "文档总量",
              value: overview ? overview.docsCount.toLocaleString() : "-",
              icon: Layers,
              accent: "text-emerald-500",
            },
            {
              label: "存储占用",
              value: overview ? formatEsBytes(overview.storeSizeBytes) : "-",
              icon: HardDrive,
              accent: "text-amber-500",
            },
            {
              label: "活跃分片 (主/总)",
              value: overview
                ? `${overview.activePrimaryShards} / ${overview.activeShards}`
                : "-",
              icon: Activity,
              accent: "text-cyan-500",
            },
            {
              label: "未分配分片",
              value: overview ? String(overview.unassignedShards) : "-",
              icon: Activity,
              accent:
                overview && overview.unassignedShards > 0 ? "text-rose-500" : "text-slate-400",
            },
          ].map((card) => (
            <div
              key={card.label}
              className="rounded-xl border p-3"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div className="flex items-center justify-between text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                <span>{card.label}</span>
                <card.icon className={`h-3.5 w-3.5 ${card.accent}`} />
              </div>
              <div className="font-mono-code mt-1.5 text-base font-semibold">{card.value}</div>
            </div>
          ))}
        </div>

        {/* 集群节点明细表 */}
        <div
          className="overflow-hidden rounded-xl border"
          style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
        >
          <div
            className="flex items-center justify-between border-b px-4 py-2.5 text-xs font-semibold"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <span>集群节点状态（_cat/nodes · {overview?.nodes.length ?? 0}）</span>
          </div>
          {!overview || overview.nodes.length === 0 ? (
            <div className="py-8 text-center text-xs" style={{ color: "var(--wa-text-muted)" }}>
              {loading ? "正在加载节点信息..." : "未获取到节点列表（可能受权限限制）"}
            </div>
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full border-collapse text-left text-xs">
                <thead>
                  <tr
                    className="border-b"
                    style={{
                      backgroundColor: "var(--wa-surface-muted)",
                      borderColor: "var(--wa-border)",
                    }}
                  >
                    <th className="px-3 py-2 font-semibold">节点名称</th>
                    <th className="px-3 py-2 font-semibold">IP</th>
                    <th className="px-3 py-2 font-semibold">角色</th>
                    <th className="px-3 py-2 text-right font-semibold">Heap %</th>
                    <th className="px-3 py-2 text-right font-semibold">RAM %</th>
                    <th className="px-3 py-2 text-right font-semibold">CPU %</th>
                    <th className="px-3 py-2 text-right font-semibold">1m Load</th>
                  </tr>
                </thead>
                <tbody>
                  {overview.nodes.map((node) => (
                    <tr
                      key={`${node.name}-${node.ip}`}
                      className="border-b hover:bg-blue-500/5"
                      style={{ borderColor: "var(--wa-border)" }}
                    >
                      <td className="font-mono-code px-3 py-2 font-medium">
                        <span className="inline-flex items-center gap-1.5">
                          {node.isMaster && (
                            <span title="当前主节点（Master）">
                              <Star className="h-3.5 w-3.5 fill-amber-400 text-amber-400" />
                            </span>
                          )}
                          {node.name}
                        </span>
                      </td>
                      <td className="font-mono-code px-3 py-2">{node.ip}</td>
                      <td className="font-mono-code px-3 py-2 opacity-80">{node.nodeRole || "-"}</td>
                      <td className="font-mono-code px-3 py-2 text-right">{node.heapPercent || "-"}%</td>
                      <td className="font-mono-code px-3 py-2 text-right">{node.ramPercent || "-"}%</td>
                      <td className="font-mono-code px-3 py-2 text-right">{node.cpu || "-"}%</td>
                      <td className="font-mono-code px-3 py-2 text-right">{node.load1m || "-"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
