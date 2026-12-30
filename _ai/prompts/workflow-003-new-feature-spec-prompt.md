---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 技术方案工作流（SPEC 编写）

适用场景：正式编码前编写可评审、可落地的桌面端工程技术方案文档。

## 上下文输入

- `_ai/CONTEXT.md`
- `_ai/conventions/rust/index.md`
- `_docs/architecture/boundaries.md`
- `_docs/architecture/tech-stack.md`
- `_docs/spec/_spec-template.md`（无前置 FEA 的独立功能合稿时用 `_spec-standalone-template.md`）

## 执行步骤

1. **现状与契约调研**：
   - 核查涉及的 Cargo Crate（`wa-core`/`wa-storage`/`wa-*`）、`src-tauri` IPC 层与前端 `src/modules/` 边界；
   - 查阅 `_docs/reference/ipc-commands.md`、`local-storage.md`、`data-model.md`、`config-keys.md`、`error-codes.md`，确认数据结构、IPC 协议、Keychain 键与配置项影响；
   - 识别 macOS 平台特性与性能/安全风险（大文件内存、WKWebView 通信背压、Keychain 弹窗、SSH 隧道生命周期、自签 TLS、`PROD` 防误操作）。
2. **编写 SPEC**：输出 `_docs/spec/SPEC-XXX-{kebab-name}.md`，补齐 Crate 变更、SQLite/Keychain 设计、IPC Command/Channel 契约、前端交互与状态流、安全边界、性能指标与可验证验收标准。
3. **补充 ADR（如涉及重大技术选型）**：输出 `_docs/decisions/ADR-XXX-{kebab-name}.md`。
4. **预占位索引**：在 `_docs/reference/` 相应参考文档中登记规划中的 IPC Command、表结构、配置项与 `WA_*` 错误码。

## 自检清单

- [ ] `spec_id` 与文件名编号一致，frontmatter 完整
- [ ] Crate 分层清晰，领域引擎不耦合 `tauri` 框架
- [ ] 凭据隔离、权限最小化、资源回收与高危操作护栏已明确
- [ ] 性能与大数据边界（大 JSON / 万行 SQL / 高吞吐 SSH / 大文件 SFTP）具备背压或分页方案
- [ ] 验收标准覆盖功能、工程门禁与安全测试，全部可验证
