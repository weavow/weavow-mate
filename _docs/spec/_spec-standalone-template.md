---
spec_id: SPEC-XXX
title: （功能名称）
last_updated: YYYY-MM-DD
status: draft          # draft | approved | in-progress | implemented | canceled
owner: '@team'
---

# SPEC-XXX：[功能名称]

> 本文档同时承载需求描述与技术方案，适用于无独立 FEA 的底座或快速交付场景。
> 章节顺序请勿调整：先需求、后方案、后验收，便于评审。

---

## 一、需求概述

### 背景与目标

（说明开发者痛点、业务目标与预期收益）

### 目标角色与使用场景

| 角色 | 说明 |
|---|---|
| 研发 / SRE 工程师 | |

### 核心功能点（FR）

| FR-ID | 功能描述 | 规则与约束 |
|---|---|---|
| FR-01 | | |
| FR-02 | | |

### 非功能需求

| 类型 | 要求 |
|---|---|
| 性能与内存 | |
| 安全与隐私 | |
| 稳定性与资源回收 | |
| macOS 原生体验 | |

### 边界与异常

| 场景 | 处理方式 |
|---|---|
| | |

### 非目标（本期不做）

- （明确列出不在本期范围内的事项）

---

## 二、技术方案

### 涉及 Crate、应用壳与前端模块

| 位置 | 变更类型 | 说明 |
|---|---|---|
| | | |

### 本地存储、凭据与状态机设计

（说明 SQLite Schema、macOS Keychain 键规范、核心模型与生命周期状态流转）

### IPC 命令与流式契约

| 类型 | 名称 | 关键字段与语义 |
|---|---|---|
| | | |

### 配置项与错误码规划

- 配置项：登记至 `_docs/reference/config-keys.md`
- 错误码：登记至 `_docs/reference/error-codes.md`

### 依赖与风险

| 类型 | 说明 |
|---|---|
| 依赖 | |
| 风险 | |

---

## 三、验收标准

### 功能验收

- [ ] FR-01：
- [ ] FR-02：

### 工程验收

- [ ] 符合 `_docs/architecture/boundaries.md` 依赖方向，`crates/wa-*` 零 `tauri` 依赖
- [ ] 零明文凭据落盘，安全基线与脱敏要求全部落实
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`pnpm typecheck`、`pnpm test` 全部通过
- [ ] `_docs/reference/` 相关文档已同步更新

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| YYYY-MM-DD | 初始版本 | @team |
