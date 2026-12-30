import { useEffect, useState } from "react";
import { CheckCircle2, KeyRound, Loader2, Shield, Trash2, Wifi, X } from "lucide-react";
import { deleteSecretRef, getConnection, testConnection } from "@/lib/ipc/api";
import { normalizeIpcError } from "@/lib/ipc/client";
import type {
  ConnectionKind,
  ConnectionOptions,
  EnvironmentTag,
  EsAuthMethod,
  KafkaSaslMechanism,
  RedisTopology,
  SaveConnectionInput,
  SshAuthMethod,
  TlsMode,
} from "@/lib/ipc/types";
import { useAppStore } from "@/stores/useAppStore";

const DEFAULT_PORT: Record<ConnectionKind, number> = {
  SSH: 22,
  MYSQL: 3306,
  POSTGRESQL: 5432,
  REDIS: 6379,
  ELASTICSEARCH: 9200,
  KAFKA: 9092,
};

function secretFieldForKind(kind: ConnectionKind, sshAuth: SshAuthMethod): string {
  switch (kind) {
    case "SSH":
      return sshAuth === "PRIVATE_KEY" ? "ssh_passphrase" : "ssh_password";
    case "MYSQL":
    case "POSTGRESQL":
      return "db_password";
    case "REDIS":
      return "redis_password";
    case "ELASTICSEARCH":
      return "es_secret";
    case "KAFKA":
      return "kafka_password";
  }
}

/**
 * 统一连接配置新建 / 编辑弹窗（支持 SSH、MySQL、PostgreSQL、Redis）。
 *
 * 严格执行零明文原则：密码仅单向提交至 Rust 写入 macOS Keychain，编辑时仅显示是否已存。
 */
export function ConnectionModal() {
  const modal = useAppStore((s) => s.connectionModal);
  const closeModal = useAppStore((s) => s.closeConnectionModal);
  const groups = useAppStore((s) => s.groups);
  const connections = useAppStore((s) => s.connections);
  const upsertConnection = useAppStore((s) => s.upsertConnection);
  const notify = useAppStore((s) => s.notify);
  const notifyError = useAppStore((s) => s.notifyError);

  const [loadingDetail, setLoadingDetail] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; text: string } | null>(null);

  const [kind, setKind] = useState<ConnectionKind>("SSH");
  const [name, setName] = useState("");
  const [groupId, setGroupId] = useState("");
  const [environmentTag, setEnvironmentTag] = useState<EnvironmentTag>("DEV");
  const [readOnly, setReadOnly] = useState(false);
  const [host, setHost] = useState("127.0.0.1");
  const [port, setPort] = useState<number>(22);
  const [username, setUsername] = useState("");
  const [sshTunnelId, setSshTunnelId] = useState("");

  // 协议扩展选项
  const [sshAuthMethod, setSshAuthMethod] = useState<SshAuthMethod>("PRIVATE_KEY");
  const [privateKeyPath, setPrivateKeyPath] = useState("~/.ssh/id_ed25519");
  const [jumpHostId, setJumpHostId] = useState("");
  const [defaultDatabase, setDefaultDatabase] = useState("");
  const [defaultSchema, setDefaultSchema] = useState("public");
  const [tlsMode, setTlsMode] = useState<TlsMode>("DISABLED");
  const [redisDbIndex, setRedisDbIndex] = useState(0);
  const [redisTopology, setRedisTopology] = useState<RedisTopology>("STANDALONE");
  const [esAuthMethod, setEsAuthMethod] = useState<EsAuthMethod>("NONE");
  const [esBasePath, setEsBasePath] = useState("");
  const [kafkaSaslMechanism, setKafkaSaslMechanism] = useState<KafkaSaslMechanism>("NONE");
  const [kafkaBootstrapServers, setKafkaBootstrapServers] = useState("");

  // 单向密文输入与既有钥匙串引用状态
  const [secretInput, setSecretInput] = useState("");
  const [existingSecretRefs, setExistingSecretRefs] = useState<Record<string, string>>({});

  const sshCandidates = connections.filter(
    (c) => c.kind === "SSH" && c.id !== modal.editingId,
  );

  useEffect(() => {
    if (!modal.open) {
      return;
    }
    setTestResult(null);
    setSecretInput("");

    if (!modal.editingId) {
      const initKind = modal.defaultKind ?? "SSH";
      setKind(initKind);
      setName("");
      setGroupId("");
      setEnvironmentTag("DEV");
      setReadOnly(false);
      setHost("127.0.0.1");
      setPort(DEFAULT_PORT[initKind]);
      setUsername(initKind === "POSTGRESQL" ? "postgres" : initKind === "MYSQL" ? "root" : "");
      setSshTunnelId("");
      setSshAuthMethod("PRIVATE_KEY");
      setPrivateKeyPath("~/.ssh/id_ed25519");
      setJumpHostId("");
      setDefaultDatabase("");
      setDefaultSchema("public");
      setTlsMode("DISABLED");
      setRedisDbIndex(0);
      setRedisTopology("STANDALONE");
      setEsAuthMethod("NONE");
      setEsBasePath("");
      setKafkaSaslMechanism("NONE");
      setKafkaBootstrapServers("");
      setExistingSecretRefs({});
      return;
    }

    let canceled = false;
    setLoadingDetail(true);
    void getConnection(modal.editingId)
      .then((detail) => {
        if (canceled) return;
        setKind(detail.kind);
        setName(detail.name);
        setGroupId(detail.groupId ?? "");
        setEnvironmentTag(detail.environmentTag);
        setReadOnly(detail.readOnly);
        setHost(detail.host);
        setPort(detail.port);
        setUsername(detail.username ?? "");
        setSshTunnelId(detail.sshTunnelConnectionId ?? "");
        setExistingSecretRefs(detail.secretRefs);

        if (detail.options.kind === "SSH") {
          setSshAuthMethod(detail.options.authMethod);
          setPrivateKeyPath(detail.options.privateKeyPath ?? "");
          setJumpHostId(detail.options.jumpHostConnectionId ?? "");
        } else if (detail.options.kind === "MYSQL") {
          setDefaultDatabase(detail.options.defaultDatabase ?? "");
          setTlsMode(detail.options.tlsMode);
        } else if (detail.options.kind === "POSTGRESQL") {
          setDefaultDatabase(detail.options.defaultDatabase ?? "");
          setDefaultSchema(detail.options.defaultSchema ?? "public");
          setTlsMode(detail.options.tlsMode);
        } else if (detail.options.kind === "REDIS") {
          setRedisDbIndex(detail.options.dbIndex);
          setRedisTopology(detail.options.topology);
          setTlsMode(detail.options.tlsMode);
        } else if (detail.options.kind === "ELASTICSEARCH") {
          setEsAuthMethod(detail.options.authMethod);
          setEsBasePath(detail.options.basePath ?? "");
          setTlsMode(detail.options.tlsMode);
        } else if (detail.options.kind === "KAFKA") {
          setKafkaSaslMechanism(detail.options.saslMechanism);
          setKafkaBootstrapServers(detail.options.bootstrapServers ?? "");
          setTlsMode(detail.options.tlsMode);
        }
      })
      .catch((err) => {
        if (!canceled) {
          notifyError(err, "加载连接详情失败");
          closeModal();
        }
      })
      .finally(() => {
        if (!canceled) setLoadingDetail(false);
      });

    return () => {
      canceled = true;
    };
  }, [modal.open, modal.editingId, modal.defaultKind, closeModal, notifyError]);

  if (!modal.open) {
    return null;
  }

  const buildPayload = (): SaveConnectionInput => {
    let options: ConnectionOptions;
    if (kind === "SSH") {
      options = {
        kind: "SSH",
        authMethod: sshAuthMethod,
        privateKeyPath:
          sshAuthMethod === "PRIVATE_KEY" && privateKeyPath.trim()
            ? privateKeyPath.trim()
            : undefined,
        jumpHostConnectionId: jumpHostId || undefined,
      };
    } else if (kind === "MYSQL") {
      options = {
        kind: "MYSQL",
        defaultDatabase: defaultDatabase.trim() || undefined,
        tlsMode,
      };
    } else if (kind === "POSTGRESQL") {
      options = {
        kind: "POSTGRESQL",
        defaultDatabase: defaultDatabase.trim() || undefined,
        defaultSchema: defaultSchema.trim() || undefined,
        tlsMode,
      };
    } else if (kind === "REDIS") {
      options = {
        kind: "REDIS",
        dbIndex: redisDbIndex,
        topology: redisTopology,
        tlsMode,
      };
    } else if (kind === "ELASTICSEARCH") {
      options = {
        kind: "ELASTICSEARCH",
        authMethod: esAuthMethod,
        tlsMode,
        basePath: esBasePath.trim() || undefined,
      };
    } else {
      options = {
        kind: "KAFKA",
        bootstrapServers: kafkaBootstrapServers.trim() || undefined,
        saslMechanism: kafkaSaslMechanism,
        tlsMode,
      };
    }

    return {
      id: modal.editingId,
      groupId: groupId || undefined,
      kind,
      name: name.trim(),
      environmentTag,
      readOnly,
      host: host.trim(),
      port: Number(port),
      username: username.trim() || undefined,
      sshTunnelConnectionId: kind === "SSH" ? undefined : sshTunnelId || undefined,
      options,
    };
  };

  const handleKindChange = (nextKind: ConnectionKind) => {
    setKind(nextKind);
    setPort(DEFAULT_PORT[nextKind]);
    setTestResult(null);
  };

  const handleTest = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      const res = await testConnection(buildPayload());
      setTestResult({ ok: res.reachable, text: res.summary });
    } catch (err) {
      const normalized = normalizeIpcError(err);
      setTestResult({ ok: false, text: `${normalized.code}: ${normalized.message}` });
    } finally {
      setTesting(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      const secrets: Record<string, string> = {};
      if (
        secretInput.length > 0 &&
        !(kind === "SSH" && sshAuthMethod === "AGENT") &&
        !(kind === "ELASTICSEARCH" && esAuthMethod === "NONE") &&
        !(kind === "KAFKA" && kafkaSaslMechanism === "NONE")
      ) {
        secrets[secretFieldForKind(kind, sshAuthMethod)] = secretInput;
      }
      await upsertConnection(buildPayload(), secrets);
      closeModal();
    } catch (err) {
      notifyError(err, "保存连接失败");
    } finally {
      setSaving(false);
    }
  };

  const activeSecretField = secretFieldForKind(kind, sshAuthMethod);
  const existingSecretRef = existingSecretRefs[activeSecretField];

  const handleClearSecret = async () => {
    if (!existingSecretRef) return;
    try {
      await deleteSecretRef(existingSecretRef);
      const next = { ...existingSecretRefs };
      delete next[activeSecretField];
      setExistingSecretRefs(next);
      notify({ tone: "info", title: "已从 macOS 钥匙串清除该项凭据" });
    } catch (err) {
      notifyError(err, "清除钥匙串凭据失败");
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[2px]">
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="flex max-h-[88vh] w-full max-w-xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: "var(--wa-surface)", borderColor: "var(--wa-border)" }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <div className="flex items-center gap-2 text-sm font-semibold">
            <Shield className="h-4 w-4 text-blue-500" />
            <span>{modal.editingId ? "编辑连接配置" : "新建远程连接"}</span>
          </div>
          <button
            type="button"
            onClick={closeModal}
            className="rounded p-1 opacity-70 hover:opacity-100"
            aria-label="关闭弹窗"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {loadingDetail ? (
          <div className="flex items-center justify-center py-12 text-xs opacity-70">
            <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            加载连接配置...
          </div>
        ) : (
          <div className="space-y-3.5 overflow-y-auto p-4 text-xs">
            {/* 协议切换 */}
            <div className="grid grid-cols-6 gap-1.5">
              {(
                ["SSH", "MYSQL", "POSTGRESQL", "REDIS", "ELASTICSEARCH", "KAFKA"] as ConnectionKind[]
              ).map((item) => (
                <button
                  key={item}
                  type="button"
                  disabled={Boolean(modal.editingId)}
                  onClick={() => handleKindChange(item)}
                  className={`rounded-lg border px-1.5 py-1.5 font-medium transition ${
                    kind === item
                      ? "border-blue-500 bg-blue-500/15 text-blue-600 dark:text-blue-300"
                      : "opacity-75 hover:opacity-100"
                  } disabled:cursor-not-allowed`}
                  style={kind === item ? undefined : { borderColor: "var(--wa-border)" }}
                >
                  {item === "POSTGRESQL"
                    ? "PG"
                    : item === "MYSQL"
                      ? "MySQL"
                      : item === "ELASTICSEARCH"
                        ? "ES"
                        : item === "KAFKA"
                          ? "Kafka"
                          : item}
                </button>
              ))}
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block font-medium">连接名称 *</label>
                <input
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="例如：生产订单 MySQL 只读"
                  className="w-full rounded-lg border px-2.5 py-1.5 outline-none focus:ring-2 focus:ring-blue-500/40"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
              <div>
                <label className="mb-1 block font-medium">环境标签</label>
                <div className="grid grid-cols-3 gap-1">
                  {(["DEV", "STAGING", "PROD"] as EnvironmentTag[]).map((env) => (
                    <button
                      key={env}
                      type="button"
                      onClick={() => setEnvironmentTag(env)}
                      className={`rounded-lg border py-1.5 text-[11px] font-semibold transition ${
                        environmentTag === env
                          ? env === "PROD"
                            ? "border-rose-500 bg-rose-500/15 text-rose-600 dark:text-rose-300"
                            : env === "STAGING"
                              ? "border-amber-500 bg-amber-500/15 text-amber-700 dark:text-amber-300"
                              : "border-emerald-500 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                          : "opacity-70"
                      }`}
                      style={
                        environmentTag === env ? undefined : { borderColor: "var(--wa-border)" }
                      }
                    >
                      {env}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            <div className="grid grid-cols-12 gap-3">
              <div className="col-span-8">
                <label className="mb-1 block font-medium">主机地址 *</label>
                <input
                  required
                  value={host}
                  onChange={(e) => setHost(e.target.value)}
                  placeholder="10.0.0.10 或 db.internal"
                  className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none focus:ring-2 focus:ring-blue-500/40"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
              <div className="col-span-4">
                <label className="mb-1 block font-medium">端口 *</label>
                <input
                  required
                  type="number"
                  min={1}
                  max={65535}
                  value={port}
                  onChange={(e) => setPort(Number(e.target.value))}
                  className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none focus:ring-2 focus:ring-blue-500/40"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block font-medium">用户名</label>
                <input
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  placeholder={
                    kind === "REDIS"
                      ? "默认可留空（ACL 选填）"
                      : kind === "ELASTICSEARCH"
                        ? "elastic（无认证 / Token 可留空）"
                        : kind === "KAFKA"
                          ? "SASL 用户名（无认证可留空）"
                          : "root / postgres"
                  }
                  className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none focus:ring-2 focus:ring-blue-500/40"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
              <div>
                <label className="mb-1 block font-medium">所属分组</label>
                <select
                  value={groupId}
                  onChange={(e) => setGroupId(e.target.value)}
                  className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                >
                  <option value="">未分组</option>
                  {groups.map((g) => (
                    <option key={g.id} value={g.id}>
                      {g.name}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            {/* 协议专属配置 */}
            {kind === "SSH" ? (
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block font-medium">SSH 认证方式</label>
                  <select
                    value={sshAuthMethod}
                    onChange={(e) => setSshAuthMethod(e.target.value as SshAuthMethod)}
                    className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  >
                    <option value="PRIVATE_KEY">本地私钥文件（~/.ssh）</option>
                    <option value="PASSWORD">密码认证</option>
                    <option value="AGENT">macOS ssh-agent</option>
                  </select>
                </div>
                <div>
                  <label className="mb-1 block font-medium">跳板机（ProxyJump）</label>
                  <select
                    value={jumpHostId}
                    onChange={(e) => setJumpHostId(e.target.value)}
                    className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  >
                    <option value="">直连（无跳板机）</option>
                    {sshCandidates.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name} ({c.host})
                      </option>
                    ))}
                  </select>
                </div>
                {sshAuthMethod === "PRIVATE_KEY" && (
                  <div className="col-span-2">
                    <label className="mb-1 block font-medium">私钥文件路径</label>
                    <input
                      value={privateKeyPath}
                      onChange={(e) => setPrivateKeyPath(e.target.value)}
                      placeholder="~/.ssh/id_ed25519"
                      className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                      style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                    />
                  </div>
                )}
              </div>
            ) : (
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block font-medium">经 SSH 隧道连接</label>
                  <select
                    value={sshTunnelId}
                    onChange={(e) => setSshTunnelId(e.target.value)}
                    className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  >
                    <option value="">直连（无隧道）</option>
                    {sshCandidates.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name} ({c.host}:{c.port})
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="mb-1 block font-medium">TLS 模式</label>
                  <select
                    value={tlsMode}
                    onChange={(e) => setTlsMode(e.target.value as TlsMode)}
                    className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                    style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                  >
                    <option value="DISABLED">关闭</option>
                    <option value="REQUIRED">启用 TLS</option>
                    <option value="VERIFY_FULL">严格校验证书与主机名</option>
                    <option value="INSECURE_SKIP_VERIFY">跳过证书校验（仅测试）</option>
                  </select>
                </div>

                {(kind === "MYSQL" || kind === "POSTGRESQL") && (
                  <>
                    <div>
                      <label className="mb-1 block font-medium">默认数据库</label>
                      <input
                        value={defaultDatabase}
                        onChange={(e) => setDefaultDatabase(e.target.value)}
                        placeholder={kind === "POSTGRESQL" ? "postgres" : "选填"}
                        className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      />
                    </div>
                    {kind === "POSTGRESQL" && (
                      <div>
                        <label className="mb-1 block font-medium">默认 Schema</label>
                        <input
                          value={defaultSchema}
                          onChange={(e) => setDefaultSchema(e.target.value)}
                          placeholder="public"
                          className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                          style={{
                            backgroundColor: "var(--wa-bg)",
                            borderColor: "var(--wa-border)",
                          }}
                        />
                      </div>
                    )}
                  </>
                )}

                {kind === "REDIS" && (
                  <>
                    <div>
                      <label className="mb-1 block font-medium">默认 DB 索引</label>
                      <input
                        type="number"
                        min={0}
                        max={15}
                        value={redisDbIndex}
                        onChange={(e) => setRedisDbIndex(Number(e.target.value))}
                        className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      />
                    </div>
                    <div>
                      <label className="mb-1 block font-medium">部署拓扑</label>
                      <select
                        value={redisTopology}
                        onChange={(e) => setRedisTopology(e.target.value as RedisTopology)}
                        className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      >
                        <option value="STANDALONE">Standalone 单机</option>
                        <option value="SENTINEL">Sentinel 哨兵</option>
                        <option value="CLUSTER">Cluster 集群</option>
                      </select>
                    </div>
                  </>
                )}
                {kind === "ELASTICSEARCH" && (
                  <>
                    <div>
                      <label className="mb-1 block font-medium">认证方式</label>
                      <select
                        value={esAuthMethod}
                        onChange={(e) => setEsAuthMethod(e.target.value as EsAuthMethod)}
                        className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      >
                        <option value="NONE">无认证（No Auth）</option>
                        <option value="BASIC">Basic Auth（用户名 + 密码）</option>
                        <option value="API_KEY">API Key（Authorization: ApiKey）</option>
                        <option value="BEARER">Bearer Token</option>
                      </select>
                    </div>
                    <div>
                      <label className="mb-1 block font-medium">路径前缀（可选）</label>
                      <input
                        value={esBasePath}
                        onChange={(e) => setEsBasePath(e.target.value)}
                        placeholder="留空或如 /es"
                        className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      />
                    </div>
                  </>
                )}
                {kind === "KAFKA" && (
                  <>
                    <div>
                      <label className="mb-1 block font-medium">SASL 认证机制</label>
                      <select
                        value={kafkaSaslMechanism}
                        onChange={(e) =>
                          setKafkaSaslMechanism(e.target.value as KafkaSaslMechanism)
                        }
                        className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      >
                        <option value="NONE">无认证（PLAINTEXT / 纯 TLS）</option>
                        <option value="PLAIN">SASL / PLAIN</option>
                        <option value="SCRAM_SHA256">SASL / SCRAM-SHA-256</option>
                        <option value="SCRAM_SHA512">SASL / SCRAM-SHA-512</option>
                      </select>
                    </div>
                    <div>
                      <label className="mb-1 block font-medium">附加 Bootstrap 节点（可选）</label>
                      <input
                        value={kafkaBootstrapServers}
                        onChange={(e) => setKafkaBootstrapServers(e.target.value)}
                        placeholder="10.0.0.11:9092,10.0.0.12:9092"
                        className="font-mono-code w-full rounded-lg border px-2.5 py-1.5 outline-none"
                        style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                      />
                    </div>
                  </>
                )}
              </div>
            )}

            {/* 单向 macOS Keychain 凭据区 */}
            {!(kind === "SSH" && sshAuthMethod === "AGENT") &&
              !(kind === "ELASTICSEARCH" && esAuthMethod === "NONE") &&
              !(kind === "KAFKA" && kafkaSaslMechanism === "NONE") && (
              <div
                className="rounded-lg border p-3"
                style={{ backgroundColor: "var(--wa-surface-muted)", borderColor: "var(--wa-border)" }}
              >
                <div className="mb-1.5 flex items-center justify-between">
                  <span className="flex items-center gap-1.5 font-medium">
                    <KeyRound className="h-3.5 w-3.5 text-emerald-500" />
                    {kind === "SSH" && sshAuthMethod === "PRIVATE_KEY"
                      ? "私钥口令（Passphrase，选填）"
                      : kind === "ELASTICSEARCH" && esAuthMethod === "API_KEY"
                        ? "Elasticsearch API Key（仅写入 macOS Keychain）"
                        : kind === "ELASTICSEARCH" && esAuthMethod === "BEARER"
                          ? "Bearer Token（仅写入 macOS Keychain）"
                          : "访问密码（仅写入 macOS Keychain）"}
                  </span>
                  {existingSecretRef && (
                    <button
                      type="button"
                      onClick={() => void handleClearSecret()}
                      className="inline-flex items-center gap-1 text-[11px] text-rose-500 hover:underline"
                    >
                      <Trash2 className="h-3 w-3" />
                      清除已存凭据
                    </button>
                  )}
                </div>
                <input
                  type="password"
                  value={secretInput}
                  onChange={(e) => setSecretInput(e.target.value)}
                  placeholder={
                    existingSecretRef
                      ? "••••••••（已托管于 macOS 钥匙串，留空保持不变）"
                      : "输入密码，绝不写入本地 SQLite 文件"
                  }
                  className="w-full rounded-lg border px-2.5 py-1.5 outline-none focus:ring-2 focus:ring-blue-500/40"
                  style={{ backgroundColor: "var(--wa-bg)", borderColor: "var(--wa-border)" }}
                />
              </div>
            )}

            {/* 只读保护开关 */}
            {kind !== "SSH" && (
              <label className="flex cursor-pointer items-center justify-between rounded-lg border px-3 py-2" style={{ borderColor: "var(--wa-border)" }}>
                <div>
                  <div className="font-medium">只读保护模式（Read-Only）</div>
                  <div className="text-[11px]" style={{ color: "var(--wa-text-muted)" }}>
                    开启后自动拒绝所有数据修改与结构变更操作，推荐用于生产库排查
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={readOnly}
                  onChange={(e) => setReadOnly(e.target.checked)}
                  className="h-4 w-4 accent-blue-600"
                />
              </label>
            )}

            {testResult && (
              <div
                className={`flex items-start gap-2 rounded-lg border p-2.5 text-[11px] ${
                  testResult.ok
                    ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                    : "border-rose-500/40 bg-rose-500/10 text-rose-700 dark:text-rose-300"
                }`}
              >
                <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                <span className="select-text">{testResult.text}</span>
              </div>
            )}
          </div>
        )}

        <div
          className="flex items-center justify-between border-t px-4 py-3"
          style={{ borderColor: "var(--wa-border)" }}
        >
          <button
            type="button"
            disabled={testing || loadingDetail}
            onClick={() => void handleTest()}
            className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium hover:opacity-80 disabled:opacity-40"
            style={{ borderColor: "var(--wa-border)" }}
          >
            {testing ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Wifi className="h-3.5 w-3.5" />}
            测试连通性
          </button>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={closeModal}
              className="rounded-lg border px-3 py-1.5 text-xs font-medium hover:opacity-80"
              style={{ borderColor: "var(--wa-border)" }}
            >
              取消
            </button>
            <button
              type="submit"
              disabled={saving || loadingDetail}
              className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-blue-500 disabled:opacity-40"
            >
              {saving && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              保存配置
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
