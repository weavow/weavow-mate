---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 安全、凭据与执行护栏规范

## 1. 凭据零明文落盘（macOS Keychain 隔离）

- **元数据与密文严格分离**：
  - 本地 SQLite（`~/Library/Application Support/com.weavow.mate/weavow.db`）仅存储非敏感连接元数据（连接名、分组、主机、端口、用户名、环境标签、TLS 选项）与逻辑引用键 `SecretRef`；
  - 所有密码、SSH 私钥口令、内联导入的私钥内容、数据库/Redis 密码与访问 Token **必须**经 `wa-core::SecretStore` Trait 写入 **macOS Keychain**（Service 固定为 `com.weavow.mate.credentials`）；
  - 严禁将任何明文凭据存入 SQLite、JSON 配置文件、前端 Zustand 持久化存储或 `localStorage`。
- **内存凭据最小留存**：
  - 内存中的敏感字符串优先使用 `secrecy::SecretString` / `zeroize::ZeroizeOnDrop` 封装，避免在 `Debug` 输出中被意外打印，使用完毕尽快释放；
  - 禁止通过 IPC 将明文密码回传给前端渲染（前端编辑表单仅显示“已设置/留空保持不变”状态，用户重输时单向提交到 Rust 写入 Keychain）。
- **配置导入导出脱敏**：默认导出的连接配置 JSON **不含**任何密文；后续如需加密备份导出，必须强制用户设置独立导出密码并使用 Argon2id + AES-256-GCM 加密。

## 2. SSH 与 SFTP 安全基线

- **Host Key 指纹校验**：
  - 默认启用 TOFU（Trust On First Use）+ 本地 `known_hosts` 校验（兼容读取 `~/.ssh/known_hosts` 与应用受管 `known_hosts` 表）；
  - 首次连接展示远端算法与 SHA-256 指纹供用户确认；若主机指纹发生变更，默认**阻断连接**并强警告中间人风险，严禁静默跳过校验。
- **私钥读取最小权限**：支持引用用户本地 `~/.ssh/` 私钥路径或通过 macOS `ssh-agent`（`SSH_AUTH_SOCK`）认证，不擅自复制私钥明文到应用目录。
- **SFTP 路径安全**：
  - 本地下载目录与远端路径拼接必须做规范化校验，防御路径穿越（`..`）与恶意远端文件名覆盖本地预期目录外文件；
  - 临时下载文件写入 `.weavow.part` 并在完整校验后原子重命名，避免中断产生静默损坏文件。
- **SSH 隧道访问限定**：通过 `wa-ssh` 为 MySQL/PostgreSQL/Redis 建立的本地端口转发，默认仅监听回环地址 `127.0.0.1:0`（随机空闲端口），严禁绑定 `0.0.0.0` 暴露到局域网。

## 3. 数据库与 Redis 安全执行护栏

- **环境标签（Environment Tag）**：每个连接可标记 `DEV` / `STAGING` / `PROD`（配清晰颜色标识：绿/黄/红），在标签页、窗口顶部与 SQL 编辑器显著提示。
- **只读模式（Read-Only Mode）**：支持按连接开启只读模式（PostgreSQL `default_transaction_read_only = on` / MySQL `SET SESSION TRANSACTION READ ONLY` + 客户端语句预检双重拦截）。
- **危险操作预检与二次确认**：
  - 对标记为 `PROD`（或用户开启全局护栏）的连接，Rust 侧在执行前对语句做词法/语法预检：
    - SQL：检测 `DROP`、`TRUNCATE`、`ALTER` 以及缺少 `WHERE` 条件的 `DELETE` / `UPDATE`；
    - Redis：检测 `FLUSHALL`、`FLUSHDB`、`CONFIG`、`SHUTDOWN`、`DEBUG`、`EVAL`、`KEYS *`（建议使用 `SCAN` 替代）。
  - 命中规则且未携带本次确认 Token 时，直接返回 `WA_DB_SAFETY_BLOCKED` / `WA_REDIS_SAFETY_BLOCKED`，由前端弹出明确影响确认弹窗，确认后携带一次性 `confirmToken` 重新提交执行。
- **TLS 证书校验**：默认校验服务端 TLS 证书；允许针对自签证书显式导入自定义 CA，仅在用户勾选“跳过证书校验（仅测试）”时才降级并展示警告标识。

## 4. Tauri 2 桌面壳安全基线

- **严格 CSP（Content Security Policy）**：在 `tauri.conf.json` 中禁止不安全的远程脚本加载与任意外部 `eval`，前端仅加载打包静态资源。
- **最小 Capabilities**：按窗口显式声明所需 Tauri 权限（如剪贴板、文件选择对话框、窗口控制），严禁向前端开放无约束的任意 Shell 执行或全盘文件系统直写能力。
- **本地开发小工具隐私保护**：JSON 格式化、JWT 解码、Base64/Hash/正则/Diff 等所有工具 **100% 本地离线计算**，严禁向任何第三方公网接口发送用户数据。
