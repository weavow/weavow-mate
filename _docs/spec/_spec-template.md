---
spec_id: SPEC-XXX
fea_id: FEA-XXX
title: （功能名称）
last_updated: YYYY-MM-DD
status: draft          # draft | approved | in-progress | implemented | canceled
owner: '@team'
---

# SPEC-XXX 技术方案：[功能名称]

> 本文档是工程视角的技术方案，回答“怎么做”。
> 产品视角见对应的 FEA 文档：`_docs/prd/FEA-XXX-*.md`。

## 涉及 Crate、应用壳与前端模块

| 位置 | 变更类型 | 说明 |
|---|---|---|
| `crates/wa-core` | 新增 / 修改 | 领域模型、错误码、Trait 契约或安全规则 |
| `crates/wa-storage` | 新增 / 修改 | SQLite Schema 迁移、仓储或 Keychain 键扩展 |
| `crates/wa-<module>` | 新增 / 修改 | 纯 Rust 核心引擎逻辑（零 `tauri` 依赖） |
| `src-tauri` | 新增 / 修改 | IPC Command / Channel 适配器与生命周期钩子 |
| `src/lib/ipc` & `src/modules/<module>` | 新增 / 修改 | 强类型 IPC 封装、Store 与工作台界面 |

## 本地存储与凭据变更

- 新增/修改的 SQLite 表与版本化迁移脚本（`crates/wa-storage/migrations/`）；
- 涉及的 macOS Keychain `SecretRef` 键与删除清理规则；
- 变更须同步登记至 `_docs/reference/local-storage.md`。

## IPC 命令与流式契约变更

| 类型 | 名称 | 入参 / 出参与背压说明 |
|---|---|---|
| Command | `<domain>_<action>` | 请求/响应 `camelCase` DTO 契约 |
| Channel / Event | `<domain>:<event>` | 高频微批流或低频状态事件 |

> 变更须同步登记至 `_docs/reference/ipc-commands.md`。

## 技术方案说明

> 写明核心数据结构与状态机、异步并发与 `spawn_blocking` 划分、取消与资源回收策略、大负载背压/虚拟化策略、安全边界（Host Key / 路径校验 / `PROD` 护栏 / 脱敏）及 macOS 体验细节。

## 配置项与错误码规划

- 新增设置项/限额：同步预占位至 `_docs/reference/config-keys.md`
- 新增 `WA_*` 错误码：同步预占位至 `_docs/reference/error-codes.md`

## 技术验收标准

- [ ] Crate 依赖严格符合 `_docs/architecture/boundaries.md`，`crates/wa-*` 零 `tauri` 依赖
- [ ] 生产代码零 `.unwrap()`/`.expect()`，凭据零明文写入 SQLite/日志/前端存储
- [ ] 单元测试（及必要的集成/性能测试）覆盖正常、取消/超时与安全边界，核心逻辑覆盖率 ≥ 80%
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`pnpm typecheck` 全部通过
- [ ] 已同步更新 `_docs/reference/` 下相关参考文档

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| YYYY-MM-DD | 初始版本 | @team |
