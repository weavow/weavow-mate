import { useCallback, useEffect, useRef, useState } from "react";
import {
  BookmarkPlus,
  Database,
  FileCode2,
  History,
  KeyRound,
  Loader2,
  Lock,
  Play,
  Plug,
  Plus,
  ShieldAlert,
  Square,
  Table2,
  Unplug,
  X,
} from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { normalizeIpcError, pickSaveFilePath } from "@/lib/ipc/client";
import {
  cancelDbQuery,
  closeDbSession,
  executeDbQuery,
  exportDbResult,
  listDbHistory,
  listDbMetadata,
  openDbSession,
  type DbExportFormat,
  type DbMetadataNode,
  type DbQueryResult,
  type DbSessionInfo,
  type QueryHistoryItem,
} from "@/lib/ipc/db";
import { useAppStore } from "@/stores/useAppStore";
import { MetadataTreePane } from "./MetadataTreePane";
import { ResultVirtualGrid } from "./ResultVirtualGrid";
import { SqlCodeEditor } from "./SqlCodeEditor";

interface DatabaseWorkbenchProps {
  tabId: string;
  initialConnectionId?: string;
}

type BottomTab = "RESULT" | "DDL" | "HISTORY";

/**
 * 关系型数据库客户端工作台（MySQL / MariaDB & PostgreSQL）。
 *
 * 完整支持 SSH 隧道穿透、对象元数据树懒加载、CodeMirror 6 SQL 编辑器、
 * 虚拟结果网格、CSV/JSON/SQL 导出、只读与 `PROD` 二次确认护栏及脱敏历史查询。
 */
export function DatabaseWorkbench({ tabId, initialConnectionId }: DatabaseWorkbenchProps) {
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

  const dbConnections = connections.filter(
    (c) => c.kind === "MYSQL" || c.kind === "POSTGRESQL",
  );
  const [selectedConnId, setSelectedConnId] = useState<string>(
    initialConnectionId ?? dbConnections[0]?.id ?? "",
  );
  const [session, setSession] = useState<DbSessionInfo | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [oneTimePromptOpen, setOneTimePromptOpen] = useState(false);
  const [oneTimeSecret, setOneTimeSecret] = useState("");

  const [activeDatabase, setActiveDatabase] = useState<string>("");
  const [databases, setDatabases] = useState<string[]>([]);
  const [schemaMap, setSchemaMap] = useState<Record<string, string[]>>({});

  const [sqlText, setSqlText] = useState<string>("SELECT 1 AS ping;");
  const [rowLimit, setRowLimit] = useState<number>(settings.dbDefaultRowLimit);
  const [running, setRunning] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [queryResult, setQueryResult] = useState<DbQueryResult | null>(null);
  const [queryError, setQueryError] = useState<string | null>(null);

  const [bottomTab, setBottomTab] = useState<BottomTab>("RESULT");
  const [ddlInfo, setDdlInfo] = useState<{
    title: string;
    ddl: string;
    columns: DbMetadataNode[];
    indexes: DbMetadataNode[];
  } | null>(null);
  const [historyList, setHistoryList] = useState<QueryHistoryItem[]>([]);
  const [historyKeyword, setHistoryKeyword] = useState("");

  const activeSessionIdRef = useRef<string | null>(null);
  const activeQueryIdRef = useRef<string | null>(null);

  const selectedConn = dbConnections.find((c) => c.id === selectedConnId);
  const isProd = (session?.environmentTag ?? selectedConn?.environmentTag) === "PROD";
  const isReadOnly = session?.readOnly ?? selectedConn?.readOnly ?? false;
  const dialect = session?.kind ?? (selectedConn?.kind === "POSTGRESQL" ? "POSTGRESQL" : "MYSQL");

  const refreshHistory = useCallback(
    async (kw?: string) => {
      try {
        const items = await listDbHistory({
          connectionId: session?.connectionId || selectedConnId || undefined,
          keyword: kw ?? historyKeyword,
          limit: 80,
        });
        setHistoryList(items);
      } catch {
        // 历史查询失败不打断主流程
      }
    },
    [session?.connectionId, selectedConnId, historyKeyword],
  );

  const handleDisconnect = useCallback(async () => {
    const sid = activeSessionIdRef.current;
    if (!sid) return;
    activeSessionIdRef.current = null;
    unregisterTabSession(tabId);
    setSession(null);
    setDatabases([]);
    setActiveDatabase("");
    await closeDbSession(sid);
    notify({ tone: "info", title: "已断开数据库连接" });
  }, [tabId, unregisterTabSession, notify]);

  const handleConnect = useCallback(
    async (secretOverride?: string) => {
      if (!selectedConnId) {
        notify({ tone: "warning", title: "请先选择一个 MySQL 或 PostgreSQL 连接" });
        return;
      }
      if (activeSessionIdRef.current) {
        await handleDisconnect();
      }
      setConnecting(true);
      setQueryError(null);
      try {
        const info = await openDbSession(selectedConnId, secretOverride);
        activeSessionIdRef.current = info.sessionId;
        registerTabSession(tabId, "DATABASE", info.sessionId, {
          label: info.connectionName,
          environmentTag: info.environmentTag,
        });
        setSession(info);
        setActiveDatabase(info.currentDatabase ?? "");
        setOneTimePromptOpen(false);
        setOneTimeSecret("");
        notify({
          tone: "success",
          title: `已连接 ${info.connectionName}`,
          detail: `${info.serverVersion}${info.viaSshTunnel ? " · 经 SSH 隧道" : ""}`,
        });

        try {
          const dbs = await listDbMetadata(info.sessionId, "DATABASES");
          setDatabases(dbs.map((d) => d.name));
          if (!info.currentDatabase && dbs[0]) {
            setActiveDatabase(dbs[0].name);
          }
        } catch {
          // 某些受限账号无 SHOW DATABASES 权限时不阻断主连接
        }
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_DB_AUTH_FAILED") {
          setOneTimePromptOpen(true);
        }
        notifyError(normalized, "数据库连接失败");
      } finally {
        setConnecting(false);
      }
    },
    [selectedConnId, handleDisconnect, registerTabSession, tabId, notify, notifyError],
  );

  // 侧栏点击新建数据库标签时自动发起连接
  useEffect(() => {
    if (initialConnectionId) {
      setSelectedConnId(initialConnectionId);
      void handleConnect();
    }
    return () => {
      const sid = activeSessionIdRef.current;
      if (sid) {
        void closeDbSession(sid).catch(() => {});
        activeSessionIdRef.current = null;
      }
    };
    // 仅在首次挂载时执行
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSchemaCompletionUpdate = useCallback((patch: Record<string, string[]>) => {
    setSchemaMap((prev) => ({ ...prev, ...patch }));
  }, []);

  const runSql = useCallback(
    async (sqlToRun: string, dbOverride?: string, confirmToken?: string) => {
      if (!session) {
        notify({ tone: "warning", title: "请先连接数据库" });
        return;
      }
      const trimmed = sqlToRun.trim();
      if (!trimmed) {
        notify({ tone: "warning", title: "SQL 语句不能为空" });
        return;
      }
      setRunning(true);
      setQueryError(null);
      setBottomTab("RESULT");
      try {
        const res = await executeDbQuery({
          sessionId: session.sessionId,
          database: dbOverride ?? (activeDatabase || undefined),
          sql: trimmed,
          limit: rowLimit,
          confirmToken,
        });
        activeQueryIdRef.current = res.queryId;
        setQueryResult(res);
        void refreshHistory();
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_DB_SAFETY_BLOCKED") {
          const details = normalized.details ?? {};
          const token = typeof details.confirmToken === "string" ? details.confirmToken : undefined;
          const stmtType = String(details.statementType ?? "DANGEROUS SQL");
          requestSafetyConfirm({
            title: "生产数据库高危语句二次确认",
            environmentTag: session.environmentTag,
            statementType: stmtType,
            reason: normalized.message,
            statementPreview: trimmed,
            confirmKeyword: "CONFIRM",
            onConfirm: () => {
              void runSql(trimmed, dbOverride, token);
            },
          });
          return;
        }
        setQueryError(`${normalized.code}: ${normalized.message}`);
        notifyError(normalized, "SQL 执行失败");
        void refreshHistory();
      } finally {
        setRunning(false);
      }
    },
    [session, activeDatabase, rowLimit, notify, notifyError, requestSafetyConfirm, refreshHistory],
  );

  const handleCancelQuery = async () => {
    if (!session || !activeQueryIdRef.current) return;
    try {
      await cancelDbQuery(session.sessionId, activeQueryIdRef.current);
      notify({ tone: "info", title: "已向服务端发送取消查询指令" });
    } catch (err) {
      notifyError(err, "取消查询失败");
    }
  };

  const handlePreviewTable = (db: string, schema: string | undefined, table: string) => {
    const qualified =
      dialect === "POSTGRESQL"
        ? `"${(schema ?? "public").replace(/"/g, '""')}"."${table.replace(/"/g, '""')}"`
        : `\`${db.replace(/`/g, "``")}\`.\`${table.replace(/`/g, "``")}\``;
    const previewSql = `SELECT * FROM ${qualified} LIMIT 100;`;
    setActiveDatabase(db);
    setSqlText(previewSql);
    void runSql(previewSql, db);
  };

  const handleInspectTableDdl = async (db: string, schema: string | undefined, table: string) => {
    if (!session) return;
    setBottomTab("DDL");
    try {
      const [ddlRes, cols, idxs] = await Promise.all([
        listDbMetadata(session.sessionId, "TABLE_DDL", { database: db, schema, table }),
        listDbMetadata(session.sessionId, "COLUMNS", { database: db, schema, table }),
        listDbMetadata(session.sessionId, "INDEXES", { database: db, schema, table }),
      ]);
      setDdlInfo({
        title: schema ? `${db}.${schema}.${table}` : `${db}.${table}`,
        ddl: ddlRes[0]?.ddl ?? "-- 服务端未返回建表 DDL",
        columns: cols,
        indexes: idxs,
      });
    } catch (err) {
      notifyError(err, "加载表结构与 DDL 失败");
    }
  };

  const handleExport = async (format: DbExportFormat) => {
    if (!session || !queryResult) return;
    const ext = format === "CSV" ? "csv" : format === "JSON" ? "json" : "sql";
    const targetPath = await pickSaveFilePath(`query-result.${ext}`, `${format} 文件`, [ext]);
    if (!targetPath) return;
    setExporting(true);
    try {
      const res = await exportDbResult({
        sessionId: session.sessionId,
        queryId: queryResult.queryId,
        format,
        targetPath,
      });
      notify({
        tone: "success",
        title: `已导出 ${res.rowsExported} 行（${format}）`,
        detail: res.filePath,
      });
    } catch (err) {
      notifyError(err, "导出查询结果失败");
    } finally {
      setExporting(false);
    }
  };

  const handleSaveSqlSnippet = async () => {
    const trimmed = sqlText.trim();
    if (!trimmed) return;
    const firstLine = trimmed.split("\n")[0]?.slice(0, 32) ?? "SQL 常用查询";
    try {
      await upsertSnippet({
        module: "DATABASE",
        title: firstLine,
        content: trimmed,
        tags: [dialect.toLowerCase()],
      });
    } catch (err) {
      notifyError(err, "保存 SQL 片段失败");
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
              当前为 <strong>PROD 生产数据库</strong>，DROP / TRUNCATE / ALTER 及无 WHERE 删改将强制触发二次确认护栏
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

      {/* 顶部连接控制栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={selectedConnId}
            disabled={!!session || connecting}
            onChange={(e) => setSelectedConnId(e.target.value)}
            className="max-w-[240px] rounded-md border px-2 py-1 text-xs outline-none disabled:opacity-60"
            style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
          >
            <option value="">选择 MySQL / PostgreSQL 连接...</option>
            {dbConnections.map((c) => (
              <option key={c.id} value={c.id}>
                [{c.kind === "MYSQL" ? "MySQL" : "PG"} · {c.environmentTag}] {c.name} ({c.host}:{c.port})
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={() => openConnectionModal({ defaultKind: "MYSQL" })}
            className="inline-flex items-center rounded-md border px-2 py-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
            title="新建数据库连接"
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
            </>
          )}
        </div>

        {/* 当前库选择器与服务端版本 */}
        <div className="flex items-center gap-2">
          {session && (
            <>
              <div className="flex items-center gap-1">
                <Database className="h-3.5 w-3.5 text-amber-500" />
                <select
                  value={activeDatabase}
                  onChange={(e) => setActiveDatabase(e.target.value)}
                  className="max-w-[180px] rounded border px-2 py-0.5 text-xs outline-none"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                >
                  {databases.length === 0 && activeDatabase && (
                    <option value={activeDatabase}>{activeDatabase}</option>
                  )}
                  {databases.map((db) => (
                    <option key={db} value={db}>
                      {db}
                    </option>
                  ))}
                </select>
              </div>
              <span
                className="font-mono-code max-w-[180px] truncate text-[11px]"
                style={{ color: "var(--wa-text-muted)" }}
                title={session.serverVersion}
              >
                {session.serverVersion}
              </span>
            </>
          )}
        </div>
      </div>

      {/* 认证失败时临时密码输入条 */}
      {oneTimePromptOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b bg-amber-500/10 px-3 py-2 text-xs"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <KeyRound className="h-3.5 w-3.5 text-amber-500" />
          <span>临时输入数据库密码（不落盘）：</span>
          <input
            type="password"
            value={oneTimeSecret}
            onChange={(e) => setOneTimeSecret(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleConnect(oneTimeSecret);
            }}
            placeholder="输入密码回车重连"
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

      {/* 主体两栏：左对象树 + 右 SQL 编辑器与结果工作区 */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <MetadataTreePane
          session={session}
          activeDatabase={activeDatabase}
          onSelectDatabase={setActiveDatabase}
          onPreviewTable={handlePreviewTable}
          onInspectTableDdl={(db, sch, tbl) => void handleInspectTableDdl(db, sch, tbl)}
          onSchemaCompletionUpdate={handleSchemaCompletionUpdate}
        />

        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          {/* SQL 编辑器工具条 */}
          <div
            className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 text-xs"
            style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
          >
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                disabled={!session || running}
                onClick={() => void runSql(sqlText)}
                className="inline-flex items-center gap-1 rounded-md bg-emerald-600 px-2.5 py-1 font-medium text-white hover:bg-emerald-500 disabled:opacity-40"
              >
                {running ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Play className="h-3.5 w-3.5" />}
                执行 (⌘↵)
              </button>
              {running && (
                <button
                  type="button"
                  onClick={() => void handleCancelQuery()}
                  className="inline-flex items-center gap-1 rounded-md bg-rose-600 px-2.5 py-1 font-medium text-white hover:bg-rose-500"
                >
                  <Square className="h-3 w-3" />
                  取消
                </button>
              )}
              <button
                type="button"
                onClick={() => void handleSaveSqlSnippet()}
                className="inline-flex items-center gap-1 rounded-md border px-2 py-1 hover:opacity-80"
                style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                title="保存当前 SQL 到常用片段"
              >
                <BookmarkPlus className="h-3.5 w-3.5" />
                存片段
              </button>
            </div>

            <div className="flex items-center gap-2 text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              <span>最大返回行：</span>
              <select
                value={rowLimit}
                onChange={(e) => setRowLimit(Number(e.target.value))}
                className="rounded border px-1.5 py-0.5 text-xs outline-none"
                style={{
                  backgroundColor: "var(--wa-surface)",
                  borderColor: "var(--wa-border)",
                  color: "var(--wa-text)",
                }}
              >
                <option value={200}>200</option>
                <option value={1000}>1,000</option>
                <option value={5000}>5,000</option>
                <option value={20000}>20,000</option>
              </select>
            </div>
          </div>

          {/* CodeMirror 6 SQL 编辑区 */}
          <div
            className="h-[38%] min-h-[140px] shrink-0 border-b"
            style={{ borderColor: "var(--wa-border)" }}
          >
            <SqlCodeEditor
              value={sqlText}
              onChange={setSqlText}
              dialect={dialect}
              schemaMap={schemaMap}
              themeMode={settings.theme}
              fontSize={settings.editorFontSize}
              fontFamily={settings.editorFontFamily}
              onExecute={(text) => void runSql(text)}
            />
          </div>

          {/* 下半区标签切换（查询结果 / 表结构 DDL / 执行历史） */}
          <div
            className="flex shrink-0 items-center gap-1 border-b px-2 py-1 text-xs"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            <button
              type="button"
              onClick={() => setBottomTab("RESULT")}
              className={`inline-flex items-center gap-1 rounded px-2.5 py-1 font-medium ${
                bottomTab === "RESULT" ? "bg-blue-600/15 text-blue-600 dark:text-blue-300" : "opacity-75 hover:opacity-100"
              }`}
            >
              <Table2 className="h-3.5 w-3.5" />
              查询结果
            </button>
            <button
              type="button"
              onClick={() => setBottomTab("DDL")}
              className={`inline-flex items-center gap-1 rounded px-2.5 py-1 font-medium ${
                bottomTab === "DDL" ? "bg-blue-600/15 text-blue-600 dark:text-blue-300" : "opacity-75 hover:opacity-100"
              }`}
            >
              <FileCode2 className="h-3.5 w-3.5" />
              表结构 / DDL
            </button>
            <button
              type="button"
              onClick={() => {
                setBottomTab("HISTORY");
                void refreshHistory();
              }}
              className={`inline-flex items-center gap-1 rounded px-2.5 py-1 font-medium ${
                bottomTab === "HISTORY" ? "bg-blue-600/15 text-blue-600 dark:text-blue-300" : "opacity-75 hover:opacity-100"
              }`}
            >
              <History className="h-3.5 w-3.5" />
              执行历史
            </button>
          </div>

          {/* 下半区内容体 */}
          <div className="min-h-0 flex-1 overflow-hidden">
            {bottomTab === "RESULT" ? (
              queryError ? (
                <div className="p-4">
                  <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-700 dark:text-rose-200">
                    <div className="font-semibold">SQL 执行错误</div>
                    <pre className="font-mono-code mt-1.5 whitespace-pre-wrap select-text">
                      {queryError}
                    </pre>
                  </div>
                </div>
              ) : (
                <ResultVirtualGrid
                  result={queryResult}
                  fontSize={settings.editorFontSize}
                  exporting={exporting}
                  onExport={(fmt) => void handleExport(fmt)}
                  onOpenJsonInStudio={(rawJson) => loadSnippetIntoWorkspace("JSON", rawJson)}
                />
              )
            ) : bottomTab === "DDL" ? (
              ddlInfo ? (
                <div className="h-full space-y-4 overflow-y-auto p-3 text-xs">
                  <div className="font-semibold">{ddlInfo.title}</div>
                  <div>
                    <div className="mb-1 text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                      建表 DDL
                    </div>
                    <pre
                      className="font-mono-code overflow-auto rounded-lg border p-3 select-text"
                      style={{
                        backgroundColor: "var(--wa-surface)",
                        borderColor: "var(--wa-border)",
                        fontSize: `${settings.editorFontSize}px`,
                      }}
                    >
                      {ddlInfo.ddl}
                    </pre>
                  </div>
                  {ddlInfo.indexes.length > 0 && (
                    <div>
                      <div className="mb-1 text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                        索引清单（{ddlInfo.indexes.length}）
                      </div>
                      <div className="space-y-1">
                        {ddlInfo.indexes.map((idx) => (
                          <div
                            key={idx.name}
                            className="font-mono-code rounded border px-2.5 py-1.5 text-xs"
                            style={{
                              backgroundColor: "var(--wa-surface)",
                              borderColor: "var(--wa-border)",
                            }}
                          >
                            <strong>{idx.name}</strong> · {idx.dataType} · {idx.extra}
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              ) : (
                <div
                  className="flex h-full items-center justify-center text-xs"
                  style={{ color: "var(--wa-text-muted)" }}
                >
                  在左侧元数据树点击任意表的「DDL」图标查看列、索引与建表语句
                </div>
              )
            ) : (
              <div className="flex h-full flex-col overflow-hidden">
                <div
                  className="flex shrink-0 items-center gap-2 border-b px-3 py-1.5"
                  style={{ borderColor: "var(--wa-border)" }}
                >
                  <input
                    value={historyKeyword}
                    onChange={(e) => {
                      setHistoryKeyword(e.target.value);
                      void refreshHistory(e.target.value);
                    }}
                    placeholder="检索脱敏 SQL 历史..."
                    className="w-64 rounded border px-2 py-0.5 text-xs outline-none"
                    style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
                  />
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto p-2">
                  {historyList.length === 0 ? (
                    <div
                      className="py-8 text-center text-xs"
                      style={{ color: "var(--wa-text-muted)" }}
                    >
                      暂无 SQL 执行历史
                    </div>
                  ) : (
                    <div className="space-y-1.5">
                      {historyList.map((item) => (
                        <div
                          key={item.id}
                          onClick={() => setSqlText(item.statement)}
                          className="cursor-pointer rounded-lg border px-3 py-2 text-xs hover:border-blue-500/40"
                          style={{
                            backgroundColor: "var(--wa-surface)",
                            borderColor: "var(--wa-border)",
                          }}
                        >
                          <div className="flex items-center justify-between gap-2 text-[11px]">
                            <div className="flex items-center gap-2">
                              <span
                                className={`rounded px-1.5 py-0.2 font-semibold ${
                                  item.status === "SUCCESS"
                                    ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                                    : "bg-rose-500/15 text-rose-600 dark:text-rose-300"
                                }`}
                              >
                                {item.status}
                              </span>
                              {item.databaseName && (
                                <span style={{ color: "var(--wa-text-muted)" }}>
                                  {item.databaseName}
                                </span>
                              )}
                              <span style={{ color: "var(--wa-text-muted)" }}>
                                {item.durationMs} ms · {item.rowCount} 行
                              </span>
                            </div>
                            <span style={{ color: "var(--wa-text-muted)" }}>
                              {new Date(item.executedAtMs).toLocaleTimeString()}
                            </span>
                          </div>
                          <pre className="font-mono-code mt-1 truncate text-xs">
                            {item.statement}
                          </pre>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </main>
  );
}
