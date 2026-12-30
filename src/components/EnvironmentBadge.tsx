import type { EnvironmentTag } from "@/lib/ipc/types";

interface EnvironmentBadgeProps {
  tag: EnvironmentTag;
  compact?: boolean;
}

const STYLE_MAP: Record<EnvironmentTag, { bg: string; label: string; dot: string }> = {
  DEV: {
    bg: "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/30",
    dot: "bg-emerald-500",
    label: "DEV",
  },
  STAGING: {
    bg: "bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/30",
    dot: "bg-amber-500",
    label: "STAGING",
  },
  PROD: {
    bg: "bg-rose-500/15 text-rose-700 dark:text-rose-300 border-rose-500/40",
    dot: "bg-rose-500",
    label: "PROD",
  },
};

/** 连接环境标签徽章（DEV 绿 / STAGING 琥珀 / PROD 红）。 */
export function EnvironmentBadge({ tag, compact = false }: EnvironmentBadgeProps) {
  const meta = STYLE_MAP[tag];
  if (compact) {
    return (
      <span
        className={`inline-block h-2 w-2 shrink-0 rounded-full ${meta.dot}`}
        title={`环境：${meta.label}`}
      />
    );
  }
  return (
    <span
      className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10px] font-semibold tracking-wide ${meta.bg}`}
    >
      <span className={`h-1.5 w-1.5 rounded-full ${meta.dot}`} />
      {meta.label}
    </span>
  );
}
