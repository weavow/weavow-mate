/**
 * Kafka 可视化客户端 IPC 封装（对应 `src-tauri/src/commands/kafka.rs`）。
 */

import { invokeIpc } from "@/lib/ipc/client";
import type { EnvironmentTag } from "@/lib/ipc/types";

export interface KafkaSessionInfo {
  sessionId: string;
  connectionId: string;
  clusterId?: string;
  controllerId: number;
  brokerCount: number;
  topicCount: number;
  bootstrapDisplay: string;
  viaSshTunnel: boolean;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
}

export interface KafkaBrokerInfo {
  nodeId: number;
  host: string;
  port: number;
  rack?: string;
  isController: boolean;
}

export interface KafkaClusterOverview {
  clusterId?: string;
  controllerId: number;
  brokers: KafkaBrokerInfo[];
  topicCount: number;
  internalTopicCount: number;
  totalPartitions: number;
  underReplicatedPartitions: number;
  offlinePartitions: number;
  apiVersionCount: number;
}

export interface KafkaTopicSummary {
  name: string;
  isInternal: boolean;
  partitionCount: number;
  replicationFactor: number;
  underReplicatedPartitions: number;
  totalMessages?: number;
}

export interface KafkaPartitionInfo {
  partition: number;
  leader: number;
  replicas: number[];
  isr: number[];
  offlineReplicas: number[];
  lowWatermark: number;
  highWatermark: number;
  messageCount: number;
}

export interface KafkaConfigEntry {
  name: string;
  value?: string;
  isDefault: boolean;
  isSensitive: boolean;
  isReadOnly: boolean;
  source: string;
}

export interface KafkaTopicDetail {
  name: string;
  isInternal: boolean;
  partitions: KafkaPartitionInfo[];
  configs: KafkaConfigEntry[];
  totalMessages: number;
}

export interface KafkaMessageHeader {
  key: string;
  value?: string;
}

export interface KafkaCreateTopicInput {
  name: string;
  numPartitions: number;
  replicationFactor: number;
  configs?: KafkaMessageHeader[];
}

export type KafkaStartOffsetMode = "LATEST" | "EARLIEST" | "OFFSET" | "TIMESTAMP";

export interface KafkaMessageRecord {
  topic: string;
  partition: number;
  offset: number;
  timestampMs: number;
  key?: string;
  value?: string;
  valueIsBinary: boolean;
  valueSizeBytes: number;
  headers: KafkaMessageHeader[];
}

export interface KafkaFetchRequest {
  topic: string;
  partition?: number;
  mode: KafkaStartOffsetMode;
  offset?: number;
  timestampMs?: number;
  limit?: number;
  keyword?: string;
}

export interface KafkaFetchResult {
  topic: string;
  messages: KafkaMessageRecord[];
  scannedPartitions: number;
  elapsedMs: number;
  truncated: boolean;
}

export interface KafkaProduceRequest {
  topic: string;
  partition?: number;
  key?: string;
  value: string;
  headers?: KafkaMessageHeader[];
}

export interface KafkaProduceResult {
  topic: string;
  partition: number;
  offset: number;
  timestampMs: number;
  elapsedMs: number;
}

export interface KafkaConsumerGroupSummary {
  groupId: string;
  state: string;
  protocolType: string;
  coordinatorId: number;
}

export interface KafkaConsumerMemberInfo {
  memberId: string;
  clientId: string;
  clientHost: string;
  assignedTopics: string[];
}

export interface KafkaGroupTopicOffset {
  topic: string;
  partition: number;
  currentOffset: number;
  logEndOffset: number;
  lag: number;
}

export interface KafkaConsumerGroupDetail {
  groupId: string;
  state: string;
  protocolType: string;
  protocol: string;
  coordinatorId: number;
  members: KafkaConsumerMemberInfo[];
  offsets: KafkaGroupTopicOffset[];
  totalLag: number;
}

export function openKafkaSession(
  connectionId: string,
  oneTimeSecret?: string,
): Promise<KafkaSessionInfo> {
  return invokeIpc<KafkaSessionInfo>("kafka_session_open", {
    connectionId,
    oneTimeSecret: oneTimeSecret || undefined,
  });
}

export function closeKafkaSession(sessionId: string): Promise<void> {
  return invokeIpc<void>("kafka_session_close", { sessionId });
}

export function getKafkaClusterOverview(sessionId: string): Promise<KafkaClusterOverview> {
  return invokeIpc<KafkaClusterOverview>("kafka_cluster_overview", { sessionId });
}

export function listKafkaTopics(
  sessionId: string,
  includeInternal = false,
): Promise<KafkaTopicSummary[]> {
  return invokeIpc<KafkaTopicSummary[]>("kafka_topics_list", {
    sessionId,
    includeInternal,
  });
}

export function getKafkaTopicDetail(
  sessionId: string,
  topic: string,
): Promise<KafkaTopicDetail> {
  return invokeIpc<KafkaTopicDetail>("kafka_topic_detail", { sessionId, topic });
}

export function createKafkaTopic(
  sessionId: string,
  input: KafkaCreateTopicInput,
  confirmToken?: string,
): Promise<void> {
  return invokeIpc<void>("kafka_topic_create", {
    sessionId,
    input,
    confirmToken,
  });
}

export function deleteKafkaTopic(
  sessionId: string,
  topic: string,
  confirmToken?: string,
): Promise<void> {
  return invokeIpc<void>("kafka_topic_delete", {
    sessionId,
    topic,
    confirmToken,
  });
}

export function fetchKafkaMessages(
  sessionId: string,
  request: KafkaFetchRequest,
): Promise<KafkaFetchResult> {
  return invokeIpc<KafkaFetchResult>("kafka_messages_fetch", {
    sessionId,
    request,
  });
}

export function produceKafkaMessage(
  sessionId: string,
  request: KafkaProduceRequest,
  confirmToken?: string,
): Promise<KafkaProduceResult> {
  return invokeIpc<KafkaProduceResult>("kafka_message_produce", {
    sessionId,
    request,
    confirmToken,
  });
}

export function listKafkaConsumerGroups(
  sessionId: string,
): Promise<KafkaConsumerGroupSummary[]> {
  return invokeIpc<KafkaConsumerGroupSummary[]>("kafka_consumer_groups_list", {
    sessionId,
  });
}

export function getKafkaConsumerGroupDetail(
  sessionId: string,
  groupId: string,
): Promise<KafkaConsumerGroupDetail> {
  return invokeIpc<KafkaConsumerGroupDetail>("kafka_consumer_group_detail", {
    sessionId,
    groupId,
  });
}
