---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 配置项与安全限额参考

> 统一管理环境变量（开发/调试覆盖）与应用设置项（持久化于 SQLite `app_settings` 表）。禁止将密码、私钥或真实业务服务器地址作为配置默认值硬编码。

## 1. 运行时环境变量（调试与测试覆盖）

| 环境变量 | 默认值 | 说明 |
|---|---|---|
| `WEAVOW_LOG_LEVEL` | `info`（开发态 `debug`） | 覆盖日志输出级别：`trace` / `debug` / `info` / `warn` / `error` |
| `WEAVOW_DATA_DIR` | `~/Library/Application Support/com.weavow.mate` | 覆盖本地 SQLite 数据目录（供多实例调试或集成测试隔离使用） |
| `WEAVOW_LOG_DIR` | `~/Library/Logs/com.weavow.mate` | 覆盖本地滚动日志输出目录 |
| `WEAVOW_DISABLE_KEYCHAIN` | `false` | 仅限自动化无头 CI 测试开关，生产构建忽略此变量 |

## 2. 全局应用设置项（`app_settings`）

| Setting Key | 类型 | 默认值 | 取值范围 / 说明 |
|---|---|---|---|
| `appearance.theme` | string | `"SYSTEM"` | `"SYSTEM"` / `"LIGHT"` / `"DARK"`（默认跟随 macOS 系统外观） |
| `appearance.uiFontSize` | integer | `13` | `11` ~ `18`（px） |
| `appearance.editorFontFamily` | string | `"SF Mono, JetBrains Mono, Menlo, monospace"` | 编辑器与终端等宽字体栈 |
| `appearance.editorFontSize` | integer | `13` | `11` ~ `22`（px） |
| `workspace.restoreTabsOnLaunch` | boolean | `true` | 启动时是否恢复上次未关闭的静态标签（远程连接默认保持断开待点击重连） |
| `logging.retentionDays` | integer | `7` | `1` ~ `30`（滚动日志保留天数） |
| `security.prodSafetyGuard` | boolean | `true` | 对标记为 `PROD` 的 DB/Redis 连接强制开启危险语句二次确认 |
| `security.strictHostKeyCheck` | boolean | `true` | SSH 启用 `known_hosts` 指纹校验，变更时阻断 |

## 3. 各工具模块默认限额与参数

| Setting Key | 模块 | 默认值 | 说明 |
|---|---|---|---|
| `json.defaultIndent` | `json` | `2` | 格式化缩进空格数（`2` / `4` / `"TAB"`） |
| `json.largeFileThresholdBytes` | `json` | `2097152`（2 MiB） | 超过该阈值自动切换至 Rust 增量索引 + 虚拟树模式 |
| `json.maxOpenFileBytes` | `json` | `209715200`（200 MiB） | 单文档安全打开上限，防止极端误选 GB 文件耗尽本机内存 |
| `ssh.connectTimeoutMs` | `ssh` | `15000` | SSH TCP 与握手超时（毫秒） |
| `ssh.keepaliveIntervalSec` | `ssh` | `30` | 心跳保活周期（秒），防 NAT / 跳板机静默断流 |
| `ssh.scrollbackLines` | `ssh` | `10000` | 单终端标签页最大回滚缓冲行数 |
| `ssh.outputBatchWindowMs` | `ssh` | `12` | 终端 stdout 字节流向前端推送的微批合并窗口（毫秒） |
| `sftp.maxConcurrentTransfers` | `sftp` | `3` | 全局并发上传/下载文件数上限（`1` ~ `8`） |
| `sftp.chunkSizeBytes` | `sftp` | `131072`（128 KiB） | 单次流式读写分块大小 |
| `sftp.maxQuickEditBytes` | `sftp` | `2097152`（2 MiB） | 允许直接在内置编辑器快捷打开编辑的远端文本上限 |
| `db.defaultRowLimit` | `database` | `1000` | 未显式写 `LIMIT` 时的默认分页展示行数上限 |
| `db.queryTimeoutMs` | `database` | `30000` | 单次 SQL 执行默认超时（毫秒，0 表示由用户手动取消） |
| `db.maxCellPreviewBytes` | `database` | `65536`（64 KiB） | 表格单元格超长文本/BLOB 截断预览阈值 |
| `db.historyMaxItems` | `database` | `2000` | 本地 SQL 执行历史最大保留条数 |
| `redis.scanBatchCount` | `redis` | `500` | 单次 `SCAN` `COUNT` 建议值 |
| `redis.defaultKeyDelimiter` | `redis` | `":"` | Key 命名空间树默认分隔符 |
| `devtools.regexTimeoutMs` | `devtools` | `2000` | 正则测试执行超时保护，防止灾难性回溯卡死线程 |
