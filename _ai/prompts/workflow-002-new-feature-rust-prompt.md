---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# Rust + Tauri 2 新功能开发工作流

适用场景：基于已评审通过的 `SPEC-XXX`，完成从纯 Rust 核心引擎到 Tauri IPC 与 React 工作台的分层实现、测试验证与参考文档同步。

## 上下文输入

- `_ai/CONTEXT.md`
- `_ai/conventions/rust/index.md`
- `_ai/conventions/rust/workspace-layout.md`
- `_ai/conventions/rust/async-and-ipc.md`
- `_ai/conventions/rust/security.md`
- `_ai/conventions/rust/frontend.md`
- `_docs/architecture/boundaries.md`
- 目标 `_docs/spec/SPEC-XXX-*.md`

## 执行步骤

1. **设计核对与改动清单**：输出本次涉及的 Crate、SQLite 迁移、Keychain 键、Tauri IPC Command/Channel、前端模块与测试用例清单，确认后再改代码。
2. **自底向上分层实现**：
   - `crates/wa-core`：领域模型、强类型 ID、错误码、Trait 与安全规则（零外部驱动与 Tauri 依赖）
   - `crates/wa-storage`：SQLite Schema 迁移、仓储实现与 `SecretStore` 适配
   - 领域 Crate（`crates/wa-json` / `wa-ssh` / `wa-db` / `wa-redis` / `wa-devtools`）：纯 Rust 核心引擎与状态机
   - `src-tauri`：薄 IPC Command / Channel 适配器、状态装配与资源清理钩子
   - `src/lib/ipc` → `src/stores` → `src/modules/`：强类型 IPC 客户端、状态管理与 macOS 风格工作台视图
3. **测试与质量门禁**：
   - 编写 Rust 单元测试（及按需编写集成/性能测试），覆盖正常路径、取消/超时、安全护栏与异常分类；
   - 编写前端 Store 与关键组件测试；
   - 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`pnpm typecheck`、`pnpm test`。
4. **文档同步**：
   - 更新 `_docs/spec/SPEC-XXX-*.md` 的状态与验收勾选；
   - 同步 `_docs/reference/` 下受影响的 `ipc-commands.md`、`local-storage.md`、`config-keys.md`、`data-model.md`、`error-codes.md`、`glossary.md`。

## 自检清单

- [ ] Crate 依赖严格符合 `_docs/architecture/boundaries.md`，`crates/wa-*` 零 `tauri` 依赖
- [ ] 生产代码零 `.unwrap()`/`.expect()`，零明文凭据写入 SQLite/日志/前端存储
- [ ] 阻塞 I/O 与重计算已下沉 `spawn_blocking`，所有连接与任务绑定超时与取消回收
- [ ] 公开类型、函数、IPC DTO 字段与复杂逻辑块均已补充中文文档注释
- [ ] 全部 Rust 与前端质量门禁通过，核心逻辑覆盖率 ≥ 80%
