---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 系统架构概览

## 一句话描述

`weavow-mate`（**Weavow Mate**）是一款面向研发与运维工程师的 **macOS 优先、基于 Tauri 2 + Rust Cargo Workspace + React/TypeScript** 的一体化桌面工具集，将 JSON 格式化阅读、SSH 终端、SFTP 文件管理、数据库客户端（MySQL / PostgreSQL）、Redis 客户端与高频开发小工具箱收口在单一轻量原生应用中。

## 总体架构拓扑

```mermaid
flowchart TB
    subgraph UI["macOS 原生桌面壳 & 工作台前端 (Level 0)"]
        Shell["Tauri 2 Native Shell (src-tauri)<br/>macOS 菜单 / 窗口 / Capabilities / IPC 适配器"]
        Web["React 19 + TypeScript 工作台 (src/)<br/>多标签 / 分屏 / Cmd+K / CodeMirror 6 / xterm.js / TanStack Virtual"]
        Web <-->|"Tauri IPC Commands & Streaming Channels"| Shell
    end

    subgraph Engines["纯 Rust 领域引擎 Workspace (Level 1，零 tauri 依赖)"]
        Json["wa-json<br/>大文件索引 / JSONPath / Diff / 格式化"]
        DevTools["wa-devtools<br/>时间戳 / 编解码 / JWT / 正则 / Diff"]
        Ssh["wa-ssh<br/>russh 终端 / ProxyJump / 端口转发 / SFTP"]
        Db["wa-db<br/>MySQL & PostgreSQL / 护栏 / 导出"]
        Redis["wa-redis<br/>Key 树 / 数据结构读写 / CLI"]
        Db -.SSH 隧道穿透.-> Ssh
        Redis -.SSH 隧道穿透.-> Ssh
    end

    subgraph Storage["本地存储与凭据适配层 (Level 2)"]
        Meta["wa-storage::sqlite<br/>SQLite WAL 元数据 / 历史 / 布局"]
        Vault["wa-storage::secret<br/>macOS Keychain (SecretStore)"]
    end

    Core["wa-core (Level 3)<br/>领域模型 / AppError / 脱敏 / Trait 契约 / 安全护栏规则"]

    Shell --> Engines
    Shell --> Storage
    Engines --> Core
    Storage --> Core

    subgraph LocalOS["macOS 本地系统"]
        AppSupport[("~/Library/Application Support/<br/>com.weavow.mate/weavow.db")]
        Keychain[("macOS Keychain<br/>com.weavow.mate.credentials")]
        Logs[("~/Library/Logs/<br/>com.weavow.mate/")]
    end

    subgraph Remote["目标远端服务"]
        RemoteSsh["Linux / 云主机 (SSH & SFTP)"]
        RemoteDb["MySQL / MariaDB & PostgreSQL"]
        RemoteRedis["Redis (单机 / Sentinel / Cluster)"]
    end

    Meta <--> AppSupport
    Vault <--> Keychain
    Shell --> Logs
    Ssh <--> RemoteSsh
    Db <--> RemoteDb
    Redis <--> RemoteRedis
```

## 核心分层组件

| 层次 | 模块 | 核心职责 |
|---|---|---|
| 桌面视图层 | `src/`（React + TypeScript） | 呈现 macOS 风格多标签工作台、侧边栏工具切换、Command Palette、CodeMirror 6 编辑器、xterm.js 终端与虚拟滚动表格；严禁直接执行重解析与底层网络操作 |
| 应用壳适配层 | `src-tauri/`（Tauri 2） | 管理窗口与原生菜单栏、装配 `AppState`、暴露 `#[tauri::command]` 与 `Channel` 流、执行 Capabilities 权限约束与退出前优雅资源清理 |
| 领域引擎层 | `crates/wa-json`、`wa-ssh`、`wa-db`、`wa-redis`、`wa-devtools` | 全部核心计算、协议通信、连接池、SSH 隧道、SFTP 传输、SQL 安全护栏与大文件索引均以纯 Rust Library 实现，与 UI 框架完全解耦 |
| 本地持久化与安全层 | `crates/wa-storage` | 封装本地 SQLite（WAL 模式 + 版本化内嵌迁移）持久化配置/工作区/历史，并通过 `SecretStore` 封装 macOS Keychain 托管全部密码与私钥口令 |
| 基础契约层 | `crates/wa-core` | 定义跨模块领域模型、强类型 ID、环境标签、结构化 `AppError`、脱敏工具、核心 Trait 与纯算法安全规则 |

## 平台与运行特征

- **macOS 优先落地**：首期针对 macOS 13+（Apple Silicon `arm64` 与 Intel `x86_64` Universal Binary）深度打磨原生标题栏、`Cmd` 快捷键、系统深浅色主题、Keychain 钥匙串与标准 `~/Library/` 目录规范。
- **离线本地优先（Local-First）**：无强制云端账号与服务端依赖，所有小工具（JSON/编解码/正则/Diff）100% 本地离线执行，连接配置与凭据完全掌握在开发者本机。
- **平滑跨平台演进**：通过 `SecretStore` Trait 与路径抽象隔离 macOS 系统调用，未来扩展 Windows（Credential Manager）与 Linux（Secret Service / libsecret）时核心引擎零改造。
