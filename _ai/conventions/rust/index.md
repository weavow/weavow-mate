---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# Rust 与桌面端编码规范总览

本文是 `weavow-mate` 的工程编码规范索引，适用于 Cargo Workspace 下全部 Rust Crate（`crates/wa-*`）、Tauri 应用壳（`src-tauri`）以及 React/TypeScript 前端（`src/`）。版本与选型见 [技术选型](../../../_docs/architecture/tech-stack.md)，模块边界见 [架构边界](../../../_docs/architecture/boundaries.md)。

## 规范文档列表

| 规范 | 文档 |
|---|---|
| Workspace 与目录规范 | [workspace-layout.md](workspace-layout.md) |
| 命名与 IPC 标识规范 | [naming.md](naming.md) |
| 异步并发与 Tauri IPC 规范 | [async-and-ipc.md](async-and-ipc.md) |
| 错误处理与边界转换规范 | [error-handling.md](error-handling.md) |
| 日志、诊断与脱敏规范 | [logging.md](logging.md) |
| 安全、凭据与执行护栏规范 | [security.md](security.md) |
| 测试与质量门禁规范 | [testing.md](testing.md) |
| 前端 React/TS 与 macOS 体验规范 | [frontend.md](frontend.md) |
| 分支管理规范 | [git-flow.md](git-flow.md) |

## 核心原则

1. **核心与外壳解耦**：所有工具引擎（JSON/SSH/SFTP/DB/Redis/DevTools）均作为纯 Rust Library Crate 实现，不依赖 `tauri` 与 WebView；`src-tauri` 仅做薄适配与 IPC 暴露。
2. **默认安全与零明文凭据**：凭据统一经 macOS Keychain 托管；SSH 校验主机指纹；生产环境数据库/Redis 执行默认开启安全护栏；日志与错误文案强制脱敏。
3. **响应流畅与背压可控**：大 JSON、万行查询结果、高吞吐 SSH 输出与大文件 SFTP 传输均需采用流式分块、分页、虚拟滚动或有界通道，严禁卡死 UI 或撑爆内存。
4. **显式生命周期与资源释放**：连接池、SSH 隧道、PTY 通道、文件句柄与后台传输任务均须通过结构化作用域与 `CancellationToken` 管理，标签页关闭或应用退出时零泄漏回收。
5. **错误显式与可行动**：使用强类型错误枚举替代裸字符串错误，向 UI 返回稳定错误码、分类、可重试标识与人类可读的中文排障建议。

## 代码注释规范（必须遵守）

- **标准文档注释格式**：
  - Rust 模块顶部使用 `//!`，公开结构体、枚举、Trait、方法与关键内部函数紧邻声明前使用 `///` 编写 RustDoc，确保 `cargo doc --no-deps` 无告警；
  - TypeScript 导出接口、IPC 封装函数与核心 Hook 使用 JSDoc（`/** ... */`）。
- **统一使用中文**：说明文字统一使用中文；Crate 名、类型名、方法名、协议字段、SQL 关键字与错误码保留英文原名。
- **所有公开类型与核心函数**：须说明职责、前置条件、参数约束、返回值语义与副作用（不重复函数名本身）。
- **关键复杂代码块**：并发锁顺序、SSH 隧道转发、SFTP 断点/路径校验、SQL 危险语句识别、JSON 字节偏移索引、Keychain 降级处理等核心流程前，必须用 `//` 说明设计原因与安全不变量。
- **契约结构体字段**：所有 IPC Request/Response DTO、领域模型、SQLite 映射结构体与配置项字段均须注释含义、单位、取值范围与可空性。
- **维护要求**：新增或修改代码时同步更新注释；禁止删除既有有效注释。

## 代码规模建议

| 项目 | 建议上限 |
|---|---|
| 单文件行数 | 400 行（纯测试文件可放宽至 600 行） |
| 单函数行数 | 80 行 |
| 函数参数数量 | 5 个（超出时封装配置/参数结构体） |
| 圈复杂度 | 10 |
| 行宽 | 100 字符（Rust 以 `rustfmt` 为准，前端以 Prettier/Biome 为准） |
