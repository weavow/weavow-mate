import { describe, expect, it } from "vitest";
import {
  formatKafkaBytes,
  formatKafkaConfigHint,
  formatKafkaTimestamp,
  tryFormatKafkaJson,
} from "@/modules/kafka/kafkaUtils";

describe("kafkaUtils", () => {
  it("formats JSON payloads cleanly and preserves plain text", () => {
    const json = tryFormatKafkaJson('{"orderId":1001,"paid":true}');
    expect(json.isJson).toBe(true);
    expect(json.formatted).toContain('\n  "orderId": 1001');

    const plain = tryFormatKafkaJson("plain-log-line");
    expect(plain.isJson).toBe(false);
    expect(plain.formatted).toBe("plain-log-line");
  });

  it("formats byte sizes and Kafka config hints", () => {
    expect(formatKafkaBytes(512)).toBe("512 B");
    expect(formatKafkaBytes(2048)).toBe("2.0 KiB");
    expect(formatKafkaConfigHint("retention.ms", "604800000")).toBe("7d");
    expect(formatKafkaConfigHint("max.message.bytes", "1048576")).toBe("1.0 MiB");
    expect(formatKafkaConfigHint("cleanup.policy", "delete")).toBeNull();
  });

  it("handles invalid and valid timestamps", () => {
    expect(formatKafkaTimestamp(-1)).toBe("-");
    expect(formatKafkaTimestamp(1735000000000)).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3}$/);
  });
});
