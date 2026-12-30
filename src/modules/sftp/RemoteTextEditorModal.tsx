import { useEffect, useState } from "react";
import { FileCode2, Loader2, Save, X } from "lucide-react";
import { useAppStore } from "@/stores/useAppStore";

interface RemoteTextEditorModalProps {
  file: { path: string; content: string } | null;
  saving: boolean;
  onSave: (path: string, content: string) => Promise<void>;
  onClose: () => void;
}

/** 远端小文本文件快捷阅读与编辑弹窗（≤ 2 MiB，支持 Cmd+S 快速保存）。 */
export function RemoteTextEditorModal({
  file,
  saving,
  onSave,
  onClose,
}: RemoteTextEditorModalProps) {
  const editorFontSize = useAppStore((s) => s.settings.editorFontSize);
  const [draft, setDraft] = useState("");

  useEffect(() => {
    if (file) {
      setDraft(file.content);
    }
  }, [file]);

  if (!file) {
    return null;
  }

  const dirty = draft !== file.content;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-[2px]">
      <div
        className="flex h-[80vh] w-full max-w-4xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-2.5 text-xs"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <div className="flex min-w-0 items-center gap-2">
            <FileCode2 className="h-4 w-4 shrink-0 text-blue-500" />
            <span className="font-mono-code truncate font-semibold">{file.path}</span>
            {dirty && (
              <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 dark:text-amber-300">
                未保存
              </span>
            )}
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={!dirty || saving}
              onClick={() => void onSave(file.path, draft)}
              className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {saving ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Save className="h-3.5 w-3.5" />
              )}
              保存到远端 (⌘S)
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded p-1 opacity-70 hover:opacity-100"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <textarea
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
              e.preventDefault();
              if (dirty && !saving) {
                void onSave(file.path, draft);
              }
            }
          }}
          spellCheck={false}
          className="font-mono-code flex-1 resize-none p-4 leading-6 outline-none select-text"
          style={{
            backgroundColor: "var(--wa-bg)",
            fontSize: `${editorFontSize}px`,
          }}
        />
      </div>
    </div>
  );
}
