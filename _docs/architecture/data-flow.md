---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 核心数据与控制流转图

## 1. 应用启动、存储初始化与工作区恢复

```mermaid
sequenceDiagram
    participant OS as macOS / 用户
    participant Tauri as src-tauri (App Shell)
    participant Storage as wa-storage (SQLite + Keychain)
    participant UI as React Workbench (src/)

    OS->>Tauri: 启动 Weavow Mate.app
    Tauri->>Tauri: 初始化 tracing 滚动日志与 Panic Hook
    Tauri->>Storage: 打开 ~/Library/Application Support/.../weavow.db (WAL)
    Storage->>Storage: 执行内嵌版本化 SQLite Migration
    Tauri->>Tauri: 装配 AppState（各引擎 Manager + 根 CancellationToken）
    Tauri-->>UI: 创建主窗口（原生 Overlay Titlebar + 系统主题）
    UI->>Tauri: invoke("app_bootstrap")
    Tauri->>Storage: 读取设置、连接分组/脱敏元数据、上次工作区布局
    Tauri-->>UI: 返回脱敏 BootstrapSnapshot（零明文凭据）
    UI->>UI: 渲染侧边栏、恢复未关闭静态标签（SSH/DB 需用户按需重连）
```

## 2. SSH 交互终端与联动 SFTP 文件传输

```mermaid
sequenceDiagram
    participant UI as xterm.js / SFTP 面板
    participant IPC as src-tauri Commands & Channel
    participant SSH as wa-ssh (russh + russh-sftp)
    participant Vault as macOS Keychain
    participant Host as 远端 Linux 主机

    UI->>IPC: invoke("ssh_session_open", { connectionId, cols, rows, onOutput: Channel })
    IPC->>Vault: 按 SecretRef 读取密码 / 私钥口令 (SecretString)
    IPC->>SSH: 建立连接（支持 ProxyJump 多跳）并校验 Host Key
    alt 首次连接或指纹变更
        SSH-->>IPC: 返回 WA_SSH_HOST_KEY_UNTRUSTED / CHANGED + 指纹
        IPC-->>UI: 弹窗由用户核验指纹后确认写入 known_hosts
    end
    SSH->>Host: 完成认证并开启 PTY Shell Channel
    loop 实时终端交互
        UI->>IPC: invoke("ssh_session_write", { sessionId, data })
        IPC->>SSH: 写入远端 PTY Stdin
        Host-->>SSH: 持续返回 PTY Stdout 字节
        SSH->>IPC: 微批合并（8~16ms 或 16KB）经 Channel 推送
        IPC-->>UI: xterm.write(chunk)
    end
    Note over UI,Host: 用户在当前 SSH 标签一键打开联动 SFTP
    UI->>IPC: invoke("sftp_open_from_ssh", { sshSessionId })
    IPC->>SSH: 复用已认证底层连接开启 SFTP 子系统（免二次登录）
    UI->>IPC: invoke("sftp_transfer_start", { ..., onProgress: Channel })
    SSH->>Host: 固定分块流式读写（支持暂停/取消，写入 .weavow.part 后原子改名）
```

## 3. 数据库 / Redis 查询执行（含 SSH 隧道与安全护栏）

```text
1. 用户在 SQL 编辑器按下 Cmd+Enter（或 Redis CLI 执行命令）
2. 前端调用 invoke("db_query_execute", { sessionId, sql, limit, timeoutMs, confirmToken? })
3. wa-db 执行前置安全检查：
   ├─ 检查连接是否为只读模式（Read-Only）→ 写语句直接拒绝（WA_DB_READONLY_BLOCKED）
   └─ 检查连接环境是否为 PROD（或全局护栏开启）：
      └─ 词法/语法预检识别 DROP / TRUNCATE / ALTER / 无 WHERE 的 UPDATE & DELETE
         ├─ 未带有效 confirmToken → 返回 WA_DB_SAFETY_BLOCKED（附影响摘要）→ 前端弹二次确认框
         └─ 已带有效 confirmToken → 放行执行
4. 若连接配置了 SSH 隧道：
   └─ 通过 TunnelProvider（由 wa-ssh 提供）复用或拉起 127.0.0.1:<ephemeral_port> 本地转发
5. 在带超时与 CancellationToken 的上下文中向 MySQL / PostgreSQL 发起查询：
   ├─ 用户点击“停止” → invoke("db_query_cancel") → 触发 PG CancelToken / MySQL KILL QUERY
   └─ 返回列元信息 + 分页结果行（BIGINT/DECIMAL 转字符串防 JS 精度丢失，大 BLOB 截断预览）
6. 记录脱敏执行历史（仅存 SQL 与耗时/行数/状态，绝不记录结果数据与密码）至本地 SQLite
7. 前端 TanStack Virtual 表格虚拟渲染结果集，支持按需导出 CSV / JSON / SQL Insert
```

## 4. 大 JSON 文档索引、树形阅读与 JSONPath / Diff

```text
1. 用户粘贴文本或拖入本地大 JSON 文件（例如 20MB~100MB）
2. 前端判定体积：
   ├─ 小文档（≤ 2 MiB）：快速格式化/语法校验（仍可走 Rust 保证统一错误定位与大数安全）
   └─ 大文档（> 2 MiB）：通过 invoke("json_document_open_file") 交由 Rust wa-json
3. wa-json 在 tokio::task::spawn_blocking 中流式扫描并构建轻量节点索引（仅记录节点类型、键名与字节偏移，不重复拷贝庞大文本）
4. 返回 documentId、根节点摘要、语法校验结果（非法时返回精准行/列号）
5. 前端通过虚拟滚动列表按视口调用 invoke("json_tree_slice", { documentId, expandedPaths, offset, limit })
6. 搜索 / JSONPath 查询 / 两侧 Diff 均在 Rust 侧执行并返回匹配节点路径与差异块索引，避免 WKWebView 内存膨胀或界面假死
7. 关闭标签时调用 invoke("json_document_close", { documentId }) 立即释放 Rust 内存索引
```
