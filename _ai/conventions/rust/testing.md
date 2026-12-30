---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 测试与质量门禁规范

## 测试分层

| 层次 | 工具 | 范围 | 运行时机 |
|---|---|---|---|
| Rust 单元测试 | `cargo test --workspace` + 内存 Trait 替身（`InMemorySecretStore`、内存 SQLite `:memory:`） | `wa-core` 模型/脱敏/安全规则、`wa-storage` SQLite 迁移与 CRUD、`wa-json` 索引/JSONPath/Diff、`wa-devtools` 编解码与正则、`wa-db` SQL 危险语句预检 | 每次提交必跑 |
| Rust 集成测试 | `cargo test -- --ignored` + 本地 Docker / Mock SSH Server（`russh` 测试服务端） | 真实 MySQL / PostgreSQL 查询与取消、Redis 各类型读写与 SCAN、SSH 认证/ProxyJump/端口转发、SFTP 断点与大文件传输 | PR / 里程碑联调必跑 |
| 性能与大负载基准 | `criterion` / 集成基准测试 | 20MB~100MB JSON 解析与虚拟切片延迟、10,000 行 DB 结果序列化耗时、SSH 高频输出帧合并背压 | 核心算法改动或发版前 |
| 前端单测与类型检查 | `pnpm typecheck` + `Vitest` + React Testing Library | Zustand Store 状态流转、IPC 封装适配、关键 UI 交互与快捷键分发 | 每次提交必跑 |
| macOS 端到端冒烟 | `pnpm tauri build`（本地 `.app`） | 首次启动初始化、macOS Keychain 授权、系统深浅色切换、多标签关闭资源释放、窗口重启恢复 | 发版前必跑 |

## 覆盖率与静态检查门禁

- 核心引擎 crate（`wa-core`、`wa-storage`、`wa-json`、`wa-devtools`、`wa-db` 护栏解析、`wa-ssh` 状态机与路径校验）：行覆盖率目标 **≥ 80%**。
- CI / 合入前零容忍门禁：
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
  4. `pnpm typecheck && pnpm lint && pnpm test`
  5. 定期执行 `cargo audit` 与 `pnpm audit` 扫描安全漏洞。

## 编写约定

1. **命名清晰表达场景与预期**：如 `test_sql_guard_blocks_prod_delete_without_where`、`test_sftp_download_rejects_path_traversal`、`test_json_indexer_handles_nested_unicode_strings`。
2. **必须覆盖的高危边界用例**：
   - 凭据路径：确认 SQLite 落库后零明文密码字段，Keychain 读取失败时返回规范 `WA_SECRET_*` 错误；
   - JSON 引擎：非法语法行列定位、超大嵌套深度防栈溢出、Unicode/转义字符、50MB 文件切片性能；
   - SSH / SFTP：Host Key 变更阻断、认证失败、断网重连状态跃迁、传输取消无 `.part` 句柄泄漏、路径穿越拦截；
   - 数据库 / Redis：连接超时、`PROD` 护栏拦截与二次确认、只读模式写入拒绝、运行中查询取消、特殊列类型（`NULL`/`DECIMAL`/`JSONB`/`BYTEA`/`BIGINT` 防 JS 精度丢失转为字符串）；
   - 资源回收：模拟标签关闭与应用退出，断言无残留连接或僵尸后台任务。
3. **禁止无界 `sleep` 盲等**：测试异步状态收敛统一使用 `tokio::time::timeout` + 通知原语（`Notify` / `oneshot` / `watch`）。
4. **测试数据隔离**：每个存储测试使用独立临时目录（`tempfile::tempdir()`）或 SQLite 内存库，不污染宿主机的 `~/Library/Application Support/` 与真实 macOS Keychain。
