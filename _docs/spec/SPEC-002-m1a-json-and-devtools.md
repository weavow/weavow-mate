---
spec_id: SPEC-002
title: M1a JSON 格式化与大文件阅读工具 + 高频开发小工具箱
last_updated: 2026-12-27
status: implemented
owner: '@team'
---

# SPEC-002：M1a JSON 格式化与大文件阅读工具 + 高频开发小工具箱

> 本文档定义 Weavow Mate M1a 里程碑的完整需求与工程技术方案：落地 100% 本地离线纯 Rust 计算的两大高频模块——**JSON 格式化与大文件阅读工具（`crates/wa-json`）** 与 **高频开发小工具箱（`crates/wa-devtools`）**，接入 `src-tauri` 薄 IPC 适配层与 React 桌面工作台。

---

## 一、需求概述

### 1.1 背景与目标

研发与测试工程师每天最高频的场景包括：格式化/检索接口返回的复杂或超大 JSON 报文、对比两份 JSON 配置差异、转换时间戳、编解码 Base64/URL/Unicode/Hex、排查 JWT 载荷与过期时间、验证正则表达式、生成 UUID/ULID/Hash 以及对比两段文本差异。

M1a 目标是在**零外部网络请求、零云端依赖**的前提下，以纯 Rust 引擎提供毫秒级响应与超大文件防卡顿能力，彻底替代不可信的在线工具网页。

### 1.2 核心功能点（FR）

| FR-ID | 模块 | 能力 | 规则与约束 |
|---|---|---|---|
| FR-01 | `json` | 文档解析、大文件打开与精准语法定位 | 支持文本粘贴与本地文件打开（经原生文件对话框选择）；受 `json.maxOpenFileBytes`（默认 200 MiB）硬上限保护；语法非法时返回 `WA_JSON_SYNTAX_ERROR` 及精准 `line`、`column`、`byteOffset` 与上下文摘要；超过 `json.largeFileThresholdBytes` 自动标记为大文件虚拟树模式 |
| FR-02 | `json` | 格式化、压缩、排序与转义/去转义 | 支持 `PRETTY`（2/4 空格缩进 + 可选 `sortKeys` 键字典序排序）、`MINIFY`、`ESCAPE`（转义为 JSON 字符串字面量）、`UNESCAPE`（剥离转义，支持多层转义还原）；支持分页行窗口返回避免超大文本拖慢 IPC |
| FR-03 | `json` | Rust 增量树索引与虚拟滚动大纲 | 在 `spawn_blocking` 中以非递归迭代算法构建扁平节点树索引（防范超深嵌套栈溢出），64 位整数精确保留不丢精度；提供 `json_tree_slice` 按展开路径与 `offset/limit` 视口切片返回可见行，支持一键全展开（安全上限内）/全折叠、复制路径与复制节点值 |
| FR-04 | `json` | 全文关键词搜索与 JSONPath 查询 | `TEXT` 模式不区分大小写检索键名与值；`JSONPATH` 模式支持 `$`、`.key`、`['key']`、`[*]`、`[idx]`（含负索引）、`[start:end]`、`..key` 递归下降与 `[?(@.field op value)]` 过滤表达式；命中项返回标准路径与祖先展开链路，支持点击定位 |
| FR-05 | `json` | 双栏结构化 JSON Diff | 支持对比两份 JSON 文档或两段 JSON 文本，可选忽略对象键顺序（`ignoreKeyOrder`）；输出按路径归类的 `ADDED`、`REMOVED`、`CHANGED`、`TYPE_CHANGED` 差异明细与统计汇总 |
| FR-06 | `devtools` | 时间戳与多时区日期互转 | 自动识别秒/毫秒/微秒时间戳、RFC 3339、常见 `YYYY-MM-DD HH:MM:SS` 与当前时间；输出 Unix 秒/毫秒/微秒、UTC/本地/目标时区格式化字符串与相对时间描述 |
| FR-07 | `devtools` | 常用编解码转换 | 支持 `BASE64`、`BASE64_URL`、`URL`、`UNICODE`（`\uXXXX`）、`HEX` 双向编解码，非法输入返回 `WA_DEVTOOLS_DECODE_FAILED` |
| FR-08 | `devtools` | JWT 本地解析与 HMAC 验签 | 纯本地解析三段式 JWT Header/Payload/Signature，自动解析 `iat`/`nbf`/`exp` 时间与过期状态；可选输入本地密钥对 `HS256`/`HS384`/`HS512` 执行恒定时间签名校验，密钥绝不落日志 |
| FR-09 | `devtools` | 正则表达式测试与捕获组高亮 | 基于线性时间确定性自动机（Rust `regex`）彻底杜绝灾难性回溯（ReDoS）；支持 `i`/`m`/`s`/`x` 标志、捕获组提取与可选替换预览，非法语法返回 `WA_DEVTOOLS_INVALID_REGEX` |
| FR-10 | `devtools` | Hash / HMAC 与批量 ID 生成 | 支持 `MD5`、`SHA1`、`SHA256`、`SHA512`、`HMAC-SHA256`、`HMAC-SHA512`（同时输出 Hex 与 Base64），以及批量生成（1~100 条）`UUID v4`、`UUID v7`、`ULID` |
| FR-11 | `devtools` | 通用双栏文本 Diff | 行级 Myers/LCS 差异对比，支持 `ignoreWhitespace` 与 `ignoreCase`，输出带旧/新行号的结构化差异行与增删统计 |

### 1.3 非功能需求

| 类型 | 要求 |
|---|---|
| 性能与内存 | 20MB JSON 在 `spawn_blocking` 构建树索引且不阻塞主线程；前端虚拟树仅渲染视口可见节点；标签页关闭时调用 `json_document_close` 立即释放 Rust 文档池内存 |
| 安全与隐私 | 100% 本地离线计算，严禁任何网络外联；JWT 密钥、JSON 正文与小工具输入文本绝不写入滚动日志 |
| 稳定性 | 迭代式遍历树结构，杜绝恶意深层嵌套 JSON 触发栈溢出；正则引擎线性时间复杂度防卡死；生产代码零 `.unwrap()` / `.expect()` |

---

## 二、技术方案

### 2.1 涉及 Crate、应用壳与前端模块

| 位置 | 变更类型 | 说明 |
|---|---|---|
| `crates/wa-json` | 实现 | `model.rs`（DTO 与节点模型）、`indexer.rs`（非递归扁平树构建与视口切片）、`jsonpath.rs`（纯 Rust JSONPath 词法/求值器）、`diff.rs`（结构化 JSON Diff）、`lib.rs`（线程安全 `JsonEngineManager` 文档池与格式化/转义） |
| `crates/wa-devtools` | 实现 | `timestamp.rs`、`codec.rs`、`jwt.rs`、`regex_tool.rs`、`hash_id.rs`（含 RFC 1321 MD5 / FIPS 180-4 SHA-1 / RFC 2104 HMAC 与 SHA-256/512 / UUID v4/v7 / ULID）、`text_diff.rs`、`lib.rs` |
| `src-tauri/src/commands/` | 新增 | `json.rs`（7 个 `json_*` Commands）与 `devtools.rs`（6 个 `devtools_*` Commands），统一在 `spawn_blocking` 中执行重计算 |
| `src/lib/ipc/` | 扩展 | `types.ts` 新增全部 M1a DTO；新增 `json.ts` 与 `devtools.ts` 强类型 IPC 封装 |
| `src/modules/json/` | 新增 | `JsonWorkbench.tsx`（多视图：编辑器 / 虚拟树大纲 / JSONPath 检索 / 双栏结构 Diff / 常用片段快捷载入） |
| `src/modules/devtools/` | 新增 | `DevToolsWorkbench.tsx`（6 大子工具子导航：时间戳、编解码、JWT、正则、Hash/ID、文本 Diff） |

### 2.2 IPC 命令契约（严格对齐 `_docs/reference/ipc-commands.md`）

| 类型 | 名称 | 说明 |
|---|---|---|
| Command | `json_document_open_text` | 解析文本 JSON 并登记到 `JsonEngineManager` 文档池，返回元信息与统计 |
| Command | `json_document_open_file` | 流式读取并校验文件大小上限后索引本地 JSON 文件 |
| Command | `json_document_close` | 释放指定 `documentId` 的 Rust 内存索引 |
| Command | `json_format` | 执行 `PRETTY` / `MINIFY` / `ESCAPE` / `UNESCAPE` 及可选键排序与行窗口切片 |
| Command | `json_tree_slice` | 根据 `expandedPaths`、`offset`、`limit` 返回虚拟树视口可见行 |
| Command | `json_query` | 执行 `TEXT` 全文搜索或 `JSONPATH` 查询，返回匹配节点路径与祖先展开列表 |
| Command | `json_diff` | 结构化对比两份 JSON（支持传入 `documentId` 或原始文本，支持 `ignoreKeyOrder`） |
| Command | `devtools_timestamp_convert` | 时间戳与多时区日期互转 |
| Command | `devtools_codec_transform` | `BASE64` / `BASE64_URL` / `URL` / `UNICODE` / `HEX` 编解码 |
| Command | `devtools_jwt_inspect` | 本地 JWT 解析与可选 `HS256`/`HS384`/`HS512` 验签 |
| Command | `devtools_regex_test` | 线性时间正则测试、捕获组提取与替换预览 |
| Command | `devtools_hash_and_id` | MD5/SHA1/SHA256/SHA512/HMAC 与 UUID v4/v7/ULID 批量生成 |
| Command | `devtools_text_diff` | 行级文本差异对比 |

### 2.3 关键设计细节

1. **防栈溢出与 64 位整数零精度丢失**：
   - `wa-json/src/indexer.rs` 使用显式迭代栈构建扁平 `Vec<IndexedNode>`，每个节点记录 `id`、`parent_id`、`depth`、`path`、`key`、`kind`、`child_count`、`preview` 与直接子节点 ID 列表；
   - `serde_json::Number` 直接由 Rust `to_string()` 渲染预览文本，前端仅展示字符串预览，避免 JavaScript 53-bit `Number` 截断雪花 ID。
2. **文档池内存自动回收**：
   - 每个打开的 JSON 标签页绑定 `tabId`；当同一 `tabId` 重新解析或用户关闭标签页时，自动替换/释放旧 `documentId`；应用退出时 `JsonEngineManager::shutdown_all()` 清空全部文档。
3. **无外部依赖加密与哈希标准测试向量**：
   - `wa-devtools/src/hash_id.rs` 对 MD5（RFC 1321）、SHA-1（FIPS 180-4）、SHA-256/384/512、HMAC（RFC 4231）与 JWT（RFC 7519）全部编写标准向量单元测试，确保算法 100% 准确。

---

## 三、验收标准

### 功能验收

- [x] **FR-01 ~ FR-05（JSON 工具）**：已完成文本粘贴与原生文件对话框打开本地文件、精准 `line`/`column` 语法错误提示、格式化/键排序/压缩/转义/去转义、Rust 虚拟树展开折叠与复制路径、全文检索与 JSONPath 过滤跳转、双栏结构化 Diff，以及标签关闭自动调用 `json_tab_close` 释放文档池内存。
- [x] **FR-06 ~ FR-11（开发小工具箱）**：已完成时间戳多时区互转、5 种编解码、JWT 本地解析与 HS256/384/512 恒定时间验签、线性时间正则测试与捕获组/替换预览、MD5/SHA/HMAC/UUID v4/v7/ULID 批量生成与双栏行级文本 Diff。

### 工程验收

- [x] `crates/wa-json` 与 `crates/wa-devtools` 严格零 `tauri` 依赖，零 `.unwrap()` / `.expect()`；
- [x] `wa-json`（4 项单测）与 `wa-devtools`（6 项单测）覆盖语法报错定位、64 位整数不丢精度、JSONPath/Diff、RFC 1321 MD5 / FIPS 180-4 SHA-1 / RFC 4231 HMAC / RFC 7519 JWT 标准向量；
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test`（21/21）、`pnpm typecheck`、`pnpm test`（5/5）、`pnpm build` 与 macOS `.app` 打包（12.79 MiB）全部通过；
- [x] 已同步更新 `_docs/prd/PRD.md` 与 `_docs/reference/ipc-commands.md`。

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| 2026-12-27 | 初稿，定义 M1a JSON 格式化大文件阅读与开发小工具箱完整技术方案 | @team |
| 2026-12-27 | 完成 `wa-json`、`wa-devtools`、16 个 IPC Commands、前端双工作台实现与 macOS `.app`（12.79 MiB）打包验收 | @team |
