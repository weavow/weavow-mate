---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 错误处理与边界转换规范

## Rust 错误编写原则

1. **生产代码零 `.unwrap()` / `.expect()`**：
   - 所有可失败操作返回 `Result<T, AppError>` 或模块专属错误类型；
   - 严禁对用户输入、文件 I/O、网络报文、数据库值、JSON 解析、剪贴板、系统时间调用 `.unwrap()`；
   - 仅在编译期字面量正则（建议 `LazyLock`）或单元测试内允许 `expect(...)`，且必须注明原因。
2. **使用 `thiserror` 定义结构化领域错误**：
   - `crates/wa-core` 定义统一 `AppError` 及其稳定 `ErrorCode`、`ErrorCategory`、`retryable`、`message`（面向用户的脱敏中文说明）与可选 `detail`（结构化诊断上下文）；
   - 各领域 Crate 可定义细粒度内部错误并实现 `From<DomainError> for AppError`，在跨 Crate 或 IPC 边界统一映射。
3. **保留底层排障上下文但严格脱敏**：
   - 日志侧记录完整错误链（脱敏后）；返回给前端的 `IpcError` 提供清晰可行动提示（如“连接超时，请检查主机地址、端口或跳板机配置”），不直接暴露底层堆栈或包含密码的原始 DSN 字符串。

## 错误分类模型

所有跨 IPC 返回的错误必须归属以下分类之一（详细错误码见 `_docs/reference/error-codes.md`）：

| 类别（`category`） | `retryable` | 典型场景 | 前端展示与交互建议 |
|---|---|---|---|
| `VALIDATION_ERROR` | `false` | JSON 语法错误、非法端口号、必填字段缺失、无效正则或 JSONPath | 表单字段高亮或编辑器波浪线定位（附 `line`/`column`） |
| `AUTH_OR_SECRET_ERROR` | `false` | SSH 认证失败、Keychain 权限被拒、DB/Redis 密码错误、未知 Host Key | 弹出凭据重输、Keychain 授权指引或 Host Key 指纹确认框 |
| `CONNECTION_ERROR` | `true` | TCP 拒绝/超时、DNS 解析失败、SSH 跳板断开、网络切换导致连接重置 | 展示重连按钮与当前状态徽章，允许用户一键重连 |
| `PROTOCOL_OR_QUERY_ERROR` | `false` | SQL 语法/权限错误、Redis 类型不匹配（WRONGTYPE）、SFTP 远端无权限 | 在执行结果区清晰展示服务端原始错误码与定位信息 |
| `FS_OR_STORAGE_ERROR` | `false` | 本地 SQLite 损坏/锁冲突、文件不存在、磁盘空间不足、SFTP 路径非法 | 弹窗提示并给出检查路径/备份恢复建议 |
| `SAFETY_BLOCKED` | `false` | `PROD` 环境触发无 `WHERE` 写操作、危险 DDL、`FLUSHALL` 被护栏拦截 | 弹出高危操作二次确认框（显示影响评估与确认口令），绝不静默跳过 |
| `CANCELED_OR_TIMEOUT` | `true` | 用户主动取消查询/传输、SQL/网络执行超过配置超时 | 标记已取消/超时状态，允许调整超时后重试 |
| `INTERNAL_ERROR` | `false` | 未预期内部状态异常、任务 Panic 捕获 | 展示通用错误提示并提供“导出脱敏诊断日志”入口 |

## IPC 序列化契约

`src-tauri` Command 直接返回 `Result<T, IpcError>`（`IpcError` 由 `AppError` 自动 `From` 转换并实现 `serde::Serialize`）：

```json
{
  "code": "WA_DB_SAFETY_BLOCKED",
  "category": "SAFETY_BLOCKED",
  "retryable": false,
  "message": "当前连接已标记为生产环境（PROD），检测到缺少 WHERE 条件的 DELETE 语句，已阻止执行。",
  "details": {
    "statementType": "DELETE",
    "environment": "PROD",
    "requiresConfirmation": true
  }
}
```

## Panic 防护

- 在 `src-tauri/src/lib.rs` 初始化阶段注册全局 panic hook，将脱敏后的 panic 位置与线程名写入本地滚动日志；
- 单个后台任务（如某个数据库查询或 JSON 解析任务）panic 时，由 `JoinHandle` 捕获并转为 `WA_INTERNAL_TASK_PANICKED`，不得导致整个桌面应用闪退。
