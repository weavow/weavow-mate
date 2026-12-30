---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 分支管理规范（Git Flow）

## 长期分支（禁止删除）

| 分支 | 对应阶段 | 说明 |
|---|---|---|
| `main` | 正式发版 | 永远保持可打包发布状态（macOS `.app`/`.dmg` 可构建通过），只接受来自 `release` 或 `hotfix` 的合并 |
| `release` | 提测与预发布 | 发版回归与 macOS 签名/公证验证分支，验证通过后合入 `main` 并打 SemVer Tag（如 `v0.1.0`） |
| `develop` | 日常集成 | 日常开发的集成分支，特性与修复分支从此拉出并合回 |

## 短期分支（用完即删）

| 分支类型 | 命名规范 | 来源 | 合并目标 |
|---|---|---|---|
| 特性分支 | `feature/{简短描述}` | `develop` | `develop` |
| 个人分支 | `personal/{姓名}/{简短描述}` | `develop` | `develop` |
| 修复分支 | `fix/{简短描述}` | `develop` | `develop` |
| 热修复分支 | `hotfix/{简短描述}` | `main` | `main` + `develop` |

> 描述使用英文小写加连字符，例如 `feature/json-tree-indexer`、`feature/ssh-sftp-linked-view`、`fix/postgres-bigint-precision`。

## Commit Message 规范

格式：`<type>(<scope>): <subject>`

| type | 含义 |
|---|---|
| `feat` | 新功能 |
| `fix` | 修复 Bug |
| `refactor` | 重构（不含功能变更） |
| `perf` | 性能优化 |
| `test` | 增加或修改测试 |
| `docs` | 文档变更 |
| `chore` | 构建、依赖升级、打包配置等杂项 |

推荐 `scope`：`shell`、`storage`、`json`、`ssh`、`sftp`、`db`、`redis`、`devtools`、`ui`、`tauri`、`docs`。

示例：
- `feat(shell): 实现多标签工作台与 macOS Cmd+K 命令面板`
- `feat(ssh): 支持基于 russh 的 ProxyJump 与本地端口转发隧道`
- `fix(db): 修复 PostgreSQL 64 位整数在前端表格中丢失精度的问题`
- `docs(spec): 补充应用壳与本地存储基线 SPEC-001`

## 合并规则

- 建议使用 `--no-ff` 保留清晰的特性合入历史；
- 禁止直接 push 到 `main` 与 `release`；
- 合并前 CI / 本地检查必须全部通过：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `pnpm typecheck && pnpm lint && pnpm test`
