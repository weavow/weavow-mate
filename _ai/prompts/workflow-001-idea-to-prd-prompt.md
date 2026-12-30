---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 需求工作流（Idea → PRD / FEA）

适用场景：从粗略的工具想法或开发者痛点，形成可评审、可拆解、可验收的桌面端功能需求文档。

## 上下文输入

- `_ai/CONTEXT.md`
- `_docs/prd/PRD.md`
- `_docs/prd/_FEA-template.md`
- `_docs/architecture/boundaries.md`

## 执行步骤

1. **归属与范围澄清**：明确该需求归属哪个模块（应用壳 `shell` / `json` / `ssh` / `sftp` / `db` / `redis` / `devtools`），确认是否涉及新增连接类型、本地持久化、凭据安全或跨模块联动（如 SSH → SFTP、SSH 隧道 → DB/Redis）；有歧义先提问。
2. **更新全景索引**：在 `_docs/prd/PRD.md` 的功能索引表中新增 `FEA-XXX` 条目，初始状态为 `draft`。
3. **输出 FEA 文档**：路径 `_docs/prd/FEA-XXX-{kebab-name}.md`，严格按 `_docs/prd/_FEA-template.md` 补全用户故事、FR、交互与 macOS 快捷键约定、非功能指标（性能/内存/安全）、边界异常、非目标与可测试验收标准。

## 自检清单

- [ ] 工具职责边界清晰，符合桌面端本地离线优先与零明文凭据原则
- [ ] 已覆盖大负载（大 JSON / 万行表 / 大文件传输）、网络抖动、权限失败与 `PROD` 误操作防护场景
- [ ] 验收标准具体可测，避免“流畅”“好用”“尽量”等模糊表述
- [ ] frontmatter 字段完整（`fea_id` / `title` / `last_updated` / `status` / `owner`）
