import { useEffect, useRef } from "react";
import { Compartment, EditorState, Prec } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { MySQL, PostgreSQL, sql } from "@codemirror/lang-sql";
import { oneDark } from "@codemirror/theme-one-dark";
import { basicSetup } from "codemirror";
import type { DbEngineKind } from "@/lib/ipc/db";
import type { ThemeMode } from "@/lib/ipc/types";

interface SqlCodeEditorProps {
  value: string;
  onChange: (next: string) => void;
  dialect: DbEngineKind;
  schemaMap: Record<string, string[]>;
  themeMode: ThemeMode;
  fontSize: number;
  fontFamily: string;
  onExecute: (selectedOrFullSql: string) => void;
}

function isEffectiveDark(themeMode: ThemeMode): boolean {
  if (themeMode === "DARK") return true;
  if (themeMode === "LIGHT") return false;
  if (typeof document !== "undefined") {
    return document.documentElement.getAttribute("data-theme") === "dark";
  }
  return false;
}

/**
 * 基于 CodeMirror 6 的专业 SQL 编辑器（支持 MySQL/PostgreSQL 方言高亮、表列自动补全与 `⌘+Enter` 执行）。
 */
export function SqlCodeEditor({
  value,
  onChange,
  dialect,
  schemaMap,
  themeMode,
  fontSize,
  fontFamily,
  onExecute,
}: SqlCodeEditorProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  const onExecuteRef = useRef(onExecute);

  const langCompartment = useRef(new Compartment());
  const themeCompartment = useRef(new Compartment());
  const fontCompartment = useRef(new Compartment());

  onChangeRef.current = onChange;
  onExecuteRef.current = onExecute;

  const buildFontTheme = (size: number, family: string) =>
    EditorView.theme({
      "&": {
        height: "100%",
        fontSize: `${size}px`,
        backgroundColor: "var(--wa-surface)",
      },
      ".cm-scroller": {
        overflow: "auto",
        fontFamily: family,
        lineHeight: "1.55",
      },
      ".cm-content": {
        padding: "8px 4px",
      },
      ".cm-gutters": {
        borderRight: "1px solid var(--wa-border)",
      },
    });

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const runShortcut = Prec.highest(
      keymap.of([
        {
          key: "Mod-Enter",
          run: (view) => {
            const sel = view.state.selection.main;
            const text = sel.empty
              ? view.state.doc.toString()
              : view.state.sliceDoc(sel.from, sel.to);
            onExecuteRef.current(text);
            return true;
          },
        },
      ]),
    );

    const state = EditorState.create({
      doc: value,
      extensions: [
        basicSetup,
        runShortcut,
        langCompartment.current.of(
          sql({
            dialect: dialect === "POSTGRESQL" ? PostgreSQL : MySQL,
            schema: schemaMap,
            upperCaseKeywords: true,
          }),
        ),
        themeCompartment.current.of(isEffectiveDark(themeMode) ? oneDark : []),
        fontCompartment.current.of(buildFontTheme(fontSize, fontFamily)),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            onChangeRef.current(update.state.doc.toString());
          }
        }),
      ],
    });

    const view = new EditorView({ state, parent: host });
    viewRef.current = view;

    return () => {
      view.destroy();
      viewRef.current = null;
    };
    // 仅在首次挂载时初始化 EditorView，动态属性通过 Compartment 增量更新
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 外部受控值同步（例如点击侧栏表预览或历史记录回填 SQL）
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = view.state.doc.toString();
    if (current !== value) {
      view.dispatch({
        changes: { from: 0, to: current.length, insert: value },
      });
    }
  }, [value]);

  // 动态切换方言与元数据表/列自动补全词典
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: langCompartment.current.reconfigure(
        sql({
          dialect: dialect === "POSTGRESQL" ? PostgreSQL : MySQL,
          schema: schemaMap,
          upperCaseKeywords: true,
        }),
      ),
    });
  }, [dialect, schemaMap]);

  // 动态同步深浅色主题
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: themeCompartment.current.reconfigure(isEffectiveDark(themeMode) ? oneDark : []),
    });
  }, [themeMode]);

  // 动态同步字体字号
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: fontCompartment.current.reconfigure(buildFontTheme(fontSize, fontFamily)),
    });
  }, [fontSize, fontFamily]);

  return <div ref={hostRef} className="h-full w-full overflow-hidden" />;
}
