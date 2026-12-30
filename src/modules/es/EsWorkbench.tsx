import { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  Database,
  Eye,
  KeyRound,
  Loader2,
  Lock,
  Plug,
  Plus,
  SearchCode,
  ShieldAlert,
  Terminal,
  Unplug,
  X,
} from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { normalizeIpcError } from "@/lib/ipc/client";
import type { QueryHistoryItem } from "@/lib/ipc/db";
import {
  closeEsSession,
  executeEsRest,
  getEsClusterOverview,
  getEsIndexDetail,
  listEsHistory,
  listEsIndices,
  openEsSession,
  runEsIndexAction,
  type EsClusterOverview,
  type EsIndexAction,
  type EsIndexDetail,
  type EsIndexSummary,
  type EsRestResponse,
  type EsSessionInfo,
} from "@/lib/ipc/es";
import { useAppStore } from "@/stores/useAppStore";
import { EsDataBrowserPane } from "./EsDataBrowserPane";
import { EsIndicesPane } from "./EsIndicesPane";
import { EsOverviewPane } from "./EsOverviewPane";
import { EsRestConsolePane } from "./EsRestConsolePane";

interface EsWorkbenchProps {
  tabId: string;
  initialConnectionId?: string;
}

type EsSubView = "OVERVIEW" | "INDICES" | "DATA" | "REST";

/**
 * 类 Chrome `es-client` 的 Elasticsearch 可视化客户端与 REST/DSL 控制台。
 */
export function EsWorkbench({ tabId, initialConnectionId }: EsWorkbenchProps) {
  const settings = useAppStore((s) => s.settings);
  const connections = useAppStore((s) => s.connections);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const registerTabSession = useAppStore((s) => s.registerTabSession);
  const unregisterTabSession = useAppStore((s) => s.unregisterTabSession);
  const requestSafetyConfirm = useAppStore((s) => s.requestSafetyConfirm);
  const upsertSnippet = useAppStore((s) => s.upsertSnippet);
  const loadSnippetIntoWorkspace = useAppStore((s) => s.loadSnippetIntoWorkspace);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const esConnections = connections.filter((c) => c.kind === "ELASTICSEARCH");
  const [selectedConnId, setSelectedConnId] = useState<string>(
    initialConnectionId ?? esConnections[0]?.id ?? "",
  );
  const [session, setSession] = useState<EsSessionInfo | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [oneTimePromptOpen, setOneTimePromptOpen] = useState(false);
  const [oneTimeSecret, setOneTimeSecret] = useState("");

  const [subView, setSubView] = useState<EsSubView>("INDICES");
  const [overview, setOverview] = useState<EsClusterOverview | null>(null);
  const [loadingOverview, setLoadingOverview] = useState(false);
  const [indices, setIndices] = useState<EsIndexSummary[]>([]);
  const [loadingIndices, setLoadingIndices] = useState(false);

  const [selectedDetail, setSelectedDetail] = useState<EsIndexDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);

  // 数据浏览状态
  const [browserIndex, setBrowserIndex] = useState("");
  const [browserFields, setBrowserFields] = useState<EsIndexDetail["fields"]>([]);
  const [browserLoading, setBrowserLoading] = useState(false);
  const [browserResp, setBrowserResp] = useState<EsRestResponse | null>(null);

  // REST / DSL 控制台状态
  const [restMethod, setRestMethod] = useState("POST");
  const [restPath, setRestPath] = useState("/_search");
  const [restBody, setRestBody] = useState(
    JSON.stringify({ from: 0, size: 20, query: { match_all: {} } }, null, 2),
  );
  const [restRunning, setRestRunning] = useState(false);
  const [restResp, setRestResp] = useState<EsRestResponse | null>(null);
  const [restError, setRestError] = useState<string | null>(null);
  const [history, setHistory] = useState<QueryHistoryItem[]>([]);

  const activeSessionIdRef = useRef<string | null>(null);

  const selectedConn = esConnections.find((c) => c.id === selectedConnId);
  const isProd = (session?.environmentTag ?? selectedConn?.environmentTag) === "PROD";
  const isReadOnly = session?.readOnly ?? selectedConn?.readOnly ?? false;

  const loadOverview = useCallback(
    async (sid: string) => {
      setLoadingOverview(true);
      try {
        setOverview(await getEsClusterOverview(sid));
      } catch (err) {
        notifyError(err, "加载集群概览失败");
      } finally {
        setLoadingOverview(false);
      }
    },
    [notifyError],
  );

  const loadIndices = useCallback(
    async (sid: string) => {
      setLoadingIndices(true);
      try {
        const list = await listEsIndices(sid);
        setIndices(list);
      } catch (err) {
        notifyError(err, "加载索引列表失败");
      } finally {
        setLoadingIndices(false);
      }
    },
    [notifyError],
  );

  const refreshHistory = useCallback(async () => {
    try {
      const items = await listEsHistory({
        connectionId: session?.connectionId || selectedConnId || undefined,
        limit: 80,
      });
      setHistory(items);
    } catch {
      // 忽略历史读取失败
    }
  }, [session?.connectionId, selectedConnId]);

  const handleDisconnect = useCallback(async () => {
    const sid = activeSessionIdRef.current;
    if (!sid) return;
    activeSessionIdRef.current = null;
    unregisterTabSession(tabId);
    setSession(null);
    setOverview(null);
    setIndices([]);
    setSelectedDetail(null);
    setBrowserResp(null);
    setRestResp(null);
    await closeEsSession(sid);
    notify({ tone: "info", title: "已断开 Elasticsearch 连接" });
  }, [tabId, unregisterTabSession, notify]);

  const handleConnect = useCallback(
    async (secretOverride?: string) => {
      if (!selectedConnId) {
        notify({ tone: "warning", title: "请先选择一个 Elasticsearch 连接" });
        return;
      }
      if (activeSessionIdRef.current) {
        await handleDisconnect();
      }
      setConnecting(true);
      try {
        const info = await openEsSession(selectedConnId, secretOverride);
        activeSessionIdRef.current = info.sessionId;
        registerTabSession(tabId, "ELASTICSEARCH", info.sessionId, {
          label: info.connectionName,
          environmentTag: info.environmentTag,
        });
        setSession(info);
        setOneTimePromptOpen(false);
        setOneTimeSecret("");
        notify({
          tone: "success",
          title: `已连接 ${info.clusterName}`,
          detail: `${info.distribution} ${info.serverVersion}${info.viaSshTunnel ? " · 经 SSH 隧道" : ""}`,
        });
        void Promise.all([loadOverview(info.sessionId), loadIndices(info.sessionId)]);
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_ES_AUTH_FAILED") {
          setOneTimePromptOpen(true);
        }
        notifyError(normalized, "Elasticsearch 连接失败");
      } finally {
        setConnecting(false);
      }
    },
    [
      selectedConnId,
      handleDisconnect,
      registerTabSession,
      tabId,
      notify,
      notifyError,
      loadOverview,
      loadIndices,
    ],
  );

  useEffect(() => {
    if (initialConnectionId) {
      setSelectedConnId(initialConnectionId);
      void handleConnect();
    }
    return () => {
      const sid = activeSessionIdRef.current;
      if (sid) {
        void closeEsSession(sid).catch(() => {});
        activeSessionIdRef.current = null;
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSelectIndexDetail = async (index: string) => {
    if (!session) return;
    setLoadingDetail(true);
    try {
      const detail = await getEsIndexDetail(session.sessionId, index);
      setSelectedDetail(detail);
    } catch (err) {
      notifyError(err, `加载索引 ${index} 详情失败`);
    } finally {
      setLoadingDetail(false);
    }
  };

  const handleRunBrowserSearch = useCallback(
    async (index: string, dslJson: string) => {
      if (!session || !index) return;
      setBrowserLoading(true);
      try {
        const res = await executeEsRest({
          sessionId: session.sessionId,
          method: "POST",
          path: `/${encodeURIComponent(index)}/_search`,
          body: dslJson,
          recordHistory: false,
        });
        setBrowserResp(res);
      } catch (err) {
        notifyError(err, `查询索引 ${index} 数据失败`);
      } finally {
        setBrowserLoading(false);
      }
    },
    [session, notifyError],
  );

  const handleSelectBrowserIndex = useCallback(
    async (index: string) => {
      setBrowserIndex(index);
      if (!session || !index) {
        setBrowserFields([]);
        return;
      }
      try {
        const detail = await getEsIndexDetail(session.sessionId, index);
        setBrowserFields(detail.fields);
      } catch {
        setBrowserFields([]);
      }
    },
    [session],
  );

  const handleBrowseFromIndices = (index: string) => {
    setSubView("DATA");
    void handleSelectBrowserIndex(index);
    const defaultDsl = JSON.stringify(
      { from: 0, size: 50, track_total_hits: true, query: { match_all: {} } },
      null,
      2,
    );
    void handleRunBrowserSearch(index, defaultDsl);
  };

  const handleIndexAction = useCallback(
    async (index: string, action: EsIndexAction, confirmToken?: string) => {
      if (!session) return;
      try {
        const res = await runEsIndexAction({
          sessionId: session.sessionId,
          index,
          action,
          confirmToken,
        });
        if (!res.ok) {
          notify({
            tone: "warning",
            title: `索引操作返回 HTTP ${res.status}`,
            detail: res.body.slice(0, 180),
          });
        } else {
          notify({ tone: "success", title: `索引 ${index} 已执行 ${action}` });
        }
        if (action === "DELETE" && selectedDetail?.index === index) {
          setSelectedDetail(null);
        }
        await loadIndices(session.sessionId);
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_ES_SAFETY_BLOCKED") {
          const d = normalized.details ?? {};
          const token = typeof d.confirmToken === "string" ? d.confirmToken : undefined;
          requestSafetyConfirm({
            title: "生产 Elasticsearch 高危操作二次确认",
            environmentTag: session.environmentTag,
            statementType: String(d.statementType ?? `${action} ${index}`),
            reason: normalized.message,
            statementPreview: `${action} /${index}`,
            confirmKeyword: "CONFIRM",
            onConfirm: () => {
              void handleIndexAction(index, action, token);
            },
          });
          return;
        }
        notifyError(normalized, `执行索引 ${action} 失败`);
      }
    },
    [session, selectedDetail?.index, notify, notifyError, requestSafetyConfirm, loadIndices],
  );

  const handleExecuteRest = useCallback(
    async (
      overrides?: { method: string; path: string; body?: string; recordHistory?: boolean },
      confirmToken?: string,
      onSuccess?: (res: EsRestResponse) => void,
    ) => {
      if (!session) return;
      const m = overrides?.method ?? restMethod;
      const p = overrides?.path ?? restPath;
      const b = overrides?.body ?? restBody;
      const isMainRest = !overrides;

      if (isMainRest) {
        setRestRunning(true);
        setRestError(null);
      }
      try {
        const res = await executeEsRest({
          sessionId: session.sessionId,
          method: m,
          path: p,
          body: b,
          confirmToken,
          recordHistory: overrides?.recordHistory ?? true,
        });
        if (isMainRest) {
          setRestResp(res);
          void refreshHistory();
        }
        onSuccess?.(res);
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_ES_SAFETY_BLOCKED") {
          const d = normalized.details ?? {};
          const token = typeof d.confirmToken === "string" ? d.confirmToken : undefined;
          requestSafetyConfirm({
            title: "生产 Elasticsearch 高危请求二次确认",
            environmentTag: session.environmentTag,
            statementType: String(d.statementType ?? `${m} ${p}`),
            reason: normalized.message,
            statementPreview: b?.trim() ? `${m} ${p}\n${b}` : `${m} ${p}`,
            confirmKeyword: "CONFIRM",
            onConfirm: () => {
              void handleExecuteRest(overrides, token, onSuccess);
            },
          });
          return;
        }
        if (isMainRest) {
          setRestError(`${normalized.code}: ${normalized.message}`);
        }
        notifyError(normalized, "Elasticsearch 请求执行失败");
      } finally {
        if (isMainRest) {
          setRestRunning(false);
        }
      }
    },
    [session, restMethod, restPath, restBody, refreshHistory, requestSafetyConfirm, notifyError],
  );

  const handleCreateIndex = async (indexName: string, bodyJson: string) => {
    if (!session) return;
    await handleExecuteRest(
      { method: "PUT", path: `/${encodeURIComponent(indexName)}`, body: bodyJson },
      undefined,
      (res) => {
        if (res.ok) {
          notify({ tone: "success", title: `索引 ${indexName} 创建成功` });
          void loadIndices(session.sessionId);
        } else {
          notify({
            tone: "error",
            title: `创建索引失败（HTTP ${res.status}）`,
            detail: res.body.slice(0, 200),
          });
        }
      },
    );
  };

  const handleDeleteDoc = async (index: string, docId: string) => {
    if (!session) return;
    await handleExecuteRest(
      {
        method: "DELETE",
        path: `/${encodeURIComponent(index)}/_doc/${encodeURIComponent(docId)}?refresh=true`,
      },
      undefined,
      (res) => {
        if (res.ok) {
          notify({ tone: "success", title: `已删除文档 ${docId}` });
          void handleRunBrowserSearch(
            browserIndex || index,
            JSON.stringify({ from: 0, size: 50, track_total_hits: true, query: { match_all: {} } }),
          );
        } else {
          notify({
            tone: "error",
            title: `删除文档失败（HTTP ${res.status}）`,
            detail: res.body.slice(0, 180),
          });
        }
      },
    );
  };

  const handleSaveRestSnippet = async () => {
    const content = restBody.trim() ? `${restMethod} ${restPath}\n${restBody}` : `${restMethod} ${restPath}`;
    try {
      await upsertSnippet({
        module: "ELASTICSEARCH",
        title: `${restMethod} ${restPath}`.slice(0, 48),
        content,
        tags: ["es", restMethod.toLowerCase()],
      });
    } catch (err) {
      notifyError(err, "保存 ES 片段失败");
    }
  };

  return (
    <main
      className="flex min-w-0 flex-1 flex-col overflow-hidden"
      style={{ backgroundColor: "var(--wa-bg)" }}
    >
      {isProd && (
        <div className="flex shrink-0 items-center justify-between border-b border-rose-500/40 bg-rose-500/15 px-3 py-1 text-xs text-rose-700 dark:text-rose-200">
          <div className="flex items-center gap-2">
            <ShieldAlert className="h-3.5 w-3.5 text-rose-500" />
            <span>
              当前为 <strong>PROD 生产 Elasticsearch</strong>，DELETE / _close / _delete_by_query / _bulk / _settings 变更均受二次确认护栏保护
            </span>
          </div>
          {isReadOnly && (
            <span className="inline-flex items-center gap-1 rounded bg-rose-500/20 px-1.5 py-0.5 text-[10px] font-semibold">
              <Lock className="h-2.5 w-2.5" />
              只读保护
            </span>
          )}
        </div>
      )}

      {/* 顶部连接控制与 es-client 风格四子页切换栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={selectedConnId}
            disabled={!!session || connecting}
            onChange={(e) => setSelectedConnId(e.target.value)}
            className="max-w-[230px] rounded-md border px-2 py-1 text-xs outline-none disabled:opacity-60"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            <option value="">选择 Elasticsearch 连接...</option>
            {esConnections.map((c) => (
              <option key={c.id} value={c.id}>
                [{c.environmentTag}] {c.name} ({c.host}:{c.port})
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={() => openConnectionModal({ defaultKind: "ELASTICSEARCH" })}
            className="inline-flex items-center rounded-md border px-2 py-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
            title="新建 Elasticsearch 连接"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>

          {session ? (
            <button
              type="button"
              onClick={() => void handleDisconnect()}
              className="inline-flex items-center gap-1 rounded-md bg-rose-600 px-2.5 py-1 font-medium text-white hover:bg-rose-500"
            >
              <Unplug className="h-3.5 w-3.5" />
              断开
            </button>
          ) : (
            <button
              type="button"
              disabled={connecting || !selectedConnId}
              onClick={() => void handleConnect()}
              className="inline-flex items-center gap-1 rounded-md bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {connecting ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Plug className="h-3.5 w-3.5" />}
              连接
            </button>
          )}

          {session && (
            <>
              <EnvironmentBadge tag={session.environmentTag} />
              {session.viaSshTunnel && (
                <span className="rounded bg-blue-500/15 px-1.5 py-0.5 text-[10px] font-medium text-blue-600 dark:text-blue-300">
                  SSH 隧道
                </span>
              )}
              {session.readOnly && (
                <span className="inline-flex items-center gap-0.5 rounded bg-slate-500/15 px-1.5 py-0.5 text-[10px]">
                  <Lock className="h-2.5 w-2.5" />
                  只读
                </span>
              )}
              <span className="font-mono-code text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                v{session.serverVersion}
              </span>
            </>
          )}
        </div>

        {/* 右侧 es-client 风格四视图切换 */}
        {session && (
          <div className="flex items-center gap-1">
            {(
              [
                ["OVERVIEW", "概览", Activity],
                ["INDICES", `索引 (${indices.length})`, Database],
                ["DATA", "数据浏览", Eye],
                ["REST", "REST 控制台", Terminal],
              ] as [EsSubView, string, typeof Activity][]
            ).map(([key, label, Icon]) => (
              <button
                key={key}
                type="button"
                onClick={() => setSubView(key)}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 font-medium transition ${
                  subView === key
                    ? "bg-blue-600 text-white"
                    : "opacity-80 hover:bg-black/5 hover:opacity-100 dark:hover:bg-white/10"
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                {label}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* 认证失败临时密码/API Key 条 */}
      {oneTimePromptOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b bg-amber-500/10 px-3 py-2 text-xs"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <KeyRound className="h-3.5 w-3.5 text-amber-500" />
          <span>临时输入 ES 密码 / API Key（不落盘）：</span>
          <input
            type="password"
            value={oneTimeSecret}
            onChange={(e) => setOneTimeSecret(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleConnect(oneTimeSecret);
            }}
            placeholder="输入后回车重连"
            className="w-56 rounded border px-2 py-1 outline-none"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          />
          <button
            type="button"
            onClick={() => void handleConnect(oneTimeSecret)}
            className="rounded bg-blue-600 px-2.5 py-1 font-medium text-white"
          >
            重连
          </button>
          <button
            type="button"
            onClick={() => setOneTimePromptOpen(false)}
            className="ml-auto rounded p-1 opacity-70 hover:opacity-100"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* 主工作区内容 */}
      {!session ? (
        <div
          className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center text-xs"
          style={{ color: "var(--wa-text-muted)" }}
        >
          <SearchCode className="h-10 w-10 text-blue-500 opacity-60" />
          <div className="text-sm font-semibold" style={{ color: "var(--wa-text)" }}>
            Elasticsearch 可视化控制台（类 es-client）
          </div>
          <p className="max-w-md leading-relaxed">
            支持 HTTP/HTTPS 与 SSH 隧道穿透访问内网 ES / OpenSearch 集群，提供集群概览、索引管理（Mapping/Settings/别名）、可视化数据浏览与 REST/DSL 控制台。
          </p>
          <button
            type="button"
            onClick={() => openConnectionModal({ defaultKind: "ELASTICSEARCH" })}
            className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-blue-500"
          >
            <Plus className="h-3.5 w-3.5" />
            新建 Elasticsearch 连接
          </button>
        </div>
      ) : subView === "OVERVIEW" ? (
        <EsOverviewPane
          session={session}
          overview={overview}
          loading={loadingOverview}
          onRefresh={() => void loadOverview(session.sessionId)}
        />
      ) : subView === "INDICES" ? (
        <EsIndicesPane
          indices={indices}
          loading={loadingIndices}
          readOnly={isReadOnly}
          fontSize={settings.editorFontSize}
          selectedDetail={selectedDetail}
          loadingDetail={loadingDetail}
          onRefresh={() => void loadIndices(session.sessionId)}
          onSelectIndexDetail={(idx) => void handleSelectIndexDetail(idx)}
          onBrowseIndex={handleBrowseFromIndices}
          onOpenIndexInRest={(idx) => {
            setRestMethod("POST");
            setRestPath(`/${encodeURIComponent(idx)}/_search`);
            setRestBody(JSON.stringify({ from: 0, size: 20, query: { match_all: {} } }, null, 2));
            setSubView("REST");
          }}
          onIndexAction={(idx, action) => handleIndexAction(idx, action)}
          onCreateIndex={handleCreateIndex}
          onOpenJsonInStudio={(raw) => loadSnippetIntoWorkspace("JSON", raw)}
        />
      ) : subView === "DATA" ? (
        <EsDataBrowserPane
          indices={indices}
          selectedIndex={browserIndex}
          onSelectIndex={(idx) => void handleSelectBrowserIndex(idx)}
          fields={browserFields}
          readOnly={isReadOnly}
          fontSize={settings.editorFontSize}
          loading={browserLoading}
          response={browserResp}
          onRunSearch={handleRunBrowserSearch}
          onDeleteDoc={handleDeleteDoc}
          onOpenDslInRest={(idx, dsl) => {
            setRestMethod("POST");
            setRestPath(`/${encodeURIComponent(idx)}/_search`);
            setRestBody(dsl);
            setSubView("REST");
          }}
          onOpenJsonInStudio={(raw) => loadSnippetIntoWorkspace("JSON", raw)}
        />
      ) : (
        <EsRestConsolePane
          method={restMethod}
          onChangeMethod={setRestMethod}
          path={restPath}
          onChangePath={setRestPath}
          body={restBody}
          onChangeBody={setRestBody}
          running={restRunning}
          response={restResp}
          errorText={restError}
          history={history}
          fontSize={settings.editorFontSize}
          onExecute={() => void handleExecuteRest()}
          onSaveSnippet={() => void handleSaveRestSnippet()}
          onRefreshHistory={() => void refreshHistory()}
          onOpenJsonInStudio={(raw) => loadSnippetIntoWorkspace("JSON", raw)}
        />
      )}
    </main>
  );
}
