---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 常用 Prompt 模板

> 使用方法：复制对应模板 → 替换 `{{}}` 占位符 → 将引用的文档路径交由 AI 阅读后执行。

---

## 模板 1：需求完善（Idea → FEA）

**适用场景**：为 Weavow Mate 新增工具模块或既有工具的重要特性，输出可评审的产品需求（更新 `_docs/prd/PRD.md` + 输出 `_docs/prd/FEA-XXX-*.md`）。

```text
【项目上下文】
_ai/CONTEXT.md

【现有 PRD 概览】
_docs/prd/PRD.md

【需求文档模板】
_docs/prd/_FEA-template.md

【原始想法】
{{描述：面向哪类研发/运维场景、属于哪个工具模块（JSON/SSH/SFTP/DB/Redis/DevTools/Shell）、核心痛点与期望交互}}

---

请按以下两步完成：
1. 在 `_docs/prd/PRD.md` 中登记新的 FEA 条目（状态 draft）。
2. 按 `_docs/prd/_FEA-template.md` 输出 `_docs/prd/FEA-XXX-{{英文简称}}.md`，补齐用户故事、FR、非功能需求（性能/内存/macOS体验/安全）、边界异常、非目标与可测试验收标准。
```

---

## 模板 2：新功能开发（SPEC → Rust + Tauri + UI → 测试）

**适用场景**：基于已评审通过的 `SPEC-XXX`，按分层架构完成 Rust 引擎、Tauri IPC 与前端工作台开发。

```text
【项目上下文】
_ai/CONTEXT.md

【工程编码规范】
_ai/conventions/rust/index.md
_ai/conventions/rust/async-and-ipc.md
_ai/conventions/rust/security.md
_ai/conventions/rust/frontend.md

【需求/方案文档】
{{_docs/spec/SPEC-XXX-*.md}}

---

请按依赖方向顺序完成：
1. 确认并输出改动清单（涉及的 Cargo Crate、SQLite/Keychain 变更、Tauri IPC Command/Channel 与前端模块），等待确认。
2. 自底向上实现：`crates/wa-core` → `crates/wa-storage` → 领域 Crate（`crates/wa-*`）→ `src-tauri/src/commands` → `src/lib/ipc` → `src/modules/` UI，严禁反向依赖与跨层越权。
3. 编写 Rust 单元测试（及必要的集成/边界测试）与前端测试，验证零 `.unwrap()`、凭据零明文、异步取消与错误处理。
4. 运行 `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`pnpm typecheck`。
5. 同步更新 `_docs/reference/` 下受影响的 `ipc-commands.md`、`local-storage.md`、`config-keys.md`、`error-codes.md`、`data-model.md`。
```

---

## 模板 3：故障定位与修复

```text
【项目上下文】
_ai/CONTEXT.md

【问题描述】
{{现象：所属工具模块、操作步骤、报错码 WA_*、期望行为与实际行为、涉及数据规模或远端服务端版本}}

【脱敏日志片段】
{{粘贴 ~/Library/Logs/com.weavow.mate/ 日志或前端控制台报错（已脱敏）}}

---

请按以下顺序处理：
1. 根因分析：定位具体 Crate / 文件 / 行号，说明异步并发、协议解析、IPC 序列化或 UI 状态根因。
2. 最小化修复方案：确保不破坏凭据安全、连接生命周期回收与 macOS 体验。
3. 回归测试：补充可稳定复现该缺陷的 Rust 单元测试或前端测试用例。
```

---

## 模板 4：补充单元测试与边界测试

```text
【项目上下文】
_ai/CONTEXT.md

【测试规范】
_ai/conventions/rust/testing.md

【待测 Crate 或前端模块】
{{crates/wa-... 或 src/modules/...}}

---

请补充完整的单元测试与异常边界覆盖：
- 覆盖正常路径、非法输入/语法错误、取消与超时、安全护栏（路径穿越/PROD SQL 拦截/凭据脱敏）与大负载边界；
- 不污染宿主机 SQLite 与真实 macOS Keychain，统一使用内存/临时目录替身；
- Rust 核心逻辑覆盖率目标 ≥ 80%。
```
