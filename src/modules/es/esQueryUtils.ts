/**
 * Elasticsearch 可视化数据浏览 DSL 构建、命中结果解析与常用 REST 模板工具（纯函数）。
 */

export type EsFilterLogic = "must" | "should" | "must_not";

export type EsFilterOp =
  | "match"
  | "term"
  | "match_phrase"
  | "wildcard"
  | "prefix"
  | "exists"
  | "gte"
  | "lte";

export interface EsFilterClause {
  id: string;
  logic: EsFilterLogic;
  field: string;
  op: EsFilterOp;
  value: string;
}

export interface EsHitRow {
  index: string;
  id: string;
  score: number | null;
  source: Record<string, unknown>;
}

export interface EsParsedSearchResult {
  total: number;
  totalRelation: string;
  tookMs: number;
  hits: EsHitRow[];
  columns: string[];
}

export interface EsRestPreset {
  label: string;
  method: "GET" | "POST" | "PUT" | "DELETE" | "HEAD";
  path: string;
  body: string;
}

export const ES_REST_PRESETS: EsRestPreset[] = [
  {
    label: "集群健康检查 (_cluster/health)",
    method: "GET",
    path: "/_cluster/health?pretty",
    body: "",
  },
  {
    label: "查看全部索引 (_cat/indices)",
    method: "GET",
    path: "/_cat/indices?v&s=index:asc",
    body: "",
  },
  {
    label: "查看集群节点 (_cat/nodes)",
    method: "GET",
    path: "/_cat/nodes?v",
    body: "",
  },
  {
    label: "查看分片分布 (_cat/shards)",
    method: "GET",
    path: "/_cat/shards?v",
    body: "",
  },
  {
    label: "全局查询前 20 条 (_search)",
    method: "POST",
    path: "/_search",
    body: JSON.stringify(
      {
        from: 0,
        size: 20,
        query: { match_all: {} },
      },
      null,
      2,
    ),
  },
  {
    label: "Bool 多条件 + 聚合示例",
    method: "POST",
    path: "/_search",
    body: JSON.stringify(
      {
        size: 20,
        query: {
          bool: {
            must: [{ match_all: {} }],
          },
        },
        aggs: {
          by_index: {
            terms: { field: "_index", size: 10 },
          },
        },
      },
      null,
      2,
    ),
  },
];

/** 将可视化过滤条件构造成标准 Elasticsearch Query DSL JSON 字符串。 */
export function buildEsSearchDsl(params: {
  clauses: EsFilterClause[];
  sortField?: string;
  sortOrder?: "asc" | "desc";
  from: number;
  size: number;
}): string {
  const must: Record<string, unknown>[] = [];
  const should: Record<string, unknown>[] = [];
  const mustNot: Record<string, unknown>[] = [];

  for (const clause of params.clauses) {
    const field = clause.field.trim();
    if (!field) continue;
    const val = clause.value;
    if (clause.op !== "exists" && !val.trim()) continue;

    let dslClause: Record<string, unknown>;
    switch (clause.op) {
      case "exists":
        dslClause = { exists: { field } };
        break;
      case "gte":
        dslClause = { range: { [field]: { gte: val.trim() } } };
        break;
      case "lte":
        dslClause = { range: { [field]: { lte: val.trim() } } };
        break;
      case "wildcard":
        dslClause = {
          wildcard: {
            [field]: val.includes("*") || val.includes("?") ? val : `*${val}*`,
          },
        };
        break;
      case "term":
        dslClause = { term: { [field]: val.trim() } };
        break;
      case "prefix":
        dslClause = { prefix: { [field]: val.trim() } };
        break;
      case "match_phrase":
        dslClause = { match_phrase: { [field]: val } };
        break;
      case "match":
      default:
        dslClause = { match: { [field]: val } };
        break;
    }

    if (clause.logic === "must") must.push(dslClause);
    else if (clause.logic === "should") should.push(dslClause);
    else mustNot.push(dslClause);
  }

  let query: Record<string, unknown>;
  if (must.length === 0 && should.length === 0 && mustNot.length === 0) {
    query = { match_all: {} };
  } else {
    const boolObj: Record<string, unknown> = {};
    if (must.length > 0) boolObj.must = must;
    if (should.length > 0) {
      boolObj.should = should;
      if (must.length === 0) boolObj.minimum_should_match = 1;
    }
    if (mustNot.length > 0) boolObj.must_not = mustNot;
    query = { bool: boolObj };
  }

  const body: Record<string, unknown> = {
    from: Math.max(0, params.from),
    size: Math.max(1, Math.min(500, params.size)),
    track_total_hits: true,
    query,
  };

  if (params.sortField && params.sortField.trim()) {
    body.sort = [{ [params.sortField.trim()]: { order: params.sortOrder ?? "desc" } }];
  }

  return JSON.stringify(body, null, 2);
}

/** 解析 Elasticsearch `_search` 响应 JSON 为表格友好的命中行与自动推导列清单。 */
export function parseEsSearchHits(rawBody: string): EsParsedSearchResult | null {
  try {
    const parsed = JSON.parse(rawBody) as Record<string, unknown>;
    const hitsObj = parsed.hits as Record<string, unknown> | undefined;
    if (!hitsObj || !Array.isArray(hitsObj.hits)) {
      return null;
    }

    let total = 0;
    let totalRelation = "eq";
    if (typeof hitsObj.total === "number") {
      total = hitsObj.total;
    } else if (hitsObj.total && typeof hitsObj.total === "object") {
      const tObj = hitsObj.total as Record<string, unknown>;
      total = typeof tObj.value === "number" ? tObj.value : 0;
      totalRelation = typeof tObj.relation === "string" ? tObj.relation : "eq";
    }

    const colSet = new Set<string>();
    const hits: EsHitRow[] = [];
    for (const item of hitsObj.hits) {
      if (!item || typeof item !== "object") continue;
      const rec = item as Record<string, unknown>;
      const source =
        rec._source && typeof rec._source === "object" && !Array.isArray(rec._source)
          ? (rec._source as Record<string, unknown>)
          : {};
      for (const k of Object.keys(source)) {
        colSet.add(k);
      }
      hits.push({
        index: typeof rec._index === "string" ? rec._index : "",
        id: typeof rec._id === "string" ? rec._id : String(rec._id ?? ""),
        score: typeof rec._score === "number" ? rec._score : null,
        source,
      });
    }

    return {
      total,
      totalRelation,
      tookMs: typeof parsed.took === "number" ? parsed.took : 0,
      hits,
      columns: Array.from(colSet).slice(0, 40),
    };
  } catch {
    return null;
  }
}

/** 将字节数格式化为人类易读存储体积。 */
export function formatEsBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val >= 100 || idx === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[idx]}`;
}

/** 将 `_source` 单元格值转为紧凑可读字符串。 */
export function formatEsCellValue(val: unknown): string {
  if (val === null || val === undefined) return "";
  if (typeof val === "string") return val;
  if (typeof val === "number" || typeof val === "boolean") return String(val);
  try {
    return JSON.stringify(val);
  } catch {
    return String(val);
  }
}
