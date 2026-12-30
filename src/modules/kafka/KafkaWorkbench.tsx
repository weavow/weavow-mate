import { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  KeyRound,
  Layers,
  Loader2,
  MessageSquareText,
  Plug,
  PlugZap,
  Plus,
  Radio,
  Send,
  ShieldAlert,
  Users,
} from "lucide-react";
import { normalizeIpcError } from "@/lib/ipc/client";
import {
  closeKafkaSession,
  createKafkaTopic,
  deleteKafkaTopic,
  fetchKafkaMessages,
  getKafkaClusterOverview,
  getKafkaConsumerGroupDetail,
  getKafkaTopicDetail,
  listKafkaConsumerGroups,
  listKafkaTopics,
  openKafkaSession,
  produceKafkaMessage,
  type KafkaClusterOverview,
  type KafkaConsumerGroupDetail,
  type KafkaConsumerGroupSummary,
  type KafkaCreateTopicInput,
  type KafkaFetchRequest,
  type KafkaFetchResult,
  type KafkaProduceRequest,
  type KafkaProduceResult,
  type KafkaSessionInfo,
  type KafkaTopicDetail,
  type KafkaTopicSummary,
} from "@/lib/ipc/kafka";
import { useAppStore } from "@/stores/useAppStore";
import { KafkaConsumerGroupsPane } from "./KafkaConsumerGroupsPane";
import { KafkaMessagesPane } from "./KafkaMessagesPane";
import { KafkaOverviewPane } from "./KafkaOverviewPane";
import { KafkaProducerPane } from "./KafkaProducerPane";
import { KafkaTopicsPane } from "./KafkaTopicsPane";

type KafkaSubTab = "OVERVIEW" | "TOPICS" | "MESSAGES" | "PRODUCER" | "GROUPS";

interface KafkaWorkbenchProps {
  tabId: string;
  initialConnectionId?: string;
}

/**
 * Kafka 可视化客户端工作台：
 * 覆盖集群概览、Topics 管理、消息浏览（含 JSON 工具联动）、消息生产与消费组 Lag 监控。
 */
export function KafkaWorkbench({ tabId, initialConnectionId }: KafkaWorkbenchProps) {
  const connections = useAppStore((s) => s.connections);
  const settings = useAppStore((s) => s.settings);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const registerTabSession = useAppStore((s) => s.registerTabSession);
  const unregisterTabSession = useAppStore((s) => s.unregisterTabSession);
  const requestSafetyConfirm = useAppStore((s) => s.requestSafetyConfirm);
  const loadSnippetIntoWorkspace = useAppStore((s) => s.loadSnippetIntoWorkspace);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const kafkaConnections = connections.filter((c) => c.kind === "KAFKA");
  const [selectedConnId, setSelectedConnId] = useState(
    initialConnectionId ?? kafkaConnections[0]?.id ?? "",
  );
  const [session, setSession] = useState<KafkaSessionInfo | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [authPrompt, setAuthPrompt] = useState<string | null>(null);
  const [oneTimeSecret, setOneTimeSecret] = useState("");
  const [activeSubTab, setActiveSubTab] = useState<KafkaSubTab>("TOPICS");

  // Overview
  const [overview, setOverview] = useState<KafkaClusterOverview | null>(null);
  const [loadingOverview, setLoadingOverview] = useState(false);

  // Topics
  const [topics, setTopics] = useState<KafkaTopicSummary[]>([]);
  const [loadingTopics, setLoadingTopics] = useState(false);
  const [includeInternal, setIncludeInternal] = useState(false);
  const [selectedTopic, setSelectedTopic] = useState<string | null>(null);
  const [topicDetail, setTopicDetail] = useState<KafkaTopicDetail | null>(null);
  const [loadingTopicDetail, setLoadingTopicDetail] = useState(false);

  // Messages
  const [browseTopic, setBrowseTopic] = useState("");
  const [browsePartition, setBrowsePartition] = useState<number | undefined>(undefined);
  const [fetchResult, setFetchResult] = useState<KafkaFetchResult | null>(null);
  const [fetchingMessages, setFetchingMessages] = useState(false);

  // Producer
  const [produceTopic, setProduceTopic] = useState("");

  // Consumer Groups
  const [groups, setGroups] = useState<KafkaConsumerGroupSummary[]>([]);
  const [loadingGroups, setLoadingGroups] = useState(false);
  const [selectedGroupId, setSelectedGroupId] = useState<string | null>(null);
  const [groupDetail, setGroupDetail] = useState<KafkaConsumerGroupDetail | null>(null);
  const [loadingGroupDetail, setLoadingGroupDetail] = useState(false);

  const autoConnectDoneRef = useRef(false);

  const refreshOverview = useCallback(
    async (sessionId: string) => {
      setLoadingOverview(true);
      try {
        const data = await getKafkaClusterOverview(sessionId);
        setOverview(data);
      } catch (err) {
        notifyError(err, "获取 Kafka 集群概览失败");
      } finally {
        setLoadingOverview(false);
      }
    },
    [notifyError],
  );

  const refreshTopics = useCallback(
    async (sessionId: string, showInternal: boolean) => {
      setLoadingTopics(true);
      try {
        const list = await listKafkaTopics(sessionId, showInternal);
        setTopics(list);
        if (list.length > 0) {
          setBrowseTopic((prev) => prev || list[0].name);
          setProduceTopic((prev) => prev || list[0].name);
        }
      } catch (err) {
        notifyError(err, "加载 Kafka Topics 列表失败");
      } finally {
        setLoadingTopics(false);
      }
    },
    [notifyError],
  );

  const refreshGroups = useCallback(
    async (sessionId: string) => {
      setLoadingGroups(true);
      try {
        const list = await listKafkaConsumerGroups(sessionId);
        setGroups(list);
      } catch (err) {
        notifyError(err, "加载消费组列表失败");
      } finally {
        setLoadingGroups(false);
      }
    },
    [notifyError],
  );

  const handleConnect = useCallback(
    async (connId: string, secretOverride?: string) => {
      if (!connId) return;
      setConnecting(true);
      setAuthPrompt(null);
      try {
        const info = await openKafkaSession(connId, secretOverride);
        setSession(info);
        setOneTimeSecret("");
        const connMeta = useAppStore.getState().connections.find((c) => c.id === connId);
        registerTabSession(tabId, "KAFKA", info.sessionId, {
          label: connMeta?.name ?? info.bootstrapDisplay,
          environmentTag: info.environmentTag,
        });
        notify({
          tone: "success",
          title: `已连接 Kafka 集群（${info.brokerCount} Brokers）`,
          detail: info.viaSshTunnel ? "已通过 SSH 隧道安全转发" : info.bootstrapDisplay,
        });
        void Promise.all([
          refreshOverview(info.sessionId),
          refreshTopics(info.sessionId, includeInternal),
        ]);
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_KAFKA_AUTH_FAILED") {
          setAuthPrompt(normalized.message);
        } else {
          notifyError(err, "连接 Kafka 集群失败");
        }
      } finally {
        setConnecting(false);
      }
    },
    [includeInternal, notify, notifyError, refreshOverview, refreshTopics, registerTabSession, tabId],
  );

  const handleDisconnect = async () => {
    if (!session) return;
    const sid = session.sessionId;
    setSession(null);
    setOverview(null);
    setTopics([]);
    setSelectedTopic(null);
    setTopicDetail(null);
    setFetchResult(null);
    setGroups([]);
    setSelectedGroupId(null);
    setGroupDetail(null);
    unregisterTabSession(tabId);
    try {
      await closeKafkaSession(sid);
    } catch {
      // ignore close errors
    }
  };

  // 从侧栏连接卡片点开时自动连接
  useEffect(() => {
    if (initialConnectionId && !autoConnectDoneRef.current) {
      autoConnectDoneRef.current = true;
      setSelectedConnId(initialConnectionId);
      void handleConnect(initialConnectionId);
    }
  }, [initialConnectionId, handleConnect]);

  // 切换到消费组页签时按需加载消费组列表
  useEffect(() => {
    if (session && activeSubTab === "GROUPS" && groups.length === 0 && !loadingGroups) {
      void refreshGroups(session.sessionId);
    }
  }, [session, activeSubTab, groups.length, loadingGroups, refreshGroups]);

  const handleSelectTopic = async (topicName: string) => {
    if (!session) return;
    setSelectedTopic(topicName);
    setLoadingTopicDetail(true);
    try {
      const detail = await getKafkaTopicDetail(session.sessionId, topicName);
      setTopicDetail(detail);
    } catch (err) {
      notifyError(err, `加载 Topic ${topicName} 详情失败`);
    } finally {
      setLoadingTopicDetail(false);
    }
  };

  const handleCreateTopic = async (
    input: KafkaCreateTopicInput,
    confirmToken?: string,
  ): Promise<boolean> => {
    if (!session) return false;
    try {
      await createKafkaTopic(session.sessionId, input, confirmToken);
      notify({ tone: "success", title: `Topic ${input.name} 创建成功` });
      void refreshTopics(session.sessionId, includeInternal);
      void refreshOverview(session.sessionId);
      return true;
    } catch (err) {
      const normalized = normalizeIpcError(err);
      if (normalized.code === "WA_KAFKA_SAFETY_BLOCKED" && !confirmToken) {
        const token = String(normalized.details?.confirmToken ?? "");
        requestSafetyConfirm({
          title: "生产环境创建 Kafka Topic 二次确认",
          environmentTag: session.environmentTag,
          statementType: `CREATE_TOPIC ${input.name}`,
          reason: normalized.message,
          statementPreview: `Topic: ${input.name}\nPartitions: ${input.numPartitions}, ReplicationFactor: ${input.replicationFactor}`,
          confirmKeyword: input.name,
          onConfirm: () => {
            void handleCreateTopic(input, token);
          },
        });
        return false;
      }
      notifyError(err, `创建 Topic ${input.name} 失败`);
      return false;
    }
  };

  const handleDeleteTopic = async (topicName: string, confirmToken?: string): Promise<void> => {
    if (!session) return;
    if (!confirmToken && session.environmentTag !== "PROD") {
      requestSafetyConfirm({
        title: "确认删除 Kafka Topic",
        environmentTag: session.environmentTag,
        statementType: `DELETE_TOPIC ${topicName}`,
        reason: `即将永久删除 Topic「${topicName}」及其全部分区消息数据，操作不可撤销。`,
        statementPreview: `DELETE_TOPIC ${topicName}`,
        confirmKeyword: topicName,
        onConfirm: () => {
          void (async () => {
            try {
              await deleteKafkaTopic(session.sessionId, topicName);
              notify({ tone: "success", title: `Topic ${topicName} 已删除` });
              if (selectedTopic === topicName) {
                setSelectedTopic(null);
                setTopicDetail(null);
              }
              void refreshTopics(session.sessionId, includeInternal);
              void refreshOverview(session.sessionId);
            } catch (e) {
              notifyError(e, `删除 Topic ${topicName} 失败`);
            }
          })();
        },
      });
      return;
    }

    try {
      await deleteKafkaTopic(session.sessionId, topicName, confirmToken);
      notify({ tone: "success", title: `Topic ${topicName} 已删除` });
      if (selectedTopic === topicName) {
        setSelectedTopic(null);
        setTopicDetail(null);
      }
      void refreshTopics(session.sessionId, includeInternal);
      void refreshOverview(session.sessionId);
    } catch (err) {
      const normalized = normalizeIpcError(err);
      if (normalized.code === "WA_KAFKA_SAFETY_BLOCKED" && !confirmToken) {
        const token = String(normalized.details?.confirmToken ?? "");
        requestSafetyConfirm({
          title: "生产环境删除 Kafka Topic 二次确认",
          environmentTag: session.environmentTag,
          statementType: `DELETE_TOPIC ${topicName}`,
          reason: normalized.message,
          statementPreview: `DELETE_TOPIC ${topicName}`,
          confirmKeyword: topicName,
          onConfirm: () => {
            void handleDeleteTopic(topicName, token);
          },
        });
        return;
      }
      notifyError(err, `删除 Topic ${topicName} 失败`);
    }
  };

  const handleFetchMessages = async (req: KafkaFetchRequest) => {
    if (!session) return;
    setFetchingMessages(true);
    try {
      const res = await fetchKafkaMessages(session.sessionId, req);
      setFetchResult(res);
    } catch (err) {
      notifyError(err, "拉取 Kafka 消息失败");
    } finally {
      setFetchingMessages(false);
    }
  };

  const handleProduceMessage = async (
    req: KafkaProduceRequest,
    confirmToken?: string,
  ): Promise<KafkaProduceResult | null> => {
    if (!session) return null;
    try {
      const res = await produceKafkaMessage(session.sessionId, req, confirmToken);
      notify({
        tone: "success",
        title: `消息已写入 ${res.topic} [P#${res.partition} @ Offset ${res.offset}]`,
      });
      return res;
    } catch (err) {
      const normalized = normalizeIpcError(err);
      if (normalized.code === "WA_KAFKA_SAFETY_BLOCKED" && !confirmToken) {
        const token = String(normalized.details?.confirmToken ?? "");
        requestSafetyConfirm({
          title: "生产环境发送 Kafka 消息二次确认",
          environmentTag: session.environmentTag,
          statementType: `PRODUCE ${req.topic}`,
          reason: normalized.message,
          statementPreview: `Topic: ${req.topic}\nKey: ${req.key ?? "<null>"}\nValue: ${req.value.slice(0, 240)}`,
          confirmKeyword: req.topic,
          onConfirm: () => {
            void handleProduceMessage(req, token);
          },
        });
        return null;
      }
      notifyError(err, "发送 Kafka 消息失败");
      return null;
    }
  };

  const handleSelectGroup = async (groupId: string) => {
    if (!session) return;
    setSelectedGroupId(groupId);
    setLoadingGroupDetail(true);
    try {
      const detail = await getKafkaConsumerGroupDetail(session.sessionId, groupId);
      setGroupDetail(detail);
    } catch (err) {
      notifyError(err, `加载消费组 ${groupId} 详情失败`);
    } finally {
      setLoadingGroupDetail(false);
    }
  };

  const handleJumpBrowse = (topicName: string, partition?: number) => {
    setBrowseTopic(topicName);
    setBrowsePartition(partition);
    setActiveSubTab("MESSAGES");
    if (session) {
      void handleFetchMessages({
        topic: topicName,
        partition,
        mode: "LATEST",
        limit: 50,
      });
    }
  };

  const handleJumpProduce = (topicName: string) => {
    setProduceTopic(topicName);
    setActiveSubTab("PRODUCER");
  };

  const handleCopy = (text: string, label: string) => {
    void navigator.clipboard.writeText(text).then(
      () => notify({ tone: "success", title: `已复制 ${label}` }),
      () => notify({ tone: "error", title: `复制 ${label} 失败` }),
    );
  };

  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
      {/* 顶部连接控制与子视图切换栏 */}
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex items-center gap-2">
          <Radio className="h-4 w-4 text-blue-500" />
          <select
            value={selectedConnId}
            disabled={Boolean(session) || connecting}
            onChange={(e) => setSelectedConnId(e.target.value)}
            className="max-w-[230px] rounded-md border px-2 py-1 text-xs outline-none disabled:opacity-60"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            {kafkaConnections.length === 0 && <option value="">尚无 Kafka 连接配置</option>}
            {kafkaConnections.map((c) => (
              <option key={c.id} value={c.id}>
                [{c.environmentTag}] {c.name} ({c.host}:{c.port})
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={() => openConnectionModal({ defaultKind: "KAFKA" })}
            title="新建 Kafka 连接"
            className="rounded-md border p-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <Plus className="h-3.5 w-3.5" />
          </button>

          {!session ? (
            <button
              type="button"
              disabled={!selectedConnId || connecting}
              onClick={() => void handleConnect(selectedConnId)}
              className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {connecting ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Plug className="h-3.5 w-3.5" />}
              连接集群
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void handleDisconnect()}
              className="inline-flex items-center gap-1 rounded-md border border-rose-500/40 px-2.5 py-1 font-medium text-rose-500 hover:bg-rose-500/10"
            >
              <PlugZap className="h-3.5 w-3.5" />
              断开
            </button>
          )}

          {session && (
            <div className="flex items-center gap-1.5 text-[11px]">
              <span
                className={`rounded px-1.5 py-0.5 font-semibold ${
                  session.environmentTag === "PROD"
                    ? "bg-rose-500/15 text-rose-500"
                    : session.environmentTag === "STAGING"
                      ? "bg-amber-500/15 text-amber-600 dark:text-amber-300"
                      : "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                }`}
              >
                {session.environmentTag}
              </span>
              {session.readOnly && (
                <span className="rounded bg-slate-500/15 px-1.5 py-0.5 font-medium">只读</span>
              )}
              {session.viaSshTunnel && (
                <span className="rounded bg-blue-500/15 px-1.5 py-0.5 text-blue-500">SSH 隧道</span>
              )}
            </div>
          )}
        </div>

        {/* 5 大子页签导航 */}
        {session && (
          <div className="flex items-center gap-1">
            {(
              [
                { id: "OVERVIEW", label: "概览", icon: Activity },
                { id: "TOPICS", label: "Topics", icon: Layers },
                { id: "MESSAGES", label: "消息浏览", icon: MessageSquareText },
                { id: "PRODUCER", label: "发送消息", icon: Send },
                { id: "GROUPS", label: "消费组", icon: Users },
              ] as Array<{ id: KafkaSubTab; label: string; icon: typeof Activity }>
            ).map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
                onClick={() => setActiveSubTab(id)}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-xs font-medium transition ${
                  activeSubTab === id
                    ? "bg-blue-500/15 text-blue-600 dark:text-blue-300"
                    : "opacity-70 hover:opacity-100"
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                {label}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* PROD 环境警示横幅 */}
      {session?.environmentTag === "PROD" && (
        <div className="flex items-center gap-2 border-b border-rose-500/30 bg-rose-500/10 px-3 py-1 text-[11px] font-medium text-rose-600 dark:text-rose-300">
          <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
          <span>
            当前处于生产环境（PROD）Kafka 集群：创建/删除 Topic 与发送消息将触发二次安全确认护栏。
          </span>
        </div>
      )}

      {/* SASL 认证失败临时密码重试条 */}
      {authPrompt && !session && (
        <div
          className="flex flex-wrap items-center gap-2 border-b border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs"
        >
          <KeyRound className="h-4 w-4 shrink-0 text-amber-500" />
          <span className="text-amber-700 dark:text-amber-300">{authPrompt}</span>
          <input
            type="password"
            value={oneTimeSecret}
            onChange={(e) => setOneTimeSecret(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && oneTimeSecret) {
                void handleConnect(selectedConnId, oneTimeSecret);
              }
            }}
            placeholder="输入本次临时 SASL 密码（不落盘）"
            className="w-56 rounded border px-2 py-1 text-xs outline-none"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          />
          <button
            type="button"
            disabled={!oneTimeSecret || connecting}
            onClick={() => void handleConnect(selectedConnId, oneTimeSecret)}
            className="rounded bg-blue-600 px-2.5 py-1 text-xs font-medium text-white hover:bg-blue-500 disabled:opacity-40"
          >
            重试认证
          </button>
        </div>
      )}

      {/* 主体内容区 */}
      {!session ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center">
          <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-blue-500/10 text-blue-500">
            <Radio className="h-6 w-6" />
          </div>
          <div className="text-sm font-semibold">Kafka 可视化客户端</div>
          <p className="max-w-md text-xs leading-relaxed" style={{ color: "var(--wa-text-muted)" }}>
            基于纯 Rust 异步 Kafka 二进制协议引擎（零 `librdkafka` 依赖），支持 PLAINTEXT / TLS /
            SASL（PLAIN、SCRAM-SHA-256/512）与经 SSH 隧道自动转发内网 Broker。查看集群健康、Topic
            分区水位、多模式消息浏览与消费组 Lag 积压。
          </p>
          <div className="flex items-center gap-2">
            {kafkaConnections.length === 0 ? (
              <button
                type="button"
                onClick={() => openConnectionModal({ defaultKind: "KAFKA" })}
                className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-4 py-2 text-xs font-semibold text-white hover:bg-blue-500"
              >
                <Plus className="h-4 w-4" />
                新建 Kafka 连接
              </button>
            ) : (
              <button
                type="button"
                disabled={!selectedConnId || connecting}
                onClick={() => void handleConnect(selectedConnId)}
                className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-4 py-2 text-xs font-semibold text-white hover:bg-blue-500 disabled:opacity-40"
              >
                {connecting ? <Loader2 className="h-4 w-4 animate-spin" /> : <Plug className="h-4 w-4" />}
                立即连接
              </button>
            )}
          </div>
        </div>
      ) : activeSubTab === "OVERVIEW" ? (
        <KafkaOverviewPane
          overview={overview}
          loading={loadingOverview}
          onRefresh={() => void refreshOverview(session.sessionId)}
          editorFontSize={settings.editorFontSize}
        />
      ) : activeSubTab === "TOPICS" ? (
        <KafkaTopicsPane
          topics={topics}
          loadingList={loadingTopics}
          includeInternal={includeInternal}
          onToggleInternal={(next) => {
            setIncludeInternal(next);
            void refreshTopics(session.sessionId, next);
          }}
          onRefreshList={() => void refreshTopics(session.sessionId, includeInternal)}
          selectedTopic={selectedTopic}
          topicDetail={topicDetail}
          loadingDetail={loadingTopicDetail}
          onSelectTopic={(name) => void handleSelectTopic(name)}
          onCreateTopic={(input) => handleCreateTopic(input)}
          onDeleteTopic={(name) => handleDeleteTopic(name)}
          onBrowseTopic={handleJumpBrowse}
          onProduceToTopic={handleJumpProduce}
          readOnly={session.readOnly}
          editorFontSize={settings.editorFontSize}
        />
      ) : activeSubTab === "MESSAGES" ? (
        <KafkaMessagesPane
          topics={topics}
          topic={browseTopic}
          partition={browsePartition}
          onChangeTopic={setBrowseTopic}
          onChangePartition={setBrowsePartition}
          result={fetchResult}
          loading={fetchingMessages}
          onFetch={handleFetchMessages}
          onOpenInJsonTool={(content) => loadSnippetIntoWorkspace("JSON", content)}
          onCopy={handleCopy}
          editorFontSize={settings.editorFontSize}
        />
      ) : activeSubTab === "PRODUCER" ? (
        <KafkaProducerPane
          topics={topics}
          topic={produceTopic}
          onChangeTopic={setProduceTopic}
          onProduce={(req) => handleProduceMessage(req)}
          onBrowseResult={(t, p) => handleJumpBrowse(t, p)}
          readOnly={session.readOnly}
          editorFontSize={settings.editorFontSize}
        />
      ) : (
        <KafkaConsumerGroupsPane
          groups={groups}
          loadingList={loadingGroups}
          onRefreshList={() => void refreshGroups(session.sessionId)}
          selectedGroupId={selectedGroupId}
          groupDetail={groupDetail}
          loadingDetail={loadingGroupDetail}
          onSelectGroup={(gid) => void handleSelectGroup(gid)}
          onBrowseTopic={handleJumpBrowse}
          editorFontSize={settings.editorFontSize}
        />
      )}
    </div>
  );
}
