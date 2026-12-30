# CONTEXT.md

## 项目简介

这是 `weavow-mate`（**Weavow Mate**），一款基于 **Rust + Tauri 2** 构建的 macOS 优先（后续平滑扩展跨平台）开发者一站式桌面工具集。

本应用将高频研发与运维工具统一集成于轻量、原生感、低内存占用的单桌面工作台中，首期涵盖六大核心模块：
1. **JSON 格式化与阅读工具**：大文件增量索引、树形折叠浏览、JSONPath 检索、结构/文本 Diff、压缩与转义。
2. **SSH 终端管理**：多标签交互式终端、分组管理、密钥/密码/Agent 认证、跳板机（ProxyJump）与端口转发。
3. **SFTP 文件管理**：与 SSH 会话联动、双栏/树形浏览、队列式上传下载、断点/取消控制与远程文本快捷编辑。
4. **数据库客户端（MySQL / MariaDB、PostgreSQL）**：多连接管理、SSH 隧道穿透、SQL 智能编辑、分页结果集表格、表结构查看、导出与安全执行护栏。
5. **Redis 可视化客户端**：Key 命名空间树浏览、常见数据结构与 TTL 编辑、命令终端与连接环境标识。
6. **高频开发小工具箱**：时间戳转换、Base64/URL/JWT 编解码、正则测试、UUID/Hash 生成、文本 Diff 等本地纯计算工具。

## 技术栈速查

| 类别 | 选型 | 说明 |
|---|---|---|
| 桌面壳框架 | Tauri 2 | 原生 macOS WebView（WKWebView）+ Rust 核心进程，包体小、内存低、Capabilities 权限细粒度可控 |
| 后端核心语言 | Rust（Edition 2021/2024，MSRV 1.85+） | Cargo Workspace 多 crate 模块化拆分，核心引擎零 `tauri` 耦合 |
| 异步运行时 | `tokio` + `tokio-util` | 多线程异步 I/O、`CancellationToken` 取消传播、`spawn_blocking` 隔离 CPU 密集任务 |
| 前端技术栈 | React 19 + TypeScript（strict）+ Vite + Tailwind CSS | 桌面工作台布局、Zustand 状态管理、Radix UI / shadcn/ui 组件基座 |
| 专业 UI 组件 | CodeMirror 6 + `@xterm/xterm` + TanStack Table/Virtual | JSON/SQL 编辑器、VT100/ANSI 交互终端、大表格与大 JSON 虚拟滚动 |
| SSH / SFTP 引擎 | 纯 Rust `russh` + `russh-sftp` | 无 OpenSSL / libssh2 C 动态库打包依赖，原生支持 ProxyJump 与本地端口转发隧道 |
| 数据库驱动 | `mysql_async` + `tokio-postgres`（+ `deadpool-postgres`）+ `rustls` | 动态 SQL 执行、列类型完整映射、原生支持查询取消（`KILL QUERY` / `CancelToken`） |
| Redis 驱动 | `redis`（`tokio-comp` + `tls-rustls`） | 支持单机、TLS、Sentinel 与 Cluster（按连接配置启用） |
| 本地元数据存储 | SQLite（`rusqlite` `bundled` + WAL） | 持久化工作区布局、连接配置、分组、历史与片段，零敏感明文 |
| 凭据安全存储 | macOS Keychain（经 `SecretStore` Trait 抽象） | 密码、私钥口令、Token 仅存系统钥匙串，通过 `SecretRef` 间接引用 |
| 日志与可观测 | `tracing` + `tracing-subscriber` + `tracing-appender` | 结构化日志落盘至 `~/Library/Logs/com.weavow.mate/`，强制脱敏 |
| macOS 交付 | Universal Binary（`arm64` + `x86_64`）`.app` / `.dmg` | 遵循 macOS HIG、Cmd 快捷键与系统深浅色切换 |

## 快速导航

### 核心（每次任务都应读）

| 你想了解 | 文档 |
|---|---|
| 系统整体架构、Rust Workspace 与前后端职责 | `_docs/architecture/overview.md` |
| 分层边界与 Crate 依赖方向约束 | `_docs/architecture/boundaries.md` |
| Rust / Tauri 2 / 前端编码规范总览 | `_ai/conventions/rust/index.md` |
| 产品定位、六大模块范围与阶段路线图 | `_docs/prd/PRD.md` |

### 按需查阅

| 场景 | 文档 |
|---|---|
| 开发新功能 → 看产品需求 | `_docs/prd/FEA-XXX-*.md` |
| 开发新功能 → 看技术方案 | `_docs/spec/SPEC-XXX-*.md` |
| 编写 Tokio 异步、流式 Channel 或 Tauri IPC | `_ai/conventions/rust/async-and-ipc.md` + `_docs/reference/ipc-commands.md` |
| 设计本地 SQLite 表、目录路径或 Keychain 凭据 | `_ai/conventions/rust/security.md` + `_docs/reference/local-storage.md` |
| 编写 React / TypeScript 工作台界面 | `_ai/conventions/rust/frontend.md` |
| 新增/查询用户配置项与安全限额 | `_docs/reference/config-keys.md` |
| 新增/查询统一错误分类与 `WA_*` 错误码 | `_ai/conventions/rust/error-handling.md` + `_docs/reference/error-codes.md` |
| 了解核心领域模型与会话/传输状态机 | `_docs/architecture/data-flow.md` + `_docs/reference/data-model.md` |
| 查看架构选型与历史决策 | `_docs/decisions/` |
| 统一产品与工程术语 | `_docs/reference/glossary.md` |

## 硬性规则（必须遵守）

### 通用工程规范
- [ ] 保持模块与函数精炼：单文件尽量不超过 400 行，单函数尽量不超过 80 行
- [ ] 生产代码中**严禁使用 `.unwrap()` / `.expect()`**（除非有不可变不变量注释或位于测试代码），禁止静默吞错
- [ ] 核心 Rust 引擎逻辑必须配套单元测试，覆盖率目标 ≥ 80%，提交前必须通过 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 与前端 `pnpm typecheck`
- [ ] 禁止硬编码任何真实服务器地址、密码、私钥、Token 或个人本机绝对路径
- [ ] 禁止大范围删除非任务相关文件

### 桌面端与安全专项红线
- [ ] **零明文凭据落盘**：密码、SSH 私钥口令、数据库/Redis 密码、Token **严禁**写入 SQLite、配置文件、前端 `localStorage`、剪贴板历史或日志文件；一律通过 `SecretStore`（macOS Keychain）读写
- [ ] **领域 Crate 零 Tauri 耦合**：`crates/wa-*` 严禁依赖 `tauri` crate，确保核心引擎可独立单测、复用与未来迁移
- [ ] **禁止阻塞主线程与 Tokio Worker**：大 JSON 解析、SQLite 同步读写、压缩/加密等 CPU 或阻塞 I/O 一律下沉 `tokio::task::spawn_blocking`；前端禁止在 UI 线程直接解析超大 JSON 或渲染未虚拟化的万级列表
- [ ] **连接与任务必须可取消、可回收**：所有网络请求、SQL 执行、SSH 会话、SFTP 传输均须绑定超时与 `CancellationToken`，关闭标签页或退出应用时必须释放全部连接、隧道与后台任务
- [ ] **生产环境安全护栏**：标记为 `PROD` 环境的数据库/Redis 连接默认启用安全提示与危险语句拦截（如无 `WHERE` 的 `DELETE`/`UPDATE`、`DROP`/`TRUNCATE`、`FLUSHALL`/`FLUSHDB`），不得绕过确认流程
- [ ] **严格遵循 Tauri Capabilities 与最小权限**：前端禁止直接调用底层文件系统/Shell 插件绕过 Rust 校验，所有业务 IPC 经由 `src/lib/ipc/` 强类型封装调用

## 提交规范

格式：`<type>(<scope>): <subject>`

- `feat:` 新功能
- `fix:` 修复 Bug
- `refactor:` 重构（不含功能变更）
- `perf:` 性能优化
- `docs:` 文档
- `test:` 测试
- `chore:` 构建/依赖/打包脚本

常用 `scope`：`shell`、`storage`、`json`、`ssh`、`sftp`、`db`、`redis`、`devtools`、`ui`、`tauri`、`docs`。
