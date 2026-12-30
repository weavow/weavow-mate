import { useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AlertTriangle, Check, Copy, Download, ExternalLink } from "lucide-react";
import type { DbExportFormat, DbQueryResult } from "@/lib/ipc/db";

interface ResultVirtualGridProps {
  result: DbQueryResult | null;
  fontSize: number;
  exporting: boolean;
  onExport: (format: DbExportFormat) => void;
  onOpenJsonInStudio: (rawJson: string) => void;
}

/**
 * 基于 `@tanstack/react-virtual` 的万行级虚拟 SQL 结果网格。
 *
 * 所有数值/大整数/高精度小数均直接按 Rust 返回的精确字符串展示，零 JS `Number` 精度丢失。
 */
export function ResultVirtualGrid({
  result,
  fontSize,
  exporting,
  onExport,
  onOpenJsonInStudio,
}: ResultVirtualGridProps) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [selectedCell, setSelectedCell] = useState<{
    rowIdx: number;
    colName: string;
    value: string | null;
  } | null>(null);
  const [copied, setCopied] = useState(false);

  const rowHeight = Math.max(26, Math.round(fontSize * 2.15));
  const rows = result?.rows ?? [];

  const rowVirtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 15,
  });

  const colWidths = useMemo(() => {
    if (!result) return [];
    return result.columns.map((col, colIdx) => {
      let maxLen = Math.max(col.name.length + 4, 10);
      const sampleCount = Math.min(rows.length, 40);
      for (let i = 0; i < sampleCount; i += 1) {
        const cell = rows[i]?.[colIdx];
        if (cell) {
          maxLen = Math.max(maxLen, Math.min(cell.length, 42));
        }
      }
      return Math.min(340, Math.max(110, Math.round(maxLen * (fontSize * 0.62) + 28)));
    });
  }, [result, rows, fontSize]);

  const totalTableWidth = useMemo(
    () => 52 + colWidths.reduce((sum, w) => sum + w, 0),
    [colWidths],
  );

  if (!result) {
    return (
      <div
        className="flex h-full items-center justify-center text-xs"
        style={{ color: "var(--wa-text-muted)" }}
      >
        执行 SQL 查询后在此展示虚拟化结果网格（支持 ⌘+Enter 快捷执行）
      </div>
    );
  }

  const isSelectedJson = (() => {
    if (!selectedCell?.value) return false;
    const t = selectedCell.value.trim();
    if (!(t.startsWith("{") || t.startsWith("["))) return false;
    try {
      JSON.parse(t);
      return true;
    } catch {
      return false;
    }
  })();

  const handleCopyCell = async () => {
    if (!selectedCell) return;
    await navigator.clipboard.writeText(selectedCell.value ?? "NULL");
    setCopied(true);
    setTimeout(() => setCopied(false), 1200);
  };

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      {/* 顶部执行回执与导出栏 */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 text-xs"
        style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
      >
        <div className="flex flex-wrap items-center gap-2.5">
          <span className="font-mono-code rounded bg-blue-500/15 px-1.5 py-0.5 text-[11px] font-semibold text-blue-600 dark:text-blue-300">
            {result.statementType}
          </span>
          {result.columns.length > 0 ? (
            <span>
              返回 <strong>{result.rowCount}</strong> 行 · {result.columns.length} 列
            </span>
          ) : (
            <span>
              执行完成 · 影响 <strong>{result.affectedRows}</strong> 行
            </span>
          )}
          <span className="font-mono-code" style={{ color: "var(--wa-text-muted)" }}>
            耗时 {result.executionMs} ms
          </span>
          {result.truncated && (
            <span className="inline-flex items-center gap-1 rounded bg-amber-500/15 px-1.5 py-0.5 text-[11px] text-amber-700 dark:text-amber-300">
              <AlertTriangle className="h-3 w-3" />
              已按行上限截断（可调大行上限或加 LIMIT 分页）
            </span>
          )}
        </div>

        {result.columns.length > 0 && (
          <div className="flex items-center gap-1.5">
            <span className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
              导出：
            </span>
            {(["CSV", "JSON", "SQL_INSERT"] as DbExportFormat[]).map((fmt) => (
              <button
                key={fmt}
                type="button"
                disabled={exporting}
                onClick={() => onExport(fmt)}
                className="inline-flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] hover:opacity-80 disabled:opacity-40"
                style={{
                  backgroundColor: "var(--wa-surface)",
                  borderColor: "var(--wa-border)",
                }}
              >
                <Download className="h-3 w-3" />
                {fmt === "SQL_INSERT" ? "SQL INSERT" : fmt}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* 结果网格主体 */}
      {result.columns.length === 0 ? (
        <div
          className="flex flex-1 flex-col items-center justify-center gap-1.5 text-xs"
          style={{ color: "var(--wa-text-muted)" }}
        >
          <p className="text-sm font-medium text-emerald-600 dark:text-emerald-400">
            {result.statementType} 语句执行成功
          </p>
          <p>
            影响行数：{result.affectedRows} · 耗时：{result.executionMs} ms
          </p>
        </div>
      ) : (
        <div
          ref={scrollRef}
          className="min-h-0 flex-1 overflow-auto"
          style={{ backgroundColor: "var(--wa-surface)", fontSize: `${fontSize}px` }}
        >
          <div style={{ width: `${totalTableWidth}px`, minWidth: "100%" }}>
            {/* 粘性表头 */}
            <div
              className="sticky top-0 z-10 flex border-b font-medium"
              style={{
                backgroundColor: "var(--wa-surface-muted)",
                borderColor: "var(--wa-border)",
              }}
            >
              <div
                className="font-mono-code flex w-[52px] shrink-0 items-center justify-center border-r px-2 py-1.5 text-[11px]"
                style={{ borderColor: "var(--wa-border)", color: "var(--wa-text-muted)" }}
              >
                #
              </div>
              {result.columns.map((col, idx) => (
                <div
                  key={`${col.name}-${idx}`}
                  style={{ width: `${colWidths[idx] ?? 140}px`, borderColor: "var(--wa-border)" }}
                  className="flex shrink-0 items-center justify-between gap-1.5 border-r px-2.5 py-1.5"
                >
                  <span className="truncate font-semibold" title={col.name}>
                    {col.name}
                  </span>
                  <span
                    className="font-mono-code shrink-0 text-[10px] opacity-65"
                    title={col.typeName}
                  >
                    {col.typeName}
                  </span>
                </div>
              ))}
            </div>

            {/* 虚拟化数据行 */}
            <div
              className="relative"
              style={{ height: `${rowVirtualizer.getTotalSize()}px` }}
            >
              {rowVirtualizer.getVirtualItems().map((vRow) => {
                const row = rows[vRow.index] ?? [];
                return (
                  <div
                    key={vRow.key}
                    className="absolute left-0 top-0 flex w-full border-b transition-colors hover:bg-blue-500/5"
                    style={{
                      height: `${vRow.size}px`,
                      transform: `translateY(${vRow.start}px)`,
                      borderColor: "var(--wa-border)",
                    }}
                  >
                    <div
                      className="font-mono-code flex w-[52px] shrink-0 items-center justify-center border-r px-2 text-[11px]"
                      style={{
                        borderColor: "var(--wa-border)",
                        color: "var(--wa-text-muted)",
                        backgroundColor: "var(--wa-surface-muted)",
                      }}
                    >
                      {vRow.index + 1}
                    </div>
                    {result.columns.map((col, colIdx) => {
                      const val = row[colIdx] ?? null;
                      const isSel =
                        selectedCell?.rowIdx === vRow.index && selectedCell.colName === col.name;
                      return (
                        <div
                          key={`${vRow.index}-${colIdx}`}
                          onClick={() =>
                            setSelectedCell({ rowIdx: vRow.index, colName: col.name, value: val })
                          }
                          style={{
                            width: `${colWidths[colIdx] ?? 140}px`,
                            borderColor: "var(--wa-border)",
                          }}
                          className={`font-mono-code flex shrink-0 cursor-pointer items-center truncate border-r px-2.5 ${
                            isSel ? "bg-blue-500/15 ring-1 ring-inset ring-blue-500/60" : ""
                          }`}
                          title={val ?? "NULL"}
                        >
                          {val === null ? (
                            <span className="rounded bg-slate-500/15 px-1.5 py-0.2 text-[11px] italic text-slate-500">
                              NULL
                            </span>
                          ) : (
                            <span className="truncate">{val}</span>
                          )}
                        </div>
                      );
                    })}
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* 底部选中单元格详情条（方便查看长文本、高精度数字或一键在 JSON 工具打开 JSONB） */}
      {selectedCell && (
        <div
          className="flex shrink-0 items-center gap-2 border-t px-3 py-1.5 text-xs"
          style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
        >
          <span className="shrink-0 font-medium" style={{ color: "var(--wa-text-muted)" }}>
            行 {selectedCell.rowIdx + 1} · {selectedCell.colName}:
          </span>
          <span className="font-mono-code min-w-0 flex-1 truncate select-text">
            {selectedCell.value ?? "NULL"}
          </span>
          {isSelectedJson && selectedCell.value && (
            <button
              type="button"
              onClick={() => onOpenJsonInStudio(selectedCell.value ?? "")}
              className="inline-flex shrink-0 items-center gap-1 rounded border border-blue-500/40 bg-blue-500/10 px-2 py-0.5 text-[11px] text-blue-600 hover:bg-blue-500/20 dark:text-blue-300"
            >
              <ExternalLink className="h-3 w-3" />
              在 JSON 工具阅读
            </button>
          )}
          <button
            type="button"
            onClick={() => void handleCopyCell()}
            className="inline-flex shrink-0 items-center gap-1 rounded border px-2 py-0.5 text-[11px] hover:opacity-80"
            style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
          >
            {copied ? <Check className="h-3 w-3 text-emerald-500" /> : <Copy className="h-3 w-3" />}
            {copied ? "已复制" : "复制"}
          </button>
        </div>
      )}
    </div>
  );
}
