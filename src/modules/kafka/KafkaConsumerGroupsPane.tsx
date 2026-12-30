import { useMemo, useState } from "react";
import { Eye, Loader2, RefreshCw, Search, Users } from "lucide-react";
import type {
  KafkaConsumerGroupDetail,
  KafkaConsumerGroupSummary,
} from "@/lib/ipc/kafka";

interface KafkaConsumerGroupsPaneProps {
  groups: KafkaConsumerGroupSummary[];
  loadingList: boolean;
  onRefreshList: () => void;
  selectedGroupId: string | null;
  groupDetail: KafkaConsumerGroupDetail | null;
  loadingDetail: boolean;
  onSelectGroup: (groupId: string) => void;
  onBrowseTopic: (topic: string, partition?: number) => void;
  editorFontSize: number;
}

function stateBadgeClass(state: string): string {
  const upper = state.toUpperCase();
  if (upper === "STABLE") {
    return "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300";
  }
  if (upper.includes("REBALANCE")) {
    return "bg-amber-500/15 text-amber-700 dark:text-amber-300";
  }
  if (upper === "DEAD") {
    return "bg-rose-500/15 text-rose-600 dark:text-rose-300";
  }
  return "bg-slate-500/15 text-slate-600 dark:text-slate-300";
}

/** Kafka 消费组与 Lag 监控面板：左侧消费组列表，右侧成员详情与各分区 Offset / Lag 积压表。 */
export function KafkaConsumerGroupsPane({
  groups,
  loadingList,
  onRefreshList,
  selectedGroupId,
  groupDetail,
  loadingDetail,
  onSelectGroup,
  onBrowseTopic,
  editorFontSize,
}: KafkaConsumerGroupsPaneProps) {
  const [keyword, setKeyword] = useState("");

  const filteredGroups = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    if (!q) return groups;
    return groups.filter(
      (g) => g.groupId.toLowerCase().includes(q) || g.state.toLowerCase().includes(q),
    );
  }, [groups, keyword]);

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* 左侧消费组列表 */}
      <div
        className="flex w-80 shrink-0 flex-col border-r"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="space-y-2 border-b p-2.5" style={{ borderColor: "var(--wa-border)" }}>
          <div className="flex items-center gap-1.5">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 opacity-50" />
              <input
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder="筛选消费组 ID..."
                className="w-full rounded-md border py-1 pr-2 pl-7 text-xs outline-none focus:ring-1 focus:ring-blue-500"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              />
            </div>
            <button
              type="button"
              onClick={onRefreshList}
              disabled={loadingList}
              title="刷新消费组列表"
              className="rounded-md border p-1.5 hover:opacity-80 disabled:opacity-40"
              style={{ borderColor: "var(--wa-border)" }}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loadingList ? "animate-spin" : ""}`} />
            </button>
          </div>
          <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
            共 {filteredGroups.length} 个消费组
          </div>
        </div>

        <div className="flex-1 overflow-y-auto p-1.5">
          {filteredGroups.length === 0 ? (
            <div className="py-8 text-center text-xs opacity-60">
              {loadingList ? "正在聚合全集群消费组..." : "暂无消费组"}
            </div>
          ) : (
            filteredGroups.map((g) => {
              const active = selectedGroupId === g.groupId;
              return (
                <button
                  key={g.groupId}
                  type="button"
                  onClick={() => onSelectGroup(g.groupId)}
                  className={`mb-0.5 flex w-full flex-col rounded-lg px-2.5 py-2 text-left transition ${
                    active ? "bg-blue-500/15 text-blue-600 dark:text-blue-300" : "hover:bg-black/5 dark:hover:bg-white/5"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono-code truncate text-xs font-medium">{g.groupId}</span>
                    <span
                      className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-semibold ${stateBadgeClass(g.state)}`}
                    >
                      {g.state}
                    </span>
                  </div>
                  <div
                    className="mt-0.5 flex items-center justify-between text-[10px]"
                    style={{ color: "var(--wa-text-muted)" }}
                  >
                    <span>{g.protocolType || "consumer"}</span>
                    <span>Coordinator #{g.coordinatorId}</span>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </div>

      {/* 右侧消费组详情 */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {!selectedGroupId ? (
          <div className="flex flex-1 items-center justify-center text-xs opacity-60">
            从左侧选择一个消费组查看成员列表、消费位移与各分区消息积压（Lag）
          </div>
        ) : loadingDetail && !groupDetail ? (
          <div className="flex flex-1 items-center justify-center text-xs opacity-65">
            <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            正在采集消费组位移与水位...
          </div>
        ) : groupDetail ? (
          <div className="flex-1 space-y-4 overflow-auto p-4">
            {/* 头部概览 */}
            <div
              className="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-3.5"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div>
                <div className="flex items-center gap-2">
                  <span className="font-mono-code text-sm font-semibold">{groupDetail.groupId}</span>
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${stateBadgeClass(groupDetail.state)}`}
                  >
                    {groupDetail.state}
                  </span>
                </div>
                <div className="mt-0.5 text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                  Coordinator #{groupDetail.coordinatorId} · 协议：{groupDetail.protocolType || "consumer"}
                  {groupDetail.protocol ? ` (${groupDetail.protocol})` : ""} · 活跃成员：
                  {groupDetail.members.length}
                </div>
              </div>

              <div className="flex items-center gap-3">
                <div className="text-right">
                  <div className="text-[10px]" style={{ color: "var(--wa-text-muted)" }}>
                    总积压量（Total Lag）
                  </div>
                  <div
                    className={`font-mono-code text-lg font-bold tabular-nums ${
                      groupDetail.totalLag > 1000
                        ? "text-rose-500"
                        : groupDetail.totalLag > 0
                          ? "text-amber-500"
                          : "text-emerald-500"
                    }`}
                  >
                    {groupDetail.totalLag.toLocaleString()}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={loadingDetail}
                  onClick={() => onSelectGroup(groupDetail.groupId)}
                  className="rounded-lg border p-2 hover:opacity-80 disabled:opacity-40"
                  style={{ borderColor: "var(--wa-border)" }}
                  title="刷新消费组详情"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${loadingDetail ? "animate-spin" : ""}`} />
                </button>
              </div>
            </div>

            {/* 分区消费位移与 Lag */}
            <div
              className="overflow-hidden rounded-xl border"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div
                className="border-b px-3.5 py-2 text-xs font-semibold"
                style={{ borderColor: "var(--wa-border)" }}
              >
                分区消费位移与积压（{groupDetail.offsets.length}）
              </div>
              {groupDetail.offsets.length === 0 ? (
                <div className="py-6 text-center text-xs opacity-60">该消费组暂无已提交的分区位移</div>
              ) : (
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
                        <th className="px-3 py-2">Topic</th>
                        <th className="px-3 py-2">分区</th>
                        <th className="px-3 py-2 text-right">当前 Offset</th>
                        <th className="px-3 py-2 text-right">最新水位 (LEO)</th>
                        <th className="px-3 py-2 text-right">积压 (Lag)</th>
                        <th className="px-3 py-2 text-right">操作</th>
                      </tr>
                    </thead>
                    <tbody>
                      {groupDetail.offsets.map((row) => (
                        <tr
                          key={`${row.topic}-${row.partition}`}
                          className="border-b last:border-b-0 hover:bg-black/5 dark:hover:bg-white/5"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <td className="select-text px-3 py-1.5 font-medium">{row.topic}</td>
                          <td className="px-3 py-1.5">#{row.partition}</td>
                          <td className="px-3 py-1.5 text-right tabular-nums">
                            {row.currentOffset.toLocaleString()}
                          </td>
                          <td className="px-3 py-1.5 text-right tabular-nums">
                            {row.logEndOffset.toLocaleString()}
                          </td>
                          <td className="px-3 py-1.5 text-right font-semibold tabular-nums">
                            <span
                              className={`rounded px-1.5 py-0.5 ${
                                row.lag > 1000
                                  ? "bg-rose-500/15 text-rose-500"
                                  : row.lag > 0
                                    ? "bg-amber-500/15 text-amber-500"
                                    : "bg-emerald-500/15 text-emerald-500"
                              }`}
                            >
                              {row.lag.toLocaleString()}
                            </span>
                          </td>
                          <td className="px-3 py-1.5 text-right">
                            <button
                              type="button"
                              onClick={() => onBrowseTopic(row.topic, row.partition)}
                              className="inline-flex items-center gap-0.5 text-[11px] text-blue-500 hover:underline"
                            >
                              <Eye className="h-3 w-3" />
                              浏览
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>

            {/* 活跃成员列表 */}
            <div
              className="overflow-hidden rounded-xl border"
              style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
            >
              <div
                className="flex items-center gap-1.5 border-b px-3.5 py-2 text-xs font-semibold"
                style={{ borderColor: "var(--wa-border)" }}
              >
                <Users className="h-3.5 w-3.5 text-blue-500" />
                <span>活跃成员（{groupDetail.members.length}）</span>
              </div>
              {groupDetail.members.length === 0 ? (
                <div className="py-6 text-center text-xs opacity-60">当前无在线消费实例</div>
              ) : (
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
                        <th className="px-3 py-2">Client ID</th>
                        <th className="px-3 py-2">Host</th>
                        <th className="px-3 py-2">Member ID</th>
                        <th className="px-3 py-2">分配 Topics</th>
                      </tr>
                    </thead>
                    <tbody>
                      {groupDetail.members.map((m) => (
                        <tr
                          key={m.memberId}
                          className="border-b last:border-b-0"
                          style={{ borderColor: "var(--wa-border)" }}
                        >
                          <td className="select-text px-3 py-1.5 font-medium">{m.clientId}</td>
                          <td className="select-text px-3 py-1.5 opacity-80">{m.clientHost}</td>
                          <td className="max-w-[220px] truncate select-text px-3 py-1.5 text-[11px] opacity-75">
                            {m.memberId}
                          </td>
                          <td className="px-3 py-1.5">
                            <div className="flex flex-wrap gap-1">
                              {m.assignedTopics.length === 0 ? (
                                <span className="opacity-50">-</span>
                              ) : (
                                m.assignedTopics.map((t) => (
                                  <span
                                    key={t}
                                    className="rounded bg-blue-500/15 px-1.5 py-0.5 text-[10px] text-blue-500"
                                  >
                                    {t}
                                  </span>
                                ))
                              )}
                            </div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
