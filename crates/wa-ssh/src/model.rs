//! `wa-ssh` 跨 IPC 领域 DTO 与解耦事件接收 Trait（严格零 `tauri` 依赖）。

use serde::{Deserialize, Serialize};
use wa_core::{EnvironmentTag, SessionState, TransferState};

/// 已建立的 SSH 交互终端会话摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshSessionInfo {
    /// SSH 会话唯一 ID。
    pub session_id: String,
    /// 关联的连接配置 ID。
    pub connection_id: String,
    /// 连接展示名。
    pub connection_name: String,
    /// 目标主机地址。
    pub host: String,
    /// 目标端口。
    pub port: u16,
    /// 登录用户名。
    pub username: String,
    /// 环境安全标签。
    pub environment_tag: EnvironmentTag,
    /// 当前会话状态。
    pub state: SessionState,
}

/// 经微批合并推送给前端 `@xterm/xterm` 的终端输出帧。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshOutputChunk {
    /// 所属 SSH 会话 ID。
    pub session_id: String,
    /// 输出帧类型（`DATA` 字节流或 `STATE` 状态变更）。
    pub kind: SshStreamEventKind,
    /// Base64 编码的原始终端字节流（`kind == DATA` 时有效）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_base64: Option<String>,
    /// 状态变更新状态（`kind == STATE` 时有效）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<SessionState>,
    /// 状态说明或断线原因。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// SSH 定向流事件种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SshStreamEventKind {
    /// 远端 PTY 字节输出。
    Data,
    /// 会话生命周期状态跃迁。
    State,
}

/// 端口转发创建规则（本地端口转发仅绑定 `127.0.0.1`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortForwardRule {
    /// 本地回环监听端口（传 `0` 自动分配随机空闲端口）。
    pub local_port: u16,
    /// 经 SSH 远端访问的目标主机（如 `127.0.0.1` 或内网 IP）。
    pub remote_host: String,
    /// 远端目标端口。
    pub remote_port: u16,
    /// 可选备注名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// 运行中的本地端口转发信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortForwardInfo {
    /// 转发规则唯一 ID。
    pub forward_id: String,
    /// 所属 SSH 会话 ID。
    pub session_id: String,
    /// 实际绑定的本地回环地址（`127.0.0.1:<port>`）。
    pub local_addr: String,
    /// 本地实际监听端口。
    pub local_port: u16,
    /// 远端目标主机。
    pub remote_host: String,
    /// 远端目标端口。
    pub remote_port: u16,
    /// 备注名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// 已打开的 SFTP 会话摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpSessionInfo {
    /// SFTP 会话唯一 ID。
    pub sftp_session_id: String,
    /// 关联的连接 ID。
    pub connection_id: String,
    /// 连接展示名。
    pub connection_name: String,
    /// 若为从活跃 SSH 会话联动打开，记录来源 `sshSessionId`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linked_ssh_session_id: Option<String>,
    /// 环境标签。
    pub environment_tag: EnvironmentTag,
    /// 远端主目录绝对路径。
    pub home_dir: String,
}

/// 远端 SFTP 目录单条文件项。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpEntry {
    /// 文件或目录名。
    pub name: String,
    /// 完整远端 POSIX 路径。
    pub path: String,
    /// 是否目录。
    pub is_dir: bool,
    /// 是否符号链接。
    pub is_symlink: bool,
    /// 文件字节大小。
    pub size: u64,
    /// POSIX 权限位（低 12 位，如 `0o755`）。
    pub permissions: u32,
    /// 可读八进制权限字符串（如 `0755`）。
    pub permissions_octal: String,
    /// 修改时间（Unix 毫秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_ms: Option<i64>,
    /// 符号链接目标路径（若有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symlink_target: Option<String>,
}

/// 列出远端目录的返回结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpDirListing {
    /// 规范化后的当前目录绝对路径。
    pub current_path: String,
    /// 目录项列表（目录优先，按名称排序）。
    pub entries: Vec<SftpEntry>,
}

/// SFTP 远端文件系统变更请求。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SftpFsMutation {
    /// 新建目录。
    #[serde(rename_all = "camelCase")]
    Mkdir { path: String },
    /// 重命名或移动。
    #[serde(rename_all = "camelCase")]
    Rename { old_path: String, new_path: String },
    /// 删除文件或空目录。
    #[serde(rename_all = "camelCase")]
    Delete { path: String, is_dir: bool },
    /// 修改 POSIX 权限（例如 `0o644` = `420`）。
    #[serde(rename_all = "camelCase")]
    Chmod { path: String, mode: u32 },
}

/// 远端小文本快捷读取结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpTextFile {
    /// 远端文件路径。
    pub path: String,
    /// UTF-8 文本正文。
    pub content: String,
    /// 字节大小。
    pub size_bytes: usize,
    /// 编码标识（固定 `UTF-8`）。
    pub encoding: String,
}

/// SFTP 传输方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransferDirection {
    /// 本地上传至远端。
    Upload,
    /// 远端下载至本地。
    Download,
}

/// SFTP 传输任务实时进度事件。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    /// 传输任务 ID。
    pub task_id: String,
    /// 传输方向。
    pub direction: TransferDirection,
    /// 本地路径。
    pub local_path: String,
    /// 远端路径。
    pub remote_path: String,
    /// 当前任务状态。
    pub state: TransferState,
    /// 已传输字节数。
    pub bytes_transferred: u64,
    /// 总字节数。
    pub total_bytes: u64,
    /// 瞬时/平滑传输速率（字节/秒）。
    pub speed_bytes_per_sec: u64,
    /// 失败时的脱敏中文错误提示。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

/// 传输任务控制指令。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransferControlAction {
    /// 暂停传输。
    Pause,
    /// 恢复传输。
    Resume,
    /// 取消传输并清理临时文件。
    Cancel,
}

/// 终端输出回调抽象，由 `src-tauri` 桥接至 `tauri::ipc::Channel<SshOutputChunk>`。
pub trait TerminalOutputSink: Send + Sync {
    /// 发送微批字节流或状态跃迁事件。
    fn send(&self, chunk: SshOutputChunk);
}

/// SFTP 传输进度回调抽象，由 `src-tauri` 桥接至 `tauri::ipc::Channel<TransferProgress>`。
pub trait TransferProgressSink: Send + Sync {
    /// 推送传输进度或终态事件。
    fn send(&self, progress: TransferProgress);
}
