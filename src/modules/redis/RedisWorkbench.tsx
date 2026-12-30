import { useCallback, useEffect, useRef, useState } from "react";
import {
  KeyRound,
  Loader2,
  Lock,
  Plug,
  Plus,
  ShieldAlert,
  Terminal,
  Unplug,
  X,
} from "lucide-react";
import { EnvironmentBadge } from "@/components/EnvironmentBadge";
import { normalizeIpcError } from "@/lib/ipc/client";
import {
  closeRedisSession,
  getRedisKeyValue,
  mutateRedisKey,
  openRedisSession,
  scanRedisKeys,
  selectRedisDb,
  type RedisKeyMutation,
  type RedisKeySummary,
  type RedisKeyValue,
  type RedisNamespaceNode,
  type RedisSessionInfo,
} from "@/lib/ipc/redis";
import { useAppStore } from "@/stores/useAppStore";
import { KeyNamespaceTree } from "./KeyNamespaceTree";
import { RedisCliPane } from "./RedisCliPane";
import { RedisValueEditor } from "./RedisValueEditor";

interface RedisWorkbenchProps {
  tabId: string;
  initialConnectionId?: string;
}

/**
 * Redis 可视化客户端与内置 CLI 工作台。
 */
export function RedisWorkbench({ tabId, initialConnectionId }: RedisWorkbenchProps) {
  const settings = useAppStore((s) => s.settings);
  const connections = useAppStore((s) => s.connections);
  const openConnectionModal = useAppStore((s) => s.openConnectionModal);
  const registerTabSession = useAppStore((s) => s.registerTabSession);
  const unregisterTabSession = useAppStore((s) => s.unregisterTabSession);
  const requestSafetyConfirm = useAppStore((s) => s.requestSafetyConfirm);
  const loadSnippetIntoWorkspace = useAppStore((s) => s.loadSnippetIntoWorkspace);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const redisConnections = connections.filter((c) => c.kind === "REDIS");
  const [selectedConnId, setSelectedConnId] = useState<string>(
    initialConnectionId ?? redisConnections[0]?.id ?? "",
  );
  const [session, setSession] = useState<RedisSessionInfo | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [oneTimePromptOpen, setOneTimePromptOpen] = useState(false);
  const [oneTimeSecret, setOneTimeSecret] = useState("");

  const [pattern, setPattern] = useState("*");
  const [delimiter, setDelimiter] = useState(":");
  const [scanCursor, setScanCursor] = useState("0");
  const [scanFinished, setScanFinished] = useState(true);
  const [scanning, setScanning] = useState(false);
  const [scannedKeys, setScannedKeys] = useState<RedisKeySummary[]>([]);
  const [tree, setTree] = useState<RedisNamespaceNode[]>([]);

  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [keyValue, setKeyValue] = useState<RedisKeyValue | null>(null);
  const [loadingValue, setLoadingValue] = useState(false);
  const [cliOpen, setCliOpen] = useState(false);

  const activeSessionIdRef = useRef<string | null>(null);

  const selectedConn = redisConnections.find((c) => c.id === selectedConnId);
  const isProd = (session?.environmentTag ?? selectedConn?.environmentTag) === "PROD";
  const isReadOnly = session?.readOnly ?? selectedConn?.readOnly ?? false;

  const runScan = useCallback(
    async (
      sid: string,
      opts: { pattern: string; cursor: string; delimiter: string; append: boolean },
    ) => {
      setScanning(true);
      try {
        const page = await scanRedisKeys({
          sessionId: sid,
          pattern: opts.pattern,
          cursor: opts.cursor,
          count: 200,
          delimiter: opts.delimiter,
        });
        setScanCursor(page.cursor);
        setScanFinished(page.finished);
        if (opts.append) {
          setScannedKeys((prev) => {
            const map = new Map(prev.map((k) => [k.key, k]));
            for (const item of page.keys) map.set(item.key, item);
            return Array.from(map.values());
          });
          setTree((prev) => [...prev, ...page.tree]);
        } else {
          setScannedKeys(page.keys);
          setTree(page.tree);
        }
      } catch (err) {
        notifyError(err, "SCAN 扫描 Redis Key 失败");
      } finally {
        setScanning(false);
      }
    },
    [notifyError],
  );

  const loadKeyDetail = useCallback(
    async (sid: string, key: string, cursor?: string, append?: boolean) => {
      setLoadingValue(true);
      try {
        const val = await getRedisKeyValue({ sessionId: sid, key, cursor, count: 100 });
        if (append && keyValue && keyValue.key === key) {
          setKeyValue({
            ...val,
            hashEntries: val.hashEntries
              ? [...(keyValue.hashEntries ?? []), ...val.hashEntries]
              : val.hashEntries,
            listItems: val.listItems
              ? [...(keyValue.listItems ?? []), ...val.listItems]
              : val.listItems,
            setMembers: val.setMembers
              ? [...(keyValue.setMembers ?? []), ...val.setMembers]
              : val.setMembers,
            zsetMembers: val.zsetMembers
              ? [...(keyValue.zsetMembers ?? []), ...val.zsetMembers]
              : val.zsetMembers,
          });
        } else {
          setKeyValue(val);
        }
      } catch (err) {
        notifyError(err, `读取 Key「${key}」失败`);
      } finally {
        setLoadingValue(false);
      }
    },
    [keyValue, notifyError],
  );

  const handleDisconnect = useCallback(async () => {
    const sid = activeSessionIdRef.current;
    if (!sid) return;
    activeSessionIdRef.current = null;
    unregisterTabSession(tabId);
    setSession(null);
    setTree([]);
    setScannedKeys([]);
    setSelectedKey(null);
    setKeyValue(null);
    await closeRedisSession(sid);
    notify({ tone: "info", title: "已断开 Redis 连接" });
  }, [tabId, unregisterTabSession, notify]);

  const handleConnect = useCallback(
    async (secretOverride?: string) => {
      if (!selectedConnId) {
        notify({ tone: "warning", title: "请先选择一个 Redis 连接配置" });
        return;
      }
      if (activeSessionIdRef.current) {
        await handleDisconnect();
      }
      setConnecting(true);
      try {
        const info = await openRedisSession(selectedConnId, undefined, secretOverride);
        activeSessionIdRef.current = info.sessionId;
        registerTabSession(tabId, "REDIS", info.sessionId, {
          label: info.connectionName,
          environmentTag: info.environmentTag,
        });
        setSession(info);
        setDelimiter(info.keyDelimiter || ":");
        setOneTimePromptOpen(false);
        setOneTimeSecret("");
        notify({
          tone: "success",
          title: `已连接 ${info.connectionName}`,
          detail: `${info.serverVersion} · db${info.dbIndex} (${info.dbSize} keys)${
            info.viaSshTunnel ? " · 经 SSH 隧道" : ""
          }`,
        });
        await runScan(info.sessionId, {
          pattern: "*",
          cursor: "0",
          delimiter: info.keyDelimiter || ":",
          append: false,
        });
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_REDIS_AUTH_FAILED") {
          setOneTimePromptOpen(true);
        }
        notifyError(normalized, "Redis 连接失败");
      } finally {
        setConnecting(false);
      }
    },
    [selectedConnId, handleDisconnect, registerTabSession, tabId, notify, notifyError, runScan],
  );

  useEffect(() => {
    if (initialConnectionId) {
      setSelectedConnId(initialConnectionId);
      void handleConnect();
    }
    return () => {
      const sid = activeSessionIdRef.current;
      if (sid) {
        void closeRedisSession(sid).catch(() => {});
        activeSessionIdRef.current = null;
      }
    };
    // 仅在首次挂载时执行
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSwitchDb = async (nextDb: number) => {
    if (!session) return;
    try {
      const updated = await selectRedisDb(session.sessionId, nextDb);
      setSession(updated);
      setSelectedKey(null);
      setKeyValue(null);
      await runScan(updated.sessionId, {
        pattern,
        cursor: "0",
        delimiter,
        append: false,
      });
    } catch (err) {
      notifyError(err, `切换至 db${nextDb} 失败`);
    }
  };

  const handleMutateKey = useCallback(
    async (key: string, mutation: RedisKeyMutation, confirmToken?: string) => {
      if (!session) return;
      try {
        await mutateRedisKey({
          sessionId: session.sessionId,
          key,
          mutation,
          confirmToken,
        });
        notify({ tone: "success", title: `操作 ${mutation.op} 已执行` });
        if (mutation.op === "DEL") {
          setSelectedKey(null);
          setKeyValue(null);
          await runScan(session.sessionId, { pattern, cursor: "0", delimiter, append: false });
        } else if (mutation.op === "RENAME") {
          setSelectedKey(mutation.newKey);
          await runScan(session.sessionId, { pattern, cursor: "0", delimiter, append: false });
          await loadKeyDetail(session.sessionId, mutation.newKey);
        } else {
          await loadKeyDetail(session.sessionId, key);
        }
      } catch (err) {
        const normalized = normalizeIpcError(err);
        if (normalized.code === "WA_REDIS_SAFETY_BLOCKED") {
          const details = normalized.details ?? {};
          const token = typeof details.confirmToken === "string" ? details.confirmToken : undefined;
          requestSafetyConfirm({
            title: "生产 Redis 删除 Key 二次确认",
            environmentTag: session.environmentTag,
            statementType: String(details.statementType ?? "DEL"),
            reason: normalized.message,
            statementPreview: `DEL ${key}`,
            confirmKeyword: "CONFIRM",
            onConfirm: () => {
              void handleMutateKey(key, mutation, token);
            },
          });
          return;
        }
        notifyError(normalized, `Redis 变更操作 ${mutation.op} 失败`);
      }
    },
    [session, pattern, delimiter, notify, notifyError, requestSafetyConfirm, runScan, loadKeyDetail],
  );

  const handleCreateKey = async (key: string, mutation: RedisKeyMutation) => {
    if (!session) return;
    await handleMutateKey(key, mutation);
    setSelectedKey(key);
    await runScan(session.sessionId, { pattern, cursor: "0", delimiter, append: false });
    await loadKeyDetail(session.sessionId, key);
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
              当前为 <strong>PROD 生产 Redis</strong>，删除 Key 及 FLUSHALL / FLUSHDB / KEYS / CONFIG 等危险命令均受二次确认护栏保护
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

      {/* 顶部控制栏 */}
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
            <option value="">选择 Redis 连接...</option>
            {redisConnections.map((c) => (
              <option key={c.id} value={c.id}>
                [{c.environmentTag}] {c.name} ({c.host}:{c.port})
              </option>
            ))}
          </select>

          <button
            type="button"
            onClick={() => openConnectionModal({ defaultKind: "REDIS" })}
            className="inline-flex items-center rounded-md border px-2 py-1 hover:opacity-80"
            style={{ borderColor: "var(--wa-border)" }}
            title="新建 Redis 连接"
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

        {/* 右侧 DB 选择、版本与 CLI 开关 */}
        <div className="flex items-center gap-2">
          {session && (
            <>
              <select
                value={session.dbIndex}
                onChange={(e) => void handleSwitchDb(Number(e.target.value))}
                className="font-mono-code rounded border px-2 py-0.5 text-xs outline-none"
                style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
              >
                {Array.from({ length: 16 }, (_, idx) => (
                  <option key={idx} value={idx}>
                    db{idx}
                  </option>
                ))}
              </select>
              <span className="font-mono-code text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                {session.serverVersion}
              </span>
            </>
          )}

          <button
            type="button"
            disabled={!session}
            onClick={() => setCliOpen((v) => !v)}
            className={`inline-flex items-center gap-1 rounded-md border px-2.5 py-1 font-medium transition disabled:opacity-40 ${
              cliOpen
                ? "border-emerald-500/50 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                : "hover:opacity-80"
            }`}
            style={cliOpen ? undefined : { borderColor: "var(--wa-border)" }}
          >
            <Terminal className="h-3.5 w-3.5" />
            Redis CLI
          </button>
        </div>
      </div>

      {/* 认证失败临时密码条 */}
      {oneTimePromptOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b bg-amber-500/10 px-3 py-2 text-xs"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <KeyRound className="h-3.5 w-3.5 text-amber-500" />
          <span>临时输入 Redis 密码（不落盘）：</span>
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

      {/* 主体两栏 + 底部可折叠 CLI */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <KeyNamespaceTree
          session={session}
          pattern={pattern}
          onChangePattern={setPattern}
          delimiter={delimiter}
          onChangeDelimiter={setDelimiter}
          tree={tree}
          loadedCount={scannedKeys.length}
          finished={scanFinished}
          scanning={scanning}
          selectedKey={selectedKey}
          onScanReset={(pOverride, dOverride) => {
            if (!session) return;
            void runScan(session.sessionId, {
              pattern: pOverride ?? pattern,
              cursor: "0",
              delimiter: dOverride ?? delimiter,
              append: false,
            });
          }}
          onScanMore={() => {
            if (!session || scanFinished) return;
            void runScan(session.sessionId, {
              pattern,
              cursor: scanCursor,
              delimiter,
              append: true,
            });
          }}
          onSelectKey={(key) => {
            setSelectedKey(key);
            if (session) void loadKeyDetail(session.sessionId, key);
          }}
          onCreateKey={handleCreateKey}
        />

        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <RedisValueEditor
            keyValue={keyValue}
            loading={loadingValue}
            readOnly={isReadOnly}
            fontSize={settings.editorFontSize}
            onRefresh={() => {
              if (session && selectedKey) void loadKeyDetail(session.sessionId, selectedKey);
            }}
            onLoadMore={() => {
              if (session && selectedKey && keyValue && !keyValue.finished) {
                void loadKeyDetail(session.sessionId, selectedKey, keyValue.cursor, true);
              }
            }}
            onMutate={(key, mutation) => handleMutateKey(key, mutation)}
            onOpenJsonInStudio={(rawJson) => loadSnippetIntoWorkspace("JSON", rawJson)}
          />
          <RedisCliPane
            open={cliOpen}
            session={session}
            onClose={() => setCliOpen(false)}
            onAfterMutate={() => {
              if (session && selectedKey) {
                void loadKeyDetail(session.sessionId, selectedKey);
              }
            }}
          />
        </div>
      </div>
    </main>
  );
}
