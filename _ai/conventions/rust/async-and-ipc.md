---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 异步并发与 Tauri IPC 规范

## 1. Tokio 异步运行时与线程隔离

1. **禁止阻塞 Tokio Async Worker**：
   - 所有 CPU 密集型或同步阻塞操作——包括超大 JSON 解析/索引/Diff、SQLite 同步读写（`rusqlite`）、macOS Keychain 调用、压缩/加密与大文件哈希——**必须**包裹在 `tokio::task::spawn_blocking` 或独立专用工作线程中执行；
   - 严禁在异步上下文内调用 `std::thread::sleep`、`std::fs::*`（大文件）或长时间持有 `std::sync::Mutex` 跨越 `.await` 点。
2. **锁选型与死锁防护**：
   - 仅保护内存元数据短临界区（不跨 `.await`）优先使用 `parking_lot::RwLock` / `std::sync::Mutex`；
   - 必须跨 `.await` 的异步资源互斥使用 `tokio::sync::Mutex`，并固定加锁顺序（如 `Registry Lock` 先于 `Session Lock`，释放 Registry Lock 后再操作单个 Session）。
3. **超时与显式取消**：
   - 所有网络建连（SSH/MySQL/PostgreSQL/Redis）、远端命令、SQL 查询与 SFTP 传输均须绑定超时与 `tokio_util::sync::CancellationToken`；
   - 数据库查询取消须优先调用底层驱动取消机制（PostgreSQL `CancelToken` / MySQL 独立控制连接 `KILL QUERY <conn_id>`），而非仅在本地 drop Future 留下远端慢查询。

## 2. Tauri 2 IPC 通信模式选型

| 通信机制 | 适用场景 | 约束 |
|---|---|---|
| `#[tauri::command]`（Request/Response） | 配置读写、连接测试、分页拉取 SQL 结果、读取 JSON 树子切片、单次小工具计算 | 必须 `async fn`（避免阻塞主线程）；入参/出参有界，单次返回避免超过数 MB |
| `tauri::ipc::Channel<T>`（定向流） | SSH PTY 终端实时字节流、SFTP 分块进度流、长耗时操作日志流 | 优先于全局 `emit`；做好字节批量合并（如 SSH 终端 8~16ms 帧合并）防止高频 IPC 拖慢 WebView |
| `app.emit(...)`（全局广播 Event） | 连接状态变更、全局主题切换、应用退出前通知、传输任务列表更新 | 仅传轻量状态摘要，严禁塞入大体积数据或任何敏感明文 |

## 3. 背压与大数据传输约定

- **SSH 终端高吞吐防雪崩**：当远端执行 `cat huge.log` 等高速输出时，Rust 侧应通过有界通道（`mpsc::channel`）+ 微批合并（如 16KB 或 8~16ms 刷一次）发送至前端 `xterm.js`，避免每字节触发一次 IPC。
- **大 JSON 分片访问**：超过配置阈值（默认 2 MiB）的 JSON 文档保留在 Rust 内存文档池中，前端按 `documentId` 与节点路径/行窗口增量拉取，不把几十 MB JSON 对象反复在 Rust ↔ JS 间全量序列化。
- **数据库结果集分页与上限**：查询默认自动施加安全行数上限（如默认 1,000 行，可调整但不建议无上限全拉到 WebView），大 `BLOB`/`TEXT` 字段预览截断并按需拉取完整内容。
- **SFTP 并发限流**：全局维护有界传输信号量（默认并发 3 个文件任务），传输按固定块大小（如 64~256 KiB）流式读写，支持随时暂停/取消且不泄露临时文件句柄。

## 4. 优雅退出与会话回收

- `AppState` 维护全局根 `CancellationToken` 与各模块 `SessionManager`；
- 用户关闭标签页时，前端必须显式调用对应 `*_close` Command；Rust 侧同时监听窗口关闭与 `RunEvent::ExitRequested`，在超时窗口内（如 3s）优雅关闭所有活跃 SSH 会话、端口转发隧道、SFTP 句柄、MySQL/PostgreSQL 连接池与 Redis 连接，并执行 SQLite WAL checkpoint。
