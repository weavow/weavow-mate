import { describe, expect, it } from "vitest";
import {
  buildEsSearchDsl,
  formatEsBytes,
  parseEsSearchHits,
} from "@/modules/es/esQueryUtils";

describe("Elasticsearch query DSL builder & hit parser", () => {
  it("builds match_all query when clauses are empty and supports sort", () => {
    const raw = buildEsSearchDsl({
      clauses: [],
      sortField: "created_at",
      sortOrder: "desc",
      from: 20,
      size: 50,
    });
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    expect(parsed.from).toBe(20);
    expect(parsed.size).toBe(50);
    expect(parsed.query).toEqual({ match_all: {} });
    expect(parsed.sort).toEqual([{ created_at: { order: "desc" } }]);
  });

  it("builds bool query with must, should, must_not, range, wildcard, and exists", () => {
    const raw = buildEsSearchDsl({
      clauses: [
        { id: "1", logic: "must", field: "status", op: "term", value: "PAID" },
        { id: "2", logic: "must", field: "amount", op: "gte", value: "100" },
        { id: "3", logic: "should", field: "title", op: "wildcard", value: "order" },
        { id: "4", logic: "must_not", field: "deleted_at", op: "exists", value: "" },
      ],
      from: 0,
      size: 20,
    });
    const parsed = JSON.parse(raw) as { query: { bool: Record<string, unknown[]> } };
    expect(parsed.query.bool.must).toEqual([
      { term: { status: "PAID" } },
      { range: { amount: { gte: "100" } } },
    ]);
    expect(parsed.query.bool.should).toEqual([{ wildcard: { title: "*order*" } }]);
    expect(parsed.query.bool.must_not).toEqual([{ exists: { field: "deleted_at" } }]);
  });

  it("parses both ES 8 object total and ES 6 numeric total search hits", () => {
    const es8 = parseEsSearchHits(
      JSON.stringify({
        took: 14,
        hits: {
          total: { value: 1200, relation: "eq" },
          hits: [
            { _index: "orders", _id: "101", _score: 1.5, _source: { region: "cn", amount: 99 } },
          ],
        },
      }),
    );
    expect(es8?.total).toBe(1200);
    expect(es8?.tookMs).toBe(14);
    expect(es8?.columns).toEqual(["region", "amount"]);
    expect(es8?.hits[0]?.id).toBe("101");

    const es6 = parseEsSearchHits(
      JSON.stringify({
        took: 3,
        hits: { total: 42, hits: [] },
      }),
    );
    expect(es6?.total).toBe(42);
    expect(formatEsBytes(1536)).toBe("1.50 KiB");
  });
});
