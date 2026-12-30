import { useCallback, useEffect, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Columns3,
  Database,
  FileCode2,
  FolderOpen,
  KeyRound,
  Loader2,
  Play,
  RefreshCw,
  Search,
  Table2,
} from "lucide-react";
import {
  listDbMetadata,
  type DbEngineKind,
  type DbMetadataNode,
  type DbSessionInfo,
} from "@/lib/ipc/db";
import { useAppStore } from "@/stores/useAppStore";

interface MetadataTreePaneProps {
  session: DbSessionInfo | null;
  activeDatabase: string;
  onSelectDatabase: (db: string) => void;
  onPreviewTable: (db: string, schema: string | undefined, table: string) => void;
  onInspectTableDdl: (db: string, schema: string | undefined, table: string) => void;
  onSchemaCompletionUpdate: (schemaMap: Record<string, string[]>) => void;
}

/**
 * 懒加载数据库对象元数据树（库 → Schema → 表/视图 → 列/索引，支持一键预览前 100 行与查看 DDL）。
 */
export function MetadataTreePane({
  session,
  activeDatabase,
  onSelectDatabase,
  onPreviewTable,
  onInspectTableDdl,
  onSchemaCompletionUpdate,
}: MetadataTreePaneProps) {
  const notifyError = useAppStore((s) => s.notifyError);

  const [filter, setFilter] = useState("");
  const [loadingRoot, setLoadingRoot] = useState(false);
  const [databases, setDatabases] = useState<DbMetadataNode[]>([]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [childrenMap, setChildrenMap] = useState<Record<string, DbMetadataNode[]>>({});
  const [loadingNode, setLoadingNode] = useState<Record<string, boolean>>({});

  const loadDatabases = useCallback(async () => {
    if (!session) {
      setDatabases([]);
      setChildrenMap({});
      setExpanded({});
      return;
    }
    setLoadingRoot(true);
    try {
      const list = await listDbMetadata(session.sessionId, "DATABASES");
      setDatabases(list);
      // 若已有默认库，自动展开当前库
      const initialDb = activeDatabase || session.currentDatabase || list[0]?.name;
      if (initialDb) {
        const dbKey = `db:${initialDb}`;
        setExpanded((prev) => ({ ...prev, [dbKey]: true }));
        const scope = session.kind === "POSTGRESQL" ? "SCHEMAS" : "TABLES";
        const children = await listDbMetadata(session.sessionId, scope, { database: initialDb });
        setChildrenMap((prev) => ({ ...prev, [dbKey]: children }));
        if (session.kind === "MYSQL") {
          const map: Record<string, string[]> = {};
          for (const t of children) map[t.name] = [];
          onSchemaCompletionUpdate(map);
        } else if (session.kind === "POSTGRESQL") {
          const defSchema = session.defaultSchema ?? "public";
          if (children.some((s) => s.name === defSchema)) {
            const schKey = `schema:${initialDb}.${defSchema}`;
            setExpanded((prev) => ({ ...prev, [schKey]: true }));
            const tables = await listDbMetadata(session.sessionId, "TABLES", {
              database: initialDb,
              schema: defSchema,
            });
            setChildrenMap((prev) => ({ ...prev, [schKey]: tables }));
            const map: Record<string, string[]> = {};
            for (const t of tables) map[t.name] = [];
            onSchemaCompletionUpdate(map);
          }
        }
      }
    } catch (err) {
      notifyError(err, "加载数据库列表失败");
    } finally {
      setLoadingRoot(false);
    }
  }, [session, activeDatabase, notifyError, onSchemaCompletionUpdate]);

  useEffect(() => {
    void loadDatabases();
    // 仅在会话切换时自动拉取顶层库树
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session?.sessionId]);

  const toggleNode = async (
    nodeKey: string,
    loader: () => Promise<DbMetadataNode[]>,
    onLoaded?: (nodes: DbMetadataNode[]) => void,
  ) => {
    const isOpen = !!expanded[nodeKey];
    if (isOpen) {
      setExpanded((prev) => ({ ...prev, [nodeKey]: false }));
      return;
    }
    setExpanded((prev) => ({ ...prev, [nodeKey]: true }));
    if (childrenMap[nodeKey]) return;
    setLoadingNode((prev) => ({ ...prev, [nodeKey]: true }));
    try {
      const items = await loader();
      setChildrenMap((prev) => ({ ...prev, [nodeKey]: items }));
      onLoaded?.(items);
    } catch (err) {
      notifyError(err, "加载元数据节点失败");
    } finally {
      setLoadingNode((prev) => ({ ...prev, [nodeKey]: false }));
    }
  };

  if (!session) {
    return (
      <div
        className="flex w-64 shrink-0 flex-col items-center justify-center border-r px-4 text-center text-xs"
        style={{
          backgroundColor: "var(--wa-surface)",
          borderColor: "var(--wa-border)",
          color: "var(--wa-text-muted)",
        }}
      >
        <Database className="mb-2 h-6 w-6 opacity-40" />
        <p>连接数据库后在此浏览库、Schema、表与列结构</p>
      </div>
    );
  }

  const kw = filter.trim().toLowerCase();

  const renderTableNodes = (dbName: string, schemaName: string | undefined, tables: DbMetadataNode[]) => {
    const filteredTables = kw
      ? tables.filter((t) => t.name.toLowerCase().includes(kw))
      : tables;

    if (filteredTables.length === 0) {
      return (
        <div className="py-1 pl-7 text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
          无匹配表
        </div>
      );
    }

    return filteredTables.map((tbl) => {
      const tblKey = `tbl:${dbName}.${schemaName ?? ""}.${tbl.name}`;
      const isOpen = !!expanded[tblKey];
      const cols = childrenMap[tblKey] ?? [];

      return (
        <div key={tblKey}>
          <div className="group flex items-center justify-between gap-1 rounded px-1.5 py-1 hover:bg-blue-500/10">
            <button
              type="button"
              onClick={() =>
                void toggleNode(
                  tblKey,
                  () =>
                    listDbMetadata(session.sessionId, "COLUMNS", {
                      database: dbName,
                      schema: schemaName,
                      table: tbl.name,
                    }),
                  (loadedCols) => {
                    onSchemaCompletionUpdate({
                      [tbl.name]: loadedCols.map((c) => c.name),
                    });
                  },
                )
              }
              className="flex min-w-0 flex-1 items-center gap-1 text-left"
            >
              {loadingNode[tblKey] ? (
                <Loader2 className="h-3 w-3 shrink-0 animate-spin opacity-60" />
              ) : isOpen ? (
                <ChevronDown className="h-3 w-3 shrink-0 opacity-60" />
              ) : (
                <ChevronRight className="h-3 w-3 shrink-0 opacity-60" />
              )}
              <Table2 className="h-3.5 w-3.5 shrink-0 text-blue-500" />
              <span className="truncate text-xs" title={tbl.comment ?? tbl.name}>
                {tbl.name}
              </span>
            </button>

            <div className="flex shrink-0 items-center gap-0.5 opacity-0 group-hover:opacity-100">
              <button
                type="button"
                onClick={() => onPreviewTable(dbName, schemaName, tbl.name)}
                title="查询前 100 行"
                className="rounded p-0.5 text-emerald-600 hover:bg-emerald-500/15 dark:text-emerald-400"
              >
                <Play className="h-3 w-3" />
              </button>
              <button
                type="button"
                onClick={() => onInspectTableDdl(dbName, schemaName, tbl.name)}
                title="查看列、索引与建表 DDL"
                className="rounded p-0.5 text-blue-500 hover:bg-blue-500/15"
              >
                <FileCode2 className="h-3 w-3" />
              </button>
            </div>
          </div>

          {isOpen && cols.length > 0 && (
            <div className="space-y-0.5 pl-6">
              {cols.map((col) => (
                <div
                  key={`${tblKey}.col.${col.name}`}
                  className="flex items-center justify-between gap-1.5 rounded px-1.5 py-0.5 text-[11px]"
                  title={`${col.name} ${col.dataType ?? ""}${col.comment ? ` — ${col.comment}` : ""}`}
                >
                  <div className="flex min-w-0 items-center gap-1">
                    {col.isPrimaryKey ? (
                      <KeyRound className="h-3 w-3 shrink-0 text-amber-500" />
                    ) : (
                      <Columns3 className="h-3 w-3 shrink-0 opacity-45" />
                    )}
                    <span className="font-mono-code truncate">{col.name}</span>
                  </div>
                  <span
                    className="font-mono-code shrink-0 text-[10px]"
                    style={{ color: "var(--wa-text-muted)" }}
                  >
                    {col.dataType}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>
      );
    });
  };

  return (
    <aside
      className="flex w-64 shrink-0 flex-col border-r"
      style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
    >
      {/* 搜索与刷新栏 */}
      <div
        className="flex shrink-0 items-center gap-1.5 border-b p-2"
        style={{ borderColor: "var(--wa-border)" }}
      >
        <div
          className="flex min-w-0 flex-1 items-center gap-1 rounded-md border px-2 py-1"
          style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
        >
          <Search className="h-3.5 w-3.5 shrink-0 opacity-50" />
          <input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="筛选表名..."
            className="w-full bg-transparent text-xs outline-none"
          />
        </div>
        <button
          type="button"
          onClick={() => void loadDatabases()}
          disabled={loadingRoot}
          title="刷新元数据树"
          className="rounded-md border p-1.5 hover:opacity-80 disabled:opacity-40"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <RefreshCw className={`h-3.5 w-3.5 ${loadingRoot ? "animate-spin" : ""}`} />
        </button>
      </div>

      {/* 对象树滚动区 */}
      <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
        {databases.map((db) => {
          const dbKey = `db:${db.name}`;
          const isOpen = !!expanded[dbKey];
          const isCurrent = db.name === activeDatabase;
          const subItems = childrenMap[dbKey] ?? [];

          return (
            <div key={dbKey} className="mb-0.5">
              <div
                className={`flex items-center justify-between gap-1 rounded-md px-1.5 py-1 ${
                  isCurrent ? "bg-blue-500/12 font-semibold text-blue-600 dark:text-blue-300" : "hover:bg-black/5 dark:hover:bg-white/5"
                }`}
              >
                <button
                  type="button"
                  onClick={() => {
                    onSelectDatabase(db.name);
                    const nextScope =
                      session.kind === ("POSTGRESQL" as DbEngineKind) ? "SCHEMAS" : "TABLES";
                    void toggleNode(
                      dbKey,
                      () =>
                        listDbMetadata(session.sessionId, nextScope, {
                          database: db.name,
                        }),
                      (items) => {
                        if (nextScope === "TABLES") {
                          const map: Record<string, string[]> = {};
                          for (const t of items) map[t.name] = [];
                          onSchemaCompletionUpdate(map);
                        }
                      },
                    );
                  }}
                  className="flex min-w-0 flex-1 items-center gap-1 text-left"
                >
                  {loadingNode[dbKey] ? (
                    <Loader2 className="h-3 w-3 shrink-0 animate-spin opacity-60" />
                  ) : isOpen ? (
                    <ChevronDown className="h-3 w-3 shrink-0 opacity-60" />
                  ) : (
                    <ChevronRight className="h-3 w-3 shrink-0 opacity-60" />
                  )}
                  <Database className="h-3.5 w-3.5 shrink-0 text-amber-500" />
                  <span className="truncate text-xs">{db.name}</span>
                </button>
              </div>

              {isOpen && (
                <div className="mt-0.5 pl-3">
                  {session.kind === "POSTGRESQL"
                    ? subItems.map((sch) => {
                        const schKey = `schema:${db.name}.${sch.name}`;
                        const schOpen = !!expanded[schKey];
                        const tables = childrenMap[schKey] ?? [];
                        return (
                          <div key={schKey}>
                            <button
                              type="button"
                              onClick={() =>
                                void toggleNode(
                                  schKey,
                                  () =>
                                    listDbMetadata(session.sessionId, "TABLES", {
                                      database: db.name,
                                      schema: sch.name,
                                    }),
                                  (loadedTables) => {
                                    const map: Record<string, string[]> = {};
                                    for (const t of loadedTables) map[t.name] = [];
                                    onSchemaCompletionUpdate(map);
                                  },
                                )
                              }
                              className="flex w-full items-center gap-1 rounded px-1.5 py-1 text-left hover:bg-black/5 dark:hover:bg-white/5"
                            >
                              {loadingNode[schKey] ? (
                                <Loader2 className="h-3 w-3 shrink-0 animate-spin opacity-60" />
                              ) : schOpen ? (
                                <ChevronDown className="h-3 w-3 shrink-0 opacity-60" />
                              ) : (
                                <ChevronRight className="h-3 w-3 shrink-0 opacity-60" />
                              )}
                              <FolderOpen className="h-3.5 w-3.5 shrink-0 text-indigo-400" />
                              <span className="truncate text-xs">{sch.name}</span>
                            </button>
                            {schOpen && (
                              <div className="pl-3">
                                {renderTableNodes(db.name, sch.name, tables)}
                              </div>
                            )}
                          </div>
                        );
                      })
                    : renderTableNodes(db.name, undefined, subItems)}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </aside>
  );
}
